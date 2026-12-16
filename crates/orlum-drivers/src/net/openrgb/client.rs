// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Blocking OpenRGB SDK client over one `TcpStream`.

use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

use orlum_core::{Error, Result};

use super::proto::{
    self, ControllerData, HEADER_LEN, Header, MAX_CONTROLLERS, PROTOCOL_VERSION, id,
};

/// Connect, read and write timeout.
pub const IO_TIMEOUT: Duration = Duration::from_secs(2);
/// Name this client announces to the server.
pub const CLIENT_NAME: &str = "Orlum";
/// Unsolicited packets skipped while waiting for one reply before giving up.
const MAX_SKIPPED: usize = 1024;

/// One connection to an OpenRGB SDK server.
pub struct Client {
    stream: TcpStream,
    version: u32,
    list_updated: bool,
    timeout: Duration,
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client")
            .field("peer", &self.stream.peer_addr().ok())
            .field("version", &self.version)
            .finish()
    }
}

/// `device_io` error tagged `offline`.
pub(crate) fn offline(message: impl Into<String>) -> Error {
    Error::device_io(message)
        .with_reason(orlum_core::reason::OFFLINE)
        .with_hint("Check that OpenRGB is running with its SDK server enabled.")
}

fn io_error(what: &str, e: &std::io::Error) -> Error {
    offline(format!("OpenRGB connection failed while {what}: {e}"))
}

fn is_timeout(e: &std::io::Error) -> bool {
    matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)
}

impl Client {
    /// Connect to `host:port`, negotiate the protocol version and send the client name.
    pub fn connect(host: &str, port: u16) -> Result<Self> {
        Self::connect_with(host, port, IO_TIMEOUT)
    }

    pub(crate) fn connect_with(host: &str, port: u16, timeout: Duration) -> Result<Self> {
        let addrs: Vec<SocketAddr> = (host, port)
            .to_socket_addrs()
            .map_err(|e| offline(format!("cannot resolve OpenRGB host '{host}': {e}")))?
            .collect();
        let mut last = None;
        let mut stream = None;
        for addr in &addrs {
            match TcpStream::connect_timeout(addr, timeout) {
                Ok(s) => {
                    stream = Some(s);
                    break;
                }
                Err(e) => last = Some(e),
            }
        }
        let Some(stream) = stream else {
            return Err(offline(match last {
                Some(e) => format!("no OpenRGB SDK server at {host}:{port}: {e}"),
                None => format!("OpenRGB host '{host}' resolved to no address"),
            }));
        };
        stream
            .set_read_timeout(Some(timeout))
            .and_then(|()| stream.set_write_timeout(Some(timeout)))
            .map_err(|e| io_error("setting timeouts", &e))?;
        let _ = stream.set_nodelay(true);

        let mut client = Self {
            stream,
            version: 0,
            list_updated: false,
            timeout,
        };
        client.negotiate()?;
        client.send(
            &proto::set_client_name(CLIENT_NAME),
            "sending the client name",
        )?;
        Ok(client)
    }

    /// Ask the server for its version; a server that does not answer speaks protocol 0.
    fn negotiate(&mut self) -> Result<()> {
        self.send(
            &proto::request_protocol_version(PROTOCOL_VERSION),
            "requesting the protocol version",
        )?;
        let server = match self.await_reply(0, id::REQUEST_PROTOCOL_VERSION) {
            Ok(payload) if payload.len() >= 4 => {
                u32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]])
            }
            Ok(_) => {
                return Err(Error::device_io(
                    "OpenRGB protocol version reply is too short",
                ));
            }
            Err(Timeout::Timeout) => 0,
            Err(Timeout::Failed(e)) => return Err(e),
        };
        self.version = server.min(PROTOCOL_VERSION);
        tracing::debug!(
            bus = "openrgb",
            driver = "openrgb",
            server_version = server,
            version = self.version,
            "negotiated OpenRGB protocol version"
        );
        Ok(())
    }

    /// Negotiated protocol version.
    pub fn version(&self) -> u32 {
        self.version
    }

    /// Whether a `DEVICE_LIST_UPDATED` arrived since the last call (clears the flag).
    pub fn take_list_updated(&mut self) -> bool {
        std::mem::take(&mut self.list_updated)
    }

    /// Number of controllers on the server.
    pub fn controller_count(&mut self) -> Result<u32> {
        self.send(
            &proto::request_controller_count(),
            "requesting the controller count",
        )?;
        let p = self.reply(0, id::REQUEST_CONTROLLER_COUNT)?;
        if p.len() < 4 {
            return Err(Error::device_io(
                "OpenRGB controller count reply is too short",
            ));
        }
        let n = u32::from_le_bytes([p[0], p[1], p[2], p[3]]);
        if n > MAX_CONTROLLERS {
            return Err(Error::device_io(format!(
                "OpenRGB server reports {n} controllers, more than the {MAX_CONTROLLERS} supported"
            )));
        }
        Ok(n)
    }

    /// Controller data of controller `index`.
    pub fn controller_data(&mut self, index: u32) -> Result<ControllerData> {
        self.send(
            &proto::request_controller_data(index, self.version),
            "requesting controller data",
        )?;
        let p = self.reply(index, id::REQUEST_CONTROLLER_DATA)?;
        proto::parse_controller_data(&p, self.version)
    }

    /// Switch controller `index` to its direct (custom) mode.
    pub fn set_custom_mode(&mut self, index: u32) -> Result<()> {
        self.check_open()?;
        self.send(&proto::set_custom_mode(index), "selecting direct mode")
    }

    /// Send one frame of colours to controller `index`.
    pub fn update_leds(&mut self, index: u32, colors: &[[u8; 3]]) -> Result<()> {
        self.check_open()?;
        let pkt = proto::update_leds(index, colors)?;
        self.send(&pkt, "sending LED colours")
    }

    /// Fail if the server closed the connection, skipping unsolicited packets that arrived
    /// since the last request. Frames get no reply, so without this read a server that closed
    /// the connection would still take the next frame without an error: TCP reports the
    /// close only on a later write, once the server's reset has come back.
    fn check_open(&mut self) -> Result<()> {
        let mut probe = [0u8; 1];
        for _ in 0..MAX_SKIPPED {
            self.stream
                .set_nonblocking(true)
                .map_err(|e| io_error("checking the connection", &e))?;
            let peeked = self.stream.peek(&mut probe);
            self.stream
                .set_nonblocking(false)
                .map_err(|e| io_error("checking the connection", &e))?;
            match peeked {
                Ok(0) => return Err(offline("OpenRGB server closed the connection")),
                Ok(_) => match self.read_packet() {
                    Ok((h, _)) => {
                        if h.packet_id == id::DEVICE_LIST_UPDATED {
                            self.list_updated = true;
                        }
                    }
                    Err(Timeout::Timeout) => {
                        return Err(offline("OpenRGB server sent a truncated packet"));
                    }
                    Err(Timeout::Failed(e)) => return Err(e),
                },
                Err(e) if e.kind() == ErrorKind::WouldBlock => return Ok(()),
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(io_error("checking the connection", &e)),
            }
        }
        Err(Error::device_io(format!(
            "OpenRGB server sent more than {MAX_SKIPPED} unrelated packets"
        )))
    }

    fn send(&mut self, bytes: &[u8], what: &str) -> Result<()> {
        self.stream.write_all(bytes).map_err(|e| io_error(what, &e))
    }

    fn reply(&mut self, dev_id: u32, packet_id: u32) -> Result<Vec<u8>> {
        match self.await_reply(dev_id, packet_id) {
            Ok(p) => Ok(p),
            Err(Timeout::Timeout) => Err(offline(format!(
                "OpenRGB server did not answer packet {packet_id} in time"
            ))),
            Err(Timeout::Failed(e)) => Err(e),
        }
    }

    /// Read packets until the reply `packet_id` for `dev_id` arrives, skipping (and noting)
    /// unsolicited ones.
    fn await_reply(
        &mut self,
        dev_id: u32,
        packet_id: u32,
    ) -> std::result::Result<Vec<u8>, Timeout> {
        let deadline = Instant::now() + self.timeout * 4;
        for _ in 0..MAX_SKIPPED {
            if Instant::now() > deadline {
                return Err(Timeout::Timeout);
            }
            let (h, payload) = self.read_packet()?;
            if h.packet_id == packet_id
                && (packet_id != id::REQUEST_CONTROLLER_DATA || h.dev_id == dev_id)
            {
                return Ok(payload);
            }
            if h.packet_id == id::DEVICE_LIST_UPDATED {
                self.list_updated = true;
            }
            tracing::trace!(
                bus = "openrgb",
                driver = "openrgb",
                packet_id = h.packet_id,
                "skipped unsolicited OpenRGB packet"
            );
        }
        Err(Timeout::Failed(Error::device_io(format!(
            "OpenRGB server sent more than {MAX_SKIPPED} unrelated packets"
        ))))
    }

    fn read_packet(&mut self) -> std::result::Result<(Header, Vec<u8>), Timeout> {
        let mut hdr = [0u8; HEADER_LEN];
        // A timeout before the first header byte means "no reply"; afterwards it is a failure.
        let mut got = 0;
        while got < HEADER_LEN {
            match self.stream.read(&mut hdr[got..]) {
                Ok(0) => {
                    return Err(Timeout::Failed(offline(
                        "OpenRGB server closed the connection",
                    )));
                }
                Ok(n) => got += n,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) if got == 0 && is_timeout(&e) => return Err(Timeout::Timeout),
                Err(e) => return Err(Timeout::Failed(io_error("reading a reply", &e))),
            }
        }
        let h = Header::decode(&hdr).map_err(Timeout::Failed)?;
        let mut payload = vec![0u8; h.size as usize];
        self.stream
            .read_exact(&mut payload)
            .map_err(|e| Timeout::Failed(io_error("reading a reply", &e)))?;
        Ok((h, payload))
    }
}

#[cfg(test)]
impl Client {
    /// Block until the server's close reaches this end: end of file after a graceful close,
    /// or a reset, which Windows sometimes sends instead. Panics if the server sends data or
    /// nothing arrives within ten seconds (a guard against hanging, not the synchronisation:
    /// a busy machine can take longer than the client's own I/O timeout to deliver the close).
    pub(crate) fn wait_for_peer_close(&self) {
        let mut probe = [0u8; 1];
        self.stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("read timeout");
        let peeked = self.stream.peek(&mut probe);
        self.stream
            .set_read_timeout(Some(self.timeout))
            .expect("read timeout");
        match peeked {
            Ok(0) => {}
            Err(e)
                if matches!(
                    e.kind(),
                    ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted
                ) => {}
            other => panic!("expected the server to close the connection, got {other:?}"),
        }
    }
}

enum Timeout {
    Timeout,
    Failed(Error),
}

impl From<Error> for Timeout {
    fn from(e: Error) -> Self {
        Self::Failed(e)
    }
}
