// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! An in-process DTLS 1.2 PSK server for tests (loopback only). It shares the PRF, key
//! schedule and record protection with the client but builds and parses its own flights:
//! HelloVerifyRequest with a cookie, ServerHello (+ ServerKeyExchange with a hint) +
//! ServerHelloDone, then ChangeCipherSpec + Finished, and collects application data.

use std::net::{SocketAddr, UdpSocket};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use super::dtls::*;

const COOKIE: &[u8] = b"orlum-test-cookie";

/// How the server behaves.
#[derive(Debug, Clone)]
pub(crate) struct ServerOpts {
    pub identity: Vec<u8>,
    pub psk: Vec<u8>,
    /// Answer the first ClientHello with a HelloVerifyRequest.
    pub cookie: bool,
    /// Agree to the extended master secret when the client offers it.
    pub ems: bool,
    /// Send a ServerKeyExchange with a PSK identity hint.
    pub hint: bool,
    /// Ignore the first copy of the client's ClientKeyExchange/Finished flight (lost flight).
    pub drop_client_final_flight: bool,
    /// Do not send the first copy of the server's Finished flight (lost flight).
    pub drop_server_finished: bool,
}

impl ServerOpts {
    pub(crate) fn new(identity: &[u8], psk: &[u8]) -> Self {
        Self {
            identity: identity.to_vec(),
            psk: psk.to_vec(),
            cookie: true,
            ems: true,
            hint: true,
            drop_client_final_flight: false,
            drop_server_finished: false,
        }
    }
}

/// What the server saw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Event {
    HelloVerifySent,
    Established { ems: bool },
    ClientFlightDropped,
    AppData(Vec<u8>),
    Alert(u8, u8),
    Failed(String),
}

/// A running server; stops when dropped.
pub(crate) struct TestServer {
    pub addr: SocketAddr,
    pub events: Receiver<Event>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl TestServer {
    pub(crate) fn spawn(opts: ServerOpts) -> Self {
        let socket = UdpSocket::bind("127.0.0.1:0").expect("bind test DTLS server");
        // On Windows a socket that never sent anything may drop its first datagram.
        let me = socket.local_addr().expect("local addr");
        socket.send_to(b"p", me).expect("prime");
        socket
            .set_read_timeout(Some(Duration::from_millis(50)))
            .expect("timeout");
        let mut b = [0u8; 8];
        let _ = socket.recv_from(&mut b);
        let (tx, rx) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let st = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            let mut s = Server::new(socket, opts, tx);
            s.run(&st);
        });
        Self {
            addr: me,
            events: rx,
            stop,
            handle: Some(handle),
        }
    }

    /// The next event within `timeout`.
    pub(crate) fn next(&self, timeout: Duration) -> Option<Event> {
        self.events.recv_timeout(timeout).ok()
    }

    /// Wait for an event matching `pred`, returning it.
    pub(crate) fn wait_for(&self, timeout: Duration, pred: impl Fn(&Event) -> bool) -> Event {
        let deadline = Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match self.events.recv_timeout(left) {
                Ok(e) if pred(&e) => return e,
                Ok(_) => {}
                Err(e) => panic!("timed out waiting for a DTLS server event: {e}"),
            }
        }
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

#[derive(PartialEq, Eq, Clone, Copy, Debug)]
enum Phase {
    Hello,
    KeyExchange,
    Established,
    Done,
}

struct Server {
    socket: UdpSocket,
    opts: ServerOpts,
    tx: Sender<Event>,
    peer: Option<SocketAddr>,
    phase: Phase,
    client_random: [u8; 32],
    server_random: [u8; 32],
    ems: bool,
    transcript: Vec<u8>,
    next_msg_seq: u16,
    seq0: u64,
    seq1: u64,
    flight4: Vec<u8>,
    master: [u8; 48],
    read: Option<Protection>,
    write: Option<Protection>,
    finished_payload: Vec<u8>,
    dropped_client: bool,
    dropped_server: bool,
}

impl Server {
    fn new(socket: UdpSocket, opts: ServerOpts, tx: Sender<Event>) -> Self {
        Self {
            socket,
            opts,
            tx,
            peer: None,
            phase: Phase::Hello,
            client_random: [0; 32],
            server_random: [0x5e; 32],
            ems: false,
            transcript: Vec::new(),
            next_msg_seq: 0,
            seq0: 0,
            seq1: 0,
            flight4: Vec::new(),
            master: [0; 48],
            read: None,
            write: None,
            finished_payload: Vec::new(),
            dropped_client: false,
            dropped_server: false,
        }
    }

    fn emit(&self, e: Event) {
        let _ = self.tx.send(e);
    }

    fn run(&mut self, stop: &AtomicBool) {
        let mut buf = [0u8; 4096];
        let idle_limit = Instant::now() + Duration::from_secs(20);
        while !stop.load(Ordering::SeqCst) && self.phase != Phase::Done {
            if Instant::now() > idle_limit {
                break;
            }
            let Ok((n, from)) = self.socket.recv_from(&mut buf) else {
                continue;
            };
            if n < RECORD_HEADER_LEN {
                continue;
            }
            self.peer = Some(from);
            let data = buf[..n].to_vec();
            if let Err(e) = self.on_datagram(&data) {
                self.emit(Event::Failed(e.to_string()));
                self.phase = Phase::Done;
            }
        }
    }

    fn send(&self, data: &[u8]) {
        if let Some(p) = self.peer {
            let _ = self.socket.send_to(data, p);
        }
    }

    fn plain(&mut self, ctype: u8, payload: &[u8]) -> Vec<u8> {
        // Built by hand rather than with the client's helper.
        let mut r = vec![ctype, 0xfe, 0xfd, 0, 0];
        r.extend_from_slice(&self.seq0.to_be_bytes()[2..]);
        r.extend_from_slice(&(payload.len() as u16).to_be_bytes());
        r.extend_from_slice(payload);
        self.seq0 += 1;
        r
    }

    fn msg(&mut self, msg_type: u8, body: &[u8]) -> Vec<u8> {
        let len = (body.len() as u32).to_be_bytes();
        let mut m = vec![msg_type, len[1], len[2], len[3]];
        m.extend_from_slice(&self.next_msg_seq.to_be_bytes());
        m.extend_from_slice(&[0, 0, 0, len[1], len[2], len[3]]);
        m.extend_from_slice(body);
        self.next_msg_seq += 1;
        m
    }

    fn fatal(&mut self, desc: u8, why: &str) -> orlum_core::Result<()> {
        let a = self.plain(CT_ALERT, &[ALERT_FATAL, desc]);
        self.send(&a);
        Err(orlum_core::Error::device_io(why))
    }

    fn on_datagram(&mut self, data: &[u8]) -> orlum_core::Result<()> {
        let records = parse_records(data);
        // Simulated loss of the client's final flight: ignore the whole datagram once.
        if self.phase == Phase::KeyExchange
            && self.opts.drop_client_final_flight
            && !self.dropped_client
            && records
                .iter()
                .any(|r| r.header.epoch == 0 && r.header.ctype == CT_HANDSHAKE)
        {
            self.dropped_client = true;
            self.emit(Event::ClientFlightDropped);
            return Ok(());
        }
        for rec in records {
            match (self.phase, rec.header.epoch, rec.header.ctype) {
                (Phase::Hello, 0, CT_HANDSHAKE) => self.on_client_hello(&rec)?,
                (Phase::KeyExchange, 0, CT_HANDSHAKE) => self.on_key_exchange(rec.fragment)?,
                (Phase::KeyExchange, 0, CT_CHANGE_CIPHER_SPEC) => {}
                (Phase::KeyExchange, 1, CT_HANDSHAKE) => self.on_client_finished(&rec)?,
                (Phase::Established, 0, CT_HANDSHAKE) => {
                    // The client repeated its final flight: our Finished was lost.
                    self.send_finished_flight();
                    return Ok(());
                }
                (Phase::Established, 1, ct) => {
                    let Some(read) = &self.read else {
                        continue;
                    };
                    let Some(p) = read.open(&rec.header, rec.fragment) else {
                        continue;
                    };
                    match ct {
                        CT_APPLICATION_DATA => self.emit(Event::AppData(p)),
                        CT_ALERT if p.len() == 2 => {
                            self.emit(Event::Alert(p[0], p[1]));
                            if p[1] == ALERT_CLOSE_NOTIFY {
                                self.phase = Phase::Done;
                            }
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn on_client_hello(&mut self, rec: &Record<'_>) -> orlum_core::Result<()> {
        let f = rec.fragment;
        if f.len() < 12 || f[0] != HS_CLIENT_HELLO {
            return Err(orlum_core::Error::device_io("expected ClientHello"));
        }
        let client_seq = u16::from_be_bytes([f[4], f[5]]);
        let body = &f[12..];
        let mut r = Reader(body);
        let bad = || orlum_core::Error::device_io("malformed ClientHello");
        if r.bytes(2).ok_or_else(bad)? != [0xfe, 0xfd] {
            return Err(orlum_core::Error::device_io(
                "client did not offer DTLS 1.2",
            ));
        }
        self.client_random
            .copy_from_slice(r.bytes(32).ok_or_else(bad)?);
        r.vec8().ok_or_else(bad)?;
        let cookie = r.vec8().ok_or_else(bad)?.to_vec();
        let suites = r.vec16().ok_or_else(bad)?.to_vec();
        r.vec8().ok_or_else(bad)?;
        let mut offered_ems = false;
        if !r.is_empty() {
            let mut ext = Reader(r.vec16().ok_or_else(bad)?);
            while !ext.is_empty() {
                let kind = ext.u16().ok_or_else(bad)?;
                ext.vec16().ok_or_else(bad)?;
                offered_ems |= kind == EXT_EXTENDED_MASTER_SECRET;
            }
        }
        if self.opts.cookie && cookie != COOKIE {
            // HelloVerifyRequest: same message_seq and record sequence as the ClientHello.
            let mut hvr_body = vec![0xfe, 0xff, COOKIE.len() as u8];
            hvr_body.extend_from_slice(COOKIE);
            self.next_msg_seq = client_seq;
            let m = self.msg(HS_HELLO_VERIFY_REQUEST, &hvr_body);
            self.seq0 = rec.header.seq;
            let r = self.plain(CT_HANDSHAKE, &m);
            self.seq0 = 0;
            self.send(&r);
            self.emit(Event::HelloVerifySent);
            return Ok(());
        }
        if !suites.chunks(2).any(|c| c == [0x00, 0xa8]) {
            return self.fatal(ALERT_HANDSHAKE_FAILURE, "no shared cipher suite");
        }
        let offered_scsv = suites.chunks(2).any(|c| c == [0x00, 0xff]);
        self.ems = self.opts.ems && offered_ems;
        // Hash the ClientHello as one unfragmented message.
        let mut ch = f[..4].to_vec();
        ch.extend_from_slice(&client_seq.to_be_bytes());
        ch.extend_from_slice(&[0, 0, 0, f[1], f[2], f[3]]);
        ch.extend_from_slice(body);
        self.transcript = ch;
        self.next_msg_seq = client_seq;

        let mut sh = vec![0xfe, 0xfd];
        sh.extend_from_slice(&self.server_random);
        sh.push(0);
        sh.extend_from_slice(&[0x00, 0xa8, 0x00]);
        let mut exts = Vec::new();
        if offered_scsv {
            exts.extend_from_slice(&[0xff, 0x01, 0x00, 0x01, 0x00]);
        }
        if self.ems {
            exts.extend_from_slice(&[0x00, 0x17, 0x00, 0x00]);
        }
        if !exts.is_empty() {
            sh.extend_from_slice(&(exts.len() as u16).to_be_bytes());
            sh.extend_from_slice(&exts);
        }
        let mut flight = Vec::new();
        let m = self.msg(HS_SERVER_HELLO, &sh);
        self.transcript.extend_from_slice(&m);
        flight.extend_from_slice(&self.plain(CT_HANDSHAKE, &m));
        if self.opts.hint {
            let m = self.msg(HS_SERVER_KEY_EXCHANGE, &[0, 4, b'h', b'i', b'n', b't']);
            self.transcript.extend_from_slice(&m);
            flight.extend_from_slice(&self.plain(CT_HANDSHAKE, &m));
        }
        let m = self.msg(HS_SERVER_HELLO_DONE, &[]);
        self.transcript.extend_from_slice(&m);
        flight.extend_from_slice(&self.plain(CT_HANDSHAKE, &m));
        self.send(&flight);
        self.flight4 = flight;
        self.phase = Phase::KeyExchange;
        Ok(())
    }

    fn on_key_exchange(&mut self, fragment: &[u8]) -> orlum_core::Result<()> {
        if fragment.len() < 12 {
            return Err(orlum_core::Error::device_io("short handshake record"));
        }
        match fragment[0] {
            HS_CLIENT_HELLO => {
                // The client did not get our flight 4; repeat it.
                let f = self.flight4.clone();
                self.send(&f);
                Ok(())
            }
            HS_CLIENT_KEY_EXCHANGE => {
                let body = &fragment[12..];
                let mut r = Reader(body);
                let id = r
                    .vec16()
                    .ok_or_else(|| orlum_core::Error::device_io("malformed ClientKeyExchange"))?;
                if id != self.opts.identity.as_slice() {
                    return self.fatal(ALERT_UNKNOWN_PSK_IDENTITY, "unknown PSK identity");
                }
                self.transcript.extend_from_slice(fragment);
                let pre = psk_premaster(&self.opts.psk);
                let hash = Sha256::digest(&self.transcript);
                let ms = master_secret(
                    &pre,
                    &self.client_random,
                    &self.server_random,
                    self.ems.then_some(hash.as_slice()),
                );
                self.master = *ms;
                let kb = key_block(&self.master, &self.client_random, &self.server_random);
                self.read = Some(Protection::new(&kb.client_key, &kb.client_iv));
                self.write = Some(Protection::new(&kb.server_key, &kb.server_iv));
                Ok(())
            }
            other => Err(orlum_core::Error::device_io(format!(
                "unexpected handshake message {other}"
            ))),
        }
    }

    fn on_client_finished(&mut self, rec: &Record<'_>) -> orlum_core::Result<()> {
        let Some(read) = &self.read else {
            return Err(orlum_core::Error::device_io(
                "Finished before ClientKeyExchange",
            ));
        };
        let Some(plain) = read.open(&rec.header, rec.fragment) else {
            return self.fatal(ALERT_BAD_RECORD_MAC, "client Finished did not decrypt");
        };
        if plain.len() != 12 + 12 || plain[0] != HS_FINISHED {
            return self.fatal(ALERT_DECRYPT_ERROR, "malformed client Finished");
        }
        let want = verify_data(&self.master, b"client finished", &self.transcript);
        if plain[12..] != want {
            return self.fatal(ALERT_DECRYPT_ERROR, "client Finished did not verify");
        }
        self.transcript.extend_from_slice(&plain);
        let vd = verify_data(&self.master, b"server finished", &self.transcript);
        self.finished_payload = self.msg(HS_FINISHED, &vd);
        self.phase = Phase::Established;
        self.emit(Event::Established { ems: self.ems });
        if self.opts.drop_server_finished && !self.dropped_server {
            self.dropped_server = true;
        } else {
            self.send_finished_flight();
        }
        Ok(())
    }

    fn send_finished_flight(&mut self) {
        let mut d = self.plain(CT_CHANGE_CIPHER_SPEC, &[1]);
        if let Some(w) = &self.write
            && let Ok(r) = w.seal(CT_HANDSHAKE, 1, self.seq1, &self.finished_payload)
        {
            d.extend_from_slice(&r);
            self.seq1 += 1;
        }
        self.send(&d);
    }
}

#[cfg(test)]
mod handshake_tests {
    use super::*;
    use crate::net::hue::dtls::{DtlsClient, DtlsConfig};

    const ID: &[u8] = b"test-application-identity";
    const PSK: &[u8] = &[
        0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, 0xfe, 0xdc, 0xba, 0x98, 0x76, 0x54, 0x32,
        0x10,
    ];

    fn fast() -> DtlsConfig {
        DtlsConfig {
            initial_timeout: Duration::from_millis(60),
            handshake_timeout: Duration::from_secs(4),
        }
    }

    fn socket_to(addr: SocketAddr) -> UdpSocket {
        let s = UdpSocket::bind("127.0.0.1:0").unwrap();
        s.connect(addr).unwrap();
        s
    }

    fn connect(server: &TestServer, psk: &[u8]) -> orlum_core::Result<DtlsClient> {
        DtlsClient::connect(socket_to(server.addr), ID, psk, &fast())
    }

    const T: Duration = Duration::from_secs(5);

    #[test]
    fn handshake_with_cookie_and_application_data() {
        let server = TestServer::spawn(ServerOpts::new(ID, PSK));
        let mut client = connect(&server, PSK).expect("handshake");
        assert_eq!(server.next(T), Some(Event::HelloVerifySent));
        assert_eq!(server.next(T), Some(Event::Established { ems: true }));
        client.send(b"frame one").unwrap();
        client.send(b"frame two").unwrap();
        assert_eq!(server.next(T), Some(Event::AppData(b"frame one".to_vec())));
        assert_eq!(server.next(T), Some(Event::AppData(b"frame two".to_vec())));
        client.poll().unwrap();
        client.close().unwrap();
        assert_eq!(
            server.next(T),
            Some(Event::Alert(ALERT_WARNING, ALERT_CLOSE_NOTIFY))
        );
        assert!(client.send(b"late").is_err());
    }

    #[test]
    fn handshake_without_cookie_or_ems_or_hint() {
        let mut opts = ServerOpts::new(ID, PSK);
        opts.cookie = false;
        opts.ems = false;
        opts.hint = false;
        let server = TestServer::spawn(opts);
        let mut client = connect(&server, PSK).expect("handshake");
        assert_eq!(server.next(T), Some(Event::Established { ems: false }));
        client.send(b"x").unwrap();
        assert_eq!(server.next(T), Some(Event::AppData(b"x".to_vec())));
    }

    #[test]
    fn wrong_psk_fails() {
        let server = TestServer::spawn(ServerOpts::new(ID, PSK));
        let mut wrong = PSK.to_vec();
        wrong[0] ^= 0xff;
        let err = connect(&server, &wrong).expect_err("must fail");
        assert_eq!(err.code(), orlum_core::ErrorCode::PermissionDenied);
        assert_eq!(err.reason(), Some("access_denied"));
        server.wait_for(T, |e| matches!(e, Event::Failed(_)));
    }

    #[test]
    fn wrong_identity_fails() {
        let server = TestServer::spawn(ServerOpts::new(b"someone-else", PSK));
        let err = connect(&server, PSK).expect_err("must fail");
        assert_eq!(err.reason(), Some("access_denied"));
    }

    #[test]
    fn lost_client_flight_is_retransmitted() {
        let mut opts = ServerOpts::new(ID, PSK);
        opts.drop_client_final_flight = true;
        let server = TestServer::spawn(opts);
        let mut client = connect(&server, PSK).expect("handshake after retransmission");
        server.wait_for(T, |e| *e == Event::ClientFlightDropped);
        server.wait_for(T, |e| matches!(e, Event::Established { .. }));
        client.send(b"after loss").unwrap();
        server.wait_for(T, |e| *e == Event::AppData(b"after loss".to_vec()));
    }

    #[test]
    fn lost_server_flight_is_recovered() {
        let mut opts = ServerOpts::new(ID, PSK);
        opts.drop_server_finished = true;
        let server = TestServer::spawn(opts);
        let mut client = connect(&server, PSK).expect("handshake after retransmission");
        client.send(b"ok").unwrap();
        server.wait_for(T, |e| *e == Event::AppData(b"ok".to_vec()));
    }

    #[test]
    fn silent_server_times_out() {
        let silent = UdpSocket::bind("127.0.0.1:0").unwrap();
        let cfg = DtlsConfig {
            initial_timeout: Duration::from_millis(30),
            handshake_timeout: Duration::from_millis(300),
        };
        let err = DtlsClient::connect(socket_to(silent.local_addr().unwrap()), ID, PSK, &cfg)
            .expect_err("no server");
        assert_eq!(err.reason(), Some("offline"));
        // The client retransmitted its ClientHello.
        silent
            .set_read_timeout(Some(Duration::from_millis(100)))
            .unwrap();
        let mut n = 0;
        let mut buf = [0u8; 512];
        while silent.recv(&mut buf).is_ok() {
            n += 1;
        }
        assert!(n >= 2, "expected retransmissions, got {n}");
    }

    /// Interoperability with OpenSSL's DTLS server. Run by hand:
    /// `ORLUM_TEST_OPENSSL=<path to openssl.exe> cargo test -p orlum-drivers
    /// openssl_interop -- --ignored --nocapture`; extra `s_server` arguments (e.g. `-no_ems`)
    /// go in `ORLUM_TEST_OPENSSL_ARGS`. Loopback only, made-up key.
    #[test]
    #[ignore = "needs an openssl executable; run by hand"]
    fn openssl_interop() {
        use std::io::Read;
        use std::process::{Command, Stdio};
        let exe = std::env::var("ORLUM_TEST_OPENSSL").expect("ORLUM_TEST_OPENSSL");
        let port = {
            let s = UdpSocket::bind("127.0.0.1:0").unwrap();
            s.local_addr().unwrap().port()
        };
        let psk_hex: String = PSK.iter().map(|b| format!("{b:02x}")).collect();
        let mut child = Command::new(exe)
            .args([
                "s_server",
                "-dtls1_2",
                "-accept",
                &format!("127.0.0.1:{port}"),
                "-nocert",
                "-psk",
                &psk_hex,
                "-psk_identity",
                std::str::from_utf8(ID).unwrap(),
                "-cipher",
                "PSK-AES128-GCM-SHA256:@SECLEVEL=0",
                "-naccept",
                "1",
            ])
            .args(
                std::env::var("ORLUM_TEST_OPENSSL_ARGS")
                    .unwrap_or_default()
                    .split_whitespace(),
            )
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("start openssl");
        std::thread::sleep(Duration::from_millis(800));
        let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
        let result = DtlsClient::connect(socket_to(addr), ID, PSK, &DtlsConfig::default());
        let mut client = match result {
            Ok(c) => c,
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                let mut err = String::new();
                if let Some(mut s) = child.stderr.take() {
                    let _ = s.read_to_string(&mut err);
                }
                if let Some(mut s) = child.stdout.take() {
                    let _ = s.read_to_string(&mut err);
                }
                panic!("handshake with openssl failed: {e}\n{err}");
            }
        };
        client.send(b"HueStream-interop-check\n").unwrap();
        std::thread::sleep(Duration::from_millis(300));
        client.close().unwrap();
        std::thread::sleep(Duration::from_millis(500));
        let _ = child.kill();
        let _ = child.wait();
        let mut out = String::new();
        if let Some(mut s) = child.stdout.take() {
            let _ = s.read_to_string(&mut out);
        }
        println!("{out}");
        assert!(out.contains("HueStream-interop-check"), "{out}");
    }
}
