// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! A DTLS 1.2 client for exactly one cipher suite, `TLS_PSK_WITH_AES_128_GCM_SHA256`
//! (0x00A8), as the Hue Entertainment API uses it. Written from RFC 6347 (DTLS 1.2),
//! RFC 5246 (TLS 1.2), RFC 4279 (PSK key exchange), RFC 5487 and RFC 5288 (AES-GCM cipher
//! suites) and RFC 7627 (extended master secret).
//!
//! What it does: one full handshake, with or without a HelloVerifyRequest cookie exchange;
//! PSK key exchange; the SHA-256 PRF; Finished verification in both directions; AES-128-GCM
//! records with an explicit nonce; epoch and sequence numbers; the retransmission timer for
//! handshake flights (RFC 6347 §4.2.4) including retransmitting the last flight when the
//! server repeats its own; handshake message reassembly; close_notify; sending application
//! data; noticing a fatal alert or close_notify from the server.
//!
//! What it does not do (rejected, or dropped where RFC 6347 says to drop): any other cipher
//! suite, certificates, session resumption, renegotiation, compression, receiving
//! application data (such records are dropped, so no replay window is kept), and records
//! that fail authentication (dropped silently, RFC 6347 §4.1.2.7).
//!
//! Key material (PSK, master secret, traffic keys) is zeroized when dropped.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::io::ErrorKind;
use std::net::UdpSocket;
use std::time::{Duration, Instant};

use aes_gcm::Aes128Gcm;
use aes_gcm::aead::{AeadInOut, KeyInit, Nonce, Tag};
use hmac::{Hmac, Mac};
use orlum_core::{Error, Result};
use sha2::{Digest, Sha256};
use zeroize::{Zeroize, Zeroizing};

/// `TLS_PSK_WITH_AES_128_GCM_SHA256`.
pub(crate) const CIPHER_SUITE: u16 = 0x00a8;
/// `TLS_EMPTY_RENEGOTIATION_INFO_SCSV` (RFC 5746): offered, so the server may confirm that it
/// will not renegotiate.
pub(crate) const SCSV_RENEGOTIATION: u16 = 0x00ff;
pub(crate) const EXT_EXTENDED_MASTER_SECRET: u16 = 0x0017;
pub(crate) const EXT_RENEGOTIATION_INFO: u16 = 0xff01;
/// DTLS 1.2 on the wire.
pub(crate) const VERSION: [u8; 2] = [0xfe, 0xfd];

pub(crate) const CT_CHANGE_CIPHER_SPEC: u8 = 20;
pub(crate) const CT_ALERT: u8 = 21;
pub(crate) const CT_HANDSHAKE: u8 = 22;
pub(crate) const CT_APPLICATION_DATA: u8 = 23;

pub(crate) const HS_CLIENT_HELLO: u8 = 1;
pub(crate) const HS_SERVER_HELLO: u8 = 2;
pub(crate) const HS_HELLO_VERIFY_REQUEST: u8 = 3;
pub(crate) const HS_CERTIFICATE: u8 = 11;
pub(crate) const HS_SERVER_KEY_EXCHANGE: u8 = 12;
pub(crate) const HS_CERTIFICATE_REQUEST: u8 = 13;
pub(crate) const HS_SERVER_HELLO_DONE: u8 = 14;
pub(crate) const HS_CLIENT_KEY_EXCHANGE: u8 = 16;
pub(crate) const HS_FINISHED: u8 = 20;

pub(crate) const ALERT_WARNING: u8 = 1;
pub(crate) const ALERT_FATAL: u8 = 2;
pub(crate) const ALERT_CLOSE_NOTIFY: u8 = 0;
pub(crate) const ALERT_BAD_RECORD_MAC: u8 = 20;
pub(crate) const ALERT_HANDSHAKE_FAILURE: u8 = 40;
pub(crate) const ALERT_DECRYPT_ERROR: u8 = 51;
pub(crate) const ALERT_UNKNOWN_PSK_IDENTITY: u8 = 115;

pub(crate) const RECORD_HEADER_LEN: usize = 13;
pub(crate) const HANDSHAKE_HEADER_LEN: usize = 12;
pub(crate) const EXPLICIT_NONCE_LEN: usize = 8;
pub(crate) const TAG_LEN: usize = 16;
pub(crate) const VERIFY_DATA_LEN: usize = 12;
/// Largest handshake message accepted (the server's messages here are tiny).
const MAX_MESSAGE: usize = 16 * 1024;
/// Record sequence numbers are 48 bits.
const MAX_SEQ: u64 = (1 << 48) - 1;
/// Upper bound of the retransmission timer (RFC 6347 §4.2.4.1).
const MAX_RETRANSMIT: Duration = Duration::from_secs(60);

// ---- PRF and key schedule (RFC 5246 §5, §6.3, §8.1; RFC 4279 §2; RFC 7627 §4) -------------

type HmacSha256 = Hmac<Sha256>;

fn hmac(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    let mut m = <HmacSha256 as KeyInit>::new_from_slice(key).expect("HMAC takes any key length");
    for p in parts {
        m.update(p);
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(&m.finalize().into_bytes());
    out
}

/// The TLS 1.2 PRF with SHA-256: `P_SHA256(secret, label + seed)`, filling `out`.
pub(crate) fn prf(secret: &[u8], label: &[u8], seed: &[u8], out: &mut [u8]) {
    let mut a = hmac(secret, &[label, seed]);
    let mut pos = 0;
    while pos < out.len() {
        let mut block = hmac(secret, &[&a, label, seed]);
        let n = (out.len() - pos).min(block.len());
        out[pos..pos + n].copy_from_slice(&block[..n]);
        block.zeroize();
        pos += n;
        let next = hmac(secret, &[&a]);
        a.zeroize();
        a = next;
    }
    a.zeroize();
}

/// The PSK premaster secret (RFC 4279 §2): `u16 N, N zero bytes, u16 N, psk`.
pub(crate) fn psk_premaster(psk: &[u8]) -> Zeroizing<Vec<u8>> {
    let n = u16::try_from(psk.len()).unwrap_or(u16::MAX);
    let mut v = Zeroizing::new(Vec::with_capacity(4 + 2 * psk.len()));
    v.extend_from_slice(&n.to_be_bytes());
    v.resize(2 + psk.len(), 0);
    v.extend_from_slice(&n.to_be_bytes());
    v.extend_from_slice(psk);
    v
}

/// The master secret, classic (RFC 5246 §8.1) or extended (RFC 7627 §4, `session_hash` is
/// the SHA-256 of the handshake messages up to and including ClientKeyExchange).
pub(crate) fn master_secret(
    premaster: &[u8],
    client_random: &[u8; 32],
    server_random: &[u8; 32],
    session_hash: Option<&[u8]>,
) -> Zeroizing<[u8; 48]> {
    let mut ms = Zeroizing::new([0u8; 48]);
    match session_hash {
        Some(h) => prf(premaster, b"extended master secret", h, &mut *ms),
        None => {
            let mut seed = [0u8; 64];
            seed[..32].copy_from_slice(client_random);
            seed[32..].copy_from_slice(server_random);
            prf(premaster, b"master secret", &seed, &mut *ms);
        }
    }
    ms
}

/// Traffic keys of `TLS_PSK_WITH_AES_128_GCM_SHA256` (no MAC keys; 4-byte implicit IVs).
pub(crate) struct KeyBlock {
    pub client_key: [u8; 16],
    pub server_key: [u8; 16],
    pub client_iv: [u8; 4],
    pub server_iv: [u8; 4],
}

impl Drop for KeyBlock {
    fn drop(&mut self) {
        self.client_key.zeroize();
        self.server_key.zeroize();
        self.client_iv.zeroize();
        self.server_iv.zeroize();
    }
}

impl fmt::Debug for KeyBlock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("KeyBlock(<redacted>)")
    }
}

/// Expand the master secret into traffic keys (RFC 5246 §6.3).
pub(crate) fn key_block(
    master: &[u8; 48],
    client_random: &[u8; 32],
    server_random: &[u8; 32],
) -> KeyBlock {
    let mut seed = [0u8; 64];
    seed[..32].copy_from_slice(server_random);
    seed[32..].copy_from_slice(client_random);
    let mut kb = Zeroizing::new([0u8; 40]);
    prf(master, b"key expansion", &seed, &mut *kb);
    let mut out = KeyBlock {
        client_key: [0; 16],
        server_key: [0; 16],
        client_iv: [0; 4],
        server_iv: [0; 4],
    };
    out.client_key.copy_from_slice(&kb[0..16]);
    out.server_key.copy_from_slice(&kb[16..32]);
    out.client_iv.copy_from_slice(&kb[32..36]);
    out.server_iv.copy_from_slice(&kb[36..40]);
    out
}

/// `verify_data` of a Finished message over the handshake messages so far.
pub(crate) fn verify_data(
    master: &[u8; 48],
    label: &[u8],
    transcript: &[u8],
) -> [u8; VERIFY_DATA_LEN] {
    let hash = Sha256::digest(transcript);
    let mut out = [0u8; VERIFY_DATA_LEN];
    prf(master, label, &hash, &mut out);
    out
}

/// Constant-time comparison.
pub(crate) fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

// ---- Record layer (RFC 6347 §4.1, RFC 5288 §3) ------------------------------------------

/// The 13-byte DTLS record header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RecordHeader {
    pub ctype: u8,
    pub version: [u8; 2],
    pub epoch: u16,
    pub seq: u64,
}

/// One record of a datagram.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Record<'a> {
    pub header: RecordHeader,
    pub fragment: &'a [u8],
}

/// The records of a datagram. Stops at the first truncated record.
pub(crate) fn parse_records(datagram: &[u8]) -> Vec<Record<'_>> {
    let mut out = Vec::new();
    let mut rest = datagram;
    while rest.len() >= RECORD_HEADER_LEN {
        let len = usize::from(u16::from_be_bytes([rest[11], rest[12]]));
        if rest.len() < RECORD_HEADER_LEN + len {
            break;
        }
        let seq = rest[5..11]
            .iter()
            .fold(0u64, |acc, b| (acc << 8) | u64::from(*b));
        out.push(Record {
            header: RecordHeader {
                ctype: rest[0],
                version: [rest[1], rest[2]],
                epoch: u16::from_be_bytes([rest[3], rest[4]]),
                seq,
            },
            fragment: &rest[RECORD_HEADER_LEN..RECORD_HEADER_LEN + len],
        });
        rest = &rest[RECORD_HEADER_LEN + len..];
    }
    out
}

fn push_record_header(out: &mut Vec<u8>, ctype: u8, epoch: u16, seq: u64, len: usize) {
    out.push(ctype);
    out.extend_from_slice(&VERSION);
    out.extend_from_slice(&epoch.to_be_bytes());
    out.extend_from_slice(&seq.to_be_bytes()[2..]);
    out.extend_from_slice(&u16::try_from(len).unwrap_or(u16::MAX).to_be_bytes());
}

/// An unprotected record (epoch 0).
pub(crate) fn plain_record(ctype: u8, epoch: u16, seq: u64, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(RECORD_HEADER_LEN + payload.len());
    push_record_header(&mut out, ctype, epoch, seq, payload.len());
    out.extend_from_slice(payload);
    out
}

fn seq_bytes(epoch: u16, seq: u64) -> [u8; 8] {
    ((u64::from(epoch) << 48) | (seq & MAX_SEQ)).to_be_bytes()
}

/// AES-128-GCM protection of one direction. The explicit nonce is the 64-bit
/// `epoch || sequence number`, so it never repeats under one key.
pub(crate) struct Protection {
    aead: Aes128Gcm,
    iv: [u8; 4],
}

impl fmt::Debug for Protection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Protection(<redacted>)")
    }
}

impl Drop for Protection {
    fn drop(&mut self) {
        self.iv.zeroize();
    }
}

impl Protection {
    pub(crate) fn new(key: &[u8; 16], iv: [u8; 4]) -> Self {
        Self {
            aead: Aes128Gcm::new_from_slice(key).expect("AES-128 takes a 16-byte key"),
            iv,
        }
    }

    fn nonce(&self, explicit: &[u8]) -> Option<Nonce<Aes128Gcm>> {
        let mut n = [0u8; 12];
        n[..4].copy_from_slice(&self.iv);
        n[4..].copy_from_slice(explicit);
        Nonce::<Aes128Gcm>::try_from(&n[..]).ok()
    }

    fn aad(epoch: u16, seq: u64, ctype: u8, version: [u8; 2], len: usize) -> [u8; 13] {
        let mut aad = [0u8; 13];
        aad[..8].copy_from_slice(&seq_bytes(epoch, seq));
        aad[8] = ctype;
        aad[9..11].copy_from_slice(&version);
        aad[11..].copy_from_slice(&u16::try_from(len).unwrap_or(u16::MAX).to_be_bytes());
        aad
    }

    /// A complete protected record.
    pub(crate) fn seal(
        &self,
        ctype: u8,
        epoch: u16,
        seq: u64,
        plaintext: &[u8],
    ) -> Result<Vec<u8>> {
        let explicit = seq_bytes(epoch, seq);
        let nonce = self
            .nonce(&explicit)
            .ok_or_else(|| Error::internal("bad AES-GCM nonce length"))?;
        let aad = Self::aad(epoch, seq, ctype, VERSION, plaintext.len());
        let mut buf = plaintext.to_vec();
        let tag = self
            .aead
            .encrypt_inout_detached(&nonce, &aad, buf.as_mut_slice().into())
            .map_err(|_| Error::internal("AES-GCM encryption failed"))?;
        let mut out =
            Vec::with_capacity(RECORD_HEADER_LEN + EXPLICIT_NONCE_LEN + buf.len() + TAG_LEN);
        push_record_header(
            &mut out,
            ctype,
            epoch,
            seq,
            EXPLICIT_NONCE_LEN + buf.len() + TAG_LEN,
        );
        out.extend_from_slice(&explicit);
        out.extend_from_slice(&buf);
        out.extend_from_slice(tag.as_slice());
        buf.zeroize();
        Ok(out)
    }

    /// The plaintext of a protected record, or `None` when it does not authenticate.
    pub(crate) fn open(&self, h: &RecordHeader, fragment: &[u8]) -> Option<Vec<u8>> {
        if fragment.len() < EXPLICIT_NONCE_LEN + TAG_LEN {
            return None;
        }
        let (explicit, rest) = fragment.split_at(EXPLICIT_NONCE_LEN);
        let (ct, tag) = rest.split_at(rest.len() - TAG_LEN);
        let nonce = self.nonce(explicit)?;
        let tag = Tag::<Aes128Gcm>::try_from(tag).ok()?;
        let aad = Self::aad(h.epoch, h.seq, h.ctype, h.version, ct.len());
        let mut buf = ct.to_vec();
        self.aead
            .decrypt_inout_detached(&nonce, &aad, buf.as_mut_slice().into(), &tag)
            .ok()?;
        Some(buf)
    }
}

// ---- Handshake messages (RFC 6347 §4.2.2) -----------------------------------------------

fn u24(n: usize) -> [u8; 3] {
    let b = u32::try_from(n).unwrap_or(u32::MAX).to_be_bytes();
    [b[1], b[2], b[3]]
}

/// A handshake message as one fragment. This is also the form the handshake hash covers.
pub(crate) fn handshake_message(msg_type: u8, message_seq: u16, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(HANDSHAKE_HEADER_LEN + body.len());
    out.push(msg_type);
    out.extend_from_slice(&u24(body.len()));
    out.extend_from_slice(&message_seq.to_be_bytes());
    out.extend_from_slice(&[0, 0, 0]);
    out.extend_from_slice(&u24(body.len()));
    out.extend_from_slice(body);
    out
}

/// One handshake fragment of a record.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Fragment<'a> {
    pub msg_type: u8,
    pub length: usize,
    pub message_seq: u16,
    pub offset: usize,
    pub body: &'a [u8],
}

fn read_u24(b: &[u8]) -> usize {
    (usize::from(b[0]) << 16) | (usize::from(b[1]) << 8) | usize::from(b[2])
}

/// The handshake fragments of a record, or `None` when the record is malformed.
pub(crate) fn parse_fragments(data: &[u8]) -> Option<Vec<Fragment<'_>>> {
    let mut out = Vec::new();
    let mut rest = data;
    while !rest.is_empty() {
        if rest.len() < HANDSHAKE_HEADER_LEN {
            return None;
        }
        let length = read_u24(&rest[1..4]);
        let message_seq = u16::from_be_bytes([rest[4], rest[5]]);
        let offset = read_u24(&rest[6..9]);
        let flen = read_u24(&rest[9..12]);
        if rest.len() < HANDSHAKE_HEADER_LEN + flen || offset + flen > length {
            return None;
        }
        out.push(Fragment {
            msg_type: rest[0],
            length,
            message_seq,
            offset,
            body: &rest[HANDSHAKE_HEADER_LEN..HANDSHAKE_HEADER_LEN + flen],
        });
        rest = &rest[HANDSHAKE_HEADER_LEN + flen..];
    }
    Some(out)
}

/// A complete handshake message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Message {
    pub msg_type: u8,
    pub seq: u16,
    pub body: Vec<u8>,
}

impl Message {
    /// The unfragmented encoding (what the handshake hash covers).
    pub(crate) fn encode(&self) -> Vec<u8> {
        handshake_message(self.msg_type, self.seq, &self.body)
    }
}

struct Partial {
    msg_type: u8,
    body: Vec<u8>,
    filled: Vec<bool>,
    missing: usize,
}

/// Joins handshake fragments into messages.
#[derive(Default)]
pub(crate) struct Reassembler {
    partial: HashMap<u16, Partial>,
}

impl Reassembler {
    /// Add a fragment; returns the message once all of it has arrived.
    pub(crate) fn push(&mut self, f: &Fragment<'_>) -> Result<Option<Message>> {
        if f.length > MAX_MESSAGE {
            return Err(protocol("handshake message too large"));
        }
        if f.offset == 0 && f.body.len() == f.length {
            self.partial.remove(&f.message_seq);
            return Ok(Some(Message {
                msg_type: f.msg_type,
                seq: f.message_seq,
                body: f.body.to_vec(),
            }));
        }
        let p = self
            .partial
            .entry(f.message_seq)
            .or_insert_with(|| Partial {
                msg_type: f.msg_type,
                body: vec![0; f.length],
                filled: vec![false; f.length],
                missing: f.length,
            });
        if p.msg_type != f.msg_type || p.body.len() != f.length {
            return Err(protocol("inconsistent handshake fragments"));
        }
        for (i, b) in f.body.iter().enumerate() {
            let at = f.offset + i;
            if !p.filled[at] {
                p.filled[at] = true;
                p.body[at] = *b;
                p.missing -= 1;
            }
        }
        if p.missing > 0 {
            return Ok(None);
        }
        let p = self
            .partial
            .remove(&f.message_seq)
            .ok_or_else(|| Error::internal("reassembly entry vanished"))?;
        Ok(Some(Message {
            msg_type: p.msg_type,
            seq: f.message_seq,
            body: p.body,
        }))
    }
}

/// A bounds-checked reader of handshake bodies.
pub(crate) struct Reader<'a>(pub &'a [u8]);

impl<'a> Reader<'a> {
    pub(crate) fn bytes(&mut self, n: usize) -> Option<&'a [u8]> {
        if self.0.len() < n {
            return None;
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Some(a)
    }
    pub(crate) fn u8(&mut self) -> Option<u8> {
        self.bytes(1).map(|b| b[0])
    }
    pub(crate) fn u16(&mut self) -> Option<u16> {
        self.bytes(2).map(|b| u16::from_be_bytes([b[0], b[1]]))
    }
    pub(crate) fn vec8(&mut self) -> Option<&'a [u8]> {
        let n = usize::from(self.u8()?);
        self.bytes(n)
    }
    pub(crate) fn vec16(&mut self) -> Option<&'a [u8]> {
        let n = usize::from(self.u16()?);
        self.bytes(n)
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// The ClientHello body: DTLS 1.2, no session id, our one suite plus the renegotiation SCSV,
/// no compression, and the extended_master_secret extension.
fn client_hello_body(random: &[u8; 32], cookie: &[u8]) -> Vec<u8> {
    let mut b = Vec::with_capacity(64 + cookie.len());
    b.extend_from_slice(&VERSION);
    b.extend_from_slice(random);
    b.push(0);
    b.push(u8::try_from(cookie.len()).unwrap_or(u8::MAX));
    b.extend_from_slice(cookie);
    b.extend_from_slice(&4u16.to_be_bytes());
    b.extend_from_slice(&CIPHER_SUITE.to_be_bytes());
    b.extend_from_slice(&SCSV_RENEGOTIATION.to_be_bytes());
    b.extend_from_slice(&[1, 0]);
    b.extend_from_slice(&4u16.to_be_bytes());
    b.extend_from_slice(&EXT_EXTENDED_MASTER_SECRET.to_be_bytes());
    b.extend_from_slice(&0u16.to_be_bytes());
    b
}

struct ServerHello {
    random: [u8; 32],
    ems: bool,
}

fn parse_server_hello(body: &[u8]) -> Result<ServerHello> {
    let bad = || protocol("malformed ServerHello");
    let mut r = Reader(body);
    let version = r.bytes(2).ok_or_else(bad)?;
    if version != VERSION {
        return Err(protocol(format!(
            "the server chose protocol version {:02x}{:02x}, not DTLS 1.2",
            version[0], version[1]
        )));
    }
    let mut random = [0u8; 32];
    random.copy_from_slice(r.bytes(32).ok_or_else(bad)?);
    let sid = r.vec8().ok_or_else(bad)?;
    if sid.len() > 32 {
        return Err(bad());
    }
    let suite = r.u16().ok_or_else(bad)?;
    if suite != CIPHER_SUITE {
        return Err(protocol(format!(
            "the server chose cipher suite 0x{suite:04x}; only 0x{CIPHER_SUITE:04x} is supported"
        )));
    }
    if r.u8().ok_or_else(bad)? != 0 {
        return Err(protocol("the server chose compression"));
    }
    let mut ems = false;
    if !r.is_empty() {
        let mut ext = Reader(r.vec16().ok_or_else(bad)?);
        while !ext.is_empty() {
            let kind = ext.u16().ok_or_else(bad)?;
            let data = ext.vec16().ok_or_else(bad)?;
            match kind {
                EXT_EXTENDED_MASTER_SECRET if data.is_empty() => ems = true,
                EXT_RENEGOTIATION_INFO if data == [0] => {}
                EXT_EXTENDED_MASTER_SECRET | EXT_RENEGOTIATION_INFO => return Err(bad()),
                // Other extensions do not change this suite's key schedule or records.
                _ => {}
            }
        }
        if !r.is_empty() {
            return Err(bad());
        }
    }
    Ok(ServerHello { random, ems })
}

fn protocol(msg: impl fmt::Display) -> Error {
    Error::device_io(format!("DTLS handshake failed: {msg}"))
}

/// The error for an alert from the peer.
pub(crate) fn alert_error(level: u8, desc: u8) -> Error {
    match desc {
        ALERT_CLOSE_NOTIFY => Error::device_io("the peer closed the DTLS connection")
            .with_reason(orlum_core::reason::OFFLINE),
        ALERT_BAD_RECORD_MAC | ALERT_DECRYPT_ERROR | ALERT_UNKNOWN_PSK_IDENTITY => {
            Error::permission_denied(format!(
                "the peer rejected the pre-shared key (DTLS alert {desc})"
            ))
            .with_reason(orlum_core::reason::ACCESS_DENIED)
        }
        ALERT_HANDSHAKE_FAILURE => Error::device_io(
            "the peer ended the DTLS handshake (handshake_failure: no shared cipher suite?)",
        ),
        _ => Error::device_io(format!("DTLS alert {desc} (level {level}) from the peer")),
    }
}

fn io_error(what: &str, e: &std::io::Error) -> Error {
    Error::device_io(format!("DTLS {what} failed: {e}")).with_reason(orlum_core::reason::OFFLINE)
}

// ---- Client -----------------------------------------------------------------------------

/// Handshake timing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DtlsConfig {
    /// First retransmission timeout; doubles on each retransmission up to 60 s.
    pub initial_timeout: Duration,
    /// Give up on the handshake after this long.
    pub handshake_timeout: Duration,
}

impl Default for DtlsConfig {
    fn default() -> Self {
        // RFC 6347 suggests 1 s; the bridge is on the local network, so start lower.
        Self {
            initial_timeout: Duration::from_millis(500),
            handshake_timeout: Duration::from_secs(6),
        }
    }
}

#[derive(Clone)]
enum Out {
    Plain(u8, Vec<u8>),
    Sealed(u8, Vec<u8>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Hello,
    ServerFlight,
    WaitFinished,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Continue,
    NewFlight,
    Retransmit,
    Done,
}

struct Handshake<'a> {
    socket: &'a UdpSocket,
    identity: &'a [u8],
    psk: &'a [u8],
    client_random: [u8; 32],
    server_random: [u8; 32],
    ems: bool,
    state: State,
    cookie: Vec<u8>,
    hello_verify_count: u8,
    seen_server_hello: bool,
    send_seq: u16,
    recv_seq: u16,
    epoch0_seq: u64,
    epoch1_seq: u64,
    transcript: Vec<u8>,
    flight: Vec<Out>,
    reasm: Reassembler,
    pending: BTreeMap<u16, Message>,
    write: Option<Protection>,
    read: Option<Protection>,
    master: Zeroizing<[u8; 48]>,
    server_ccs: bool,
}

impl Handshake<'_> {
    fn run(&mut self, cfg: &DtlsConfig) -> Result<()> {
        self.send_client_hello(Vec::new())?;
        let start = Instant::now();
        let overall = start + cfg.handshake_timeout;
        let mut timeout = cfg.initial_timeout;
        let mut resend_at = start + timeout;
        let mut buf = vec![0u8; 4096];
        loop {
            let now = Instant::now();
            if now >= overall {
                return Err(self.timeout_error());
            }
            if now >= resend_at {
                tracing::debug!(state = ?self.state, "DTLS: retransmitting flight");
                self.send_flight()?;
                timeout = (timeout * 2).min(MAX_RETRANSMIT);
                resend_at = now + timeout;
                continue;
            }
            let wait = (resend_at.min(overall) - now).max(Duration::from_millis(1));
            self.socket
                .set_read_timeout(Some(wait))
                .map_err(|e| io_error("socket setup", &e))?;
            let n = match self.socket.recv(&mut buf) {
                Ok(n) => n,
                Err(e)
                    if matches!(
                        e.kind(),
                        ErrorKind::WouldBlock
                            | ErrorKind::TimedOut
                            | ErrorKind::ConnectionReset
                            | ErrorKind::ConnectionRefused
                            | ErrorKind::Interrupted
                    ) =>
                {
                    continue;
                }
                Err(e) => return Err(io_error("receive", &e)),
            };
            match self.on_datagram(&buf[..n])? {
                Step::Done => return Ok(()),
                Step::NewFlight => {
                    timeout = cfg.initial_timeout;
                    resend_at = Instant::now() + timeout;
                }
                Step::Retransmit => {
                    self.send_flight()?;
                }
                Step::Continue => {}
            }
        }
    }

    fn timeout_error(&self) -> Error {
        let what = match self.state {
            State::Hello | State::ServerFlight => {
                "no answer to ClientHello (is the stream started and UDP port 2100 reachable?)"
            }
            State::WaitFinished => {
                "no valid Finished from the peer (the client key may be wrong, or the stream was \
                 stopped)"
            }
        };
        Error::device_io(format!("DTLS handshake timed out: {what}"))
            .with_reason(orlum_core::reason::OFFLINE)
    }

    fn send_flight(&mut self) -> Result<()> {
        let mut dgram = Vec::new();
        for item in &self.flight {
            match item {
                Out::Plain(ct, payload) => {
                    dgram.extend_from_slice(&plain_record(*ct, 0, self.epoch0_seq, payload));
                    self.epoch0_seq += 1;
                }
                Out::Sealed(ct, payload) => {
                    let w = self
                        .write
                        .as_ref()
                        .ok_or_else(|| Error::internal("DTLS: no write keys"))?;
                    dgram.extend_from_slice(&w.seal(*ct, 1, self.epoch1_seq, payload)?);
                    self.epoch1_seq += 1;
                }
            }
        }
        self.socket.send(&dgram).map_err(|e| io_error("send", &e))?;
        Ok(())
    }

    fn send_client_hello(&mut self, cookie: Vec<u8>) -> Result<()> {
        let body = client_hello_body(&self.client_random, &cookie);
        self.cookie = cookie;
        let msg = handshake_message(HS_CLIENT_HELLO, self.send_seq, &body);
        self.send_seq += 1;
        // Only the ClientHello the server answers with ServerHello is hashed (RFC 6347
        // §4.2.1), so the transcript restarts with every ClientHello.
        self.transcript.clone_from(&msg);
        self.flight = vec![Out::Plain(CT_HANDSHAKE, msg)];
        self.send_flight()
    }

    fn send_final_flight(&mut self) -> Result<()> {
        let id_len = u16::try_from(self.identity.len())
            .map_err(|_| Error::invalid_params("PSK identity too long"))?;
        let mut cke_body = Vec::with_capacity(2 + self.identity.len());
        cke_body.extend_from_slice(&id_len.to_be_bytes());
        cke_body.extend_from_slice(self.identity);
        let cke = handshake_message(HS_CLIENT_KEY_EXCHANGE, self.send_seq, &cke_body);
        self.send_seq += 1;
        self.transcript.extend_from_slice(&cke);

        let premaster = psk_premaster(self.psk);
        let session_hash = self.ems.then(|| Sha256::digest(&self.transcript));
        self.master = master_secret(
            &premaster,
            &self.client_random,
            &self.server_random,
            session_hash.as_deref(),
        );
        let kb = key_block(&self.master, &self.client_random, &self.server_random);
        self.write = Some(Protection::new(&kb.client_key, kb.client_iv));
        self.read = Some(Protection::new(&kb.server_key, kb.server_iv));

        let vd = verify_data(&self.master, b"client finished", &self.transcript);
        let fin = handshake_message(HS_FINISHED, self.send_seq, &vd);
        self.send_seq += 1;
        self.transcript.extend_from_slice(&fin);
        self.flight = vec![
            Out::Plain(CT_HANDSHAKE, cke),
            Out::Plain(CT_CHANGE_CIPHER_SPEC, vec![1]),
            Out::Sealed(CT_HANDSHAKE, fin),
        ];
        self.state = State::WaitFinished;
        self.send_flight()
    }

    fn on_datagram(&mut self, data: &[u8]) -> Result<Step> {
        let mut step = Step::Continue;
        for rec in parse_records(data) {
            if rec.header.version[0] != 0xfe {
                continue;
            }
            match (rec.header.epoch, rec.header.ctype) {
                (0, CT_HANDSHAKE) => {
                    let Some(frags) = parse_fragments(rec.fragment) else {
                        continue;
                    };
                    for f in &frags {
                        if let Some(msg) = self.reasm.push(f)? {
                            match self.on_message(msg)? {
                                Step::Continue => {}
                                Step::Retransmit if step == Step::Continue => {
                                    step = Step::Retransmit;
                                }
                                Step::Retransmit => {}
                                other => step = other,
                            }
                        }
                    }
                }
                (0, CT_ALERT) => on_alert(rec.fragment)?,
                (0, CT_CHANGE_CIPHER_SPEC) => {
                    if self.state == State::WaitFinished && rec.fragment == [1] {
                        self.server_ccs = true;
                    }
                }
                (1, ctype) => {
                    if !self.server_ccs {
                        continue;
                    }
                    let Some(read) = &self.read else {
                        continue;
                    };
                    let Some(plain) = read.open(&rec.header, rec.fragment) else {
                        continue;
                    };
                    match ctype {
                        CT_ALERT => on_alert(&plain)?,
                        CT_HANDSHAKE => {
                            let frags = parse_fragments(&plain)
                                .ok_or_else(|| protocol("malformed encrypted handshake"))?;
                            for f in &frags {
                                if let Some(msg) = self.reasm.push(f)?
                                    && self.on_server_finished(&msg)?
                                {
                                    return Ok(Step::Done);
                                }
                            }
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        Ok(step)
    }

    fn on_message(&mut self, msg: Message) -> Result<Step> {
        match self.state {
            State::Hello => match msg.msg_type {
                HS_HELLO_VERIFY_REQUEST => {
                    let bad = || protocol("malformed HelloVerifyRequest");
                    let mut r = Reader(&msg.body);
                    r.bytes(2).ok_or_else(bad)?;
                    let cookie = r.vec8().ok_or_else(bad)?.to_vec();
                    if cookie == self.cookie {
                        return Ok(Step::Continue);
                    }
                    self.hello_verify_count += 1;
                    if self.hello_verify_count > 4 {
                        return Err(protocol("too many HelloVerifyRequests"));
                    }
                    self.send_client_hello(cookie)?;
                    Ok(Step::NewFlight)
                }
                HS_SERVER_HELLO => {
                    self.recv_seq = msg.seq;
                    let base = msg.seq;
                    self.pending.retain(|seq, _| *seq > base);
                    self.pending.insert(msg.seq, msg);
                    self.state = State::ServerFlight;
                    self.drain_pending()
                }
                _ => {
                    // Possibly a later message of the server's flight that overtook the
                    // ServerHello.
                    if self.pending.len() < 8 {
                        self.pending.insert(msg.seq, msg);
                    }
                    Ok(Step::Continue)
                }
            },
            State::ServerFlight => {
                if msg.seq >= self.recv_seq && self.pending.len() < 8 {
                    self.pending.insert(msg.seq, msg);
                }
                self.drain_pending()
            }
            State::WaitFinished => {
                if msg.seq < self.recv_seq {
                    // The server repeated its flight: ours was lost (RFC 6347 §4.2.4).
                    Ok(Step::Retransmit)
                } else {
                    Err(protocol(format!(
                        "unexpected handshake message {} before Finished",
                        msg.msg_type
                    )))
                }
            }
        }
    }

    fn drain_pending(&mut self) -> Result<Step> {
        while let Some(msg) = self.pending.remove(&self.recv_seq) {
            self.recv_seq = self.recv_seq.wrapping_add(1);
            match msg.msg_type {
                HS_SERVER_HELLO if !self.seen_server_hello => {
                    let sh = parse_server_hello(&msg.body)?;
                    self.server_random = sh.random;
                    self.ems = sh.ems;
                    self.seen_server_hello = true;
                    self.transcript.extend_from_slice(&msg.encode());
                }
                HS_SERVER_KEY_EXCHANGE if self.seen_server_hello => {
                    // psk_identity_hint (RFC 4279 §2); the hint is not used.
                    let mut r = Reader(&msg.body);
                    if r.vec16().is_none() || !r.is_empty() {
                        return Err(protocol("malformed ServerKeyExchange"));
                    }
                    self.transcript.extend_from_slice(&msg.encode());
                }
                HS_SERVER_HELLO_DONE if self.seen_server_hello => {
                    if !msg.body.is_empty() {
                        return Err(protocol("malformed ServerHelloDone"));
                    }
                    self.transcript.extend_from_slice(&msg.encode());
                    self.pending.clear();
                    self.send_final_flight()?;
                    return Ok(Step::NewFlight);
                }
                HS_CERTIFICATE | HS_CERTIFICATE_REQUEST => {
                    return Err(Error::unsupported(
                        "DTLS handshake failed: the server asked for certificates; only PSK is \
                         supported",
                    ));
                }
                other => {
                    return Err(protocol(format!("unexpected handshake message {other}")));
                }
            }
        }
        Ok(Step::Continue)
    }

    fn on_server_finished(&mut self, msg: &Message) -> Result<bool> {
        if self.state != State::WaitFinished
            || msg.msg_type != HS_FINISHED
            || msg.seq != self.recv_seq
        {
            return Err(protocol("unexpected encrypted handshake message"));
        }
        let want = verify_data(&self.master, b"server finished", &self.transcript);
        if !ct_eq(&want, &msg.body) {
            return Err(Error::permission_denied(
                "DTLS handshake failed: the server's Finished did not verify (different key)",
            )
            .with_reason(orlum_core::reason::ACCESS_DENIED));
        }
        Ok(true)
    }
}

fn on_alert(data: &[u8]) -> Result<()> {
    if data.len() < 2 {
        return Ok(());
    }
    if data[0] == ALERT_FATAL || data[1] == ALERT_CLOSE_NOTIFY {
        return Err(alert_error(data[0], data[1]));
    }
    Ok(())
}

/// An established DTLS 1.2 PSK connection that sends application data.
pub(crate) struct DtlsClient {
    socket: UdpSocket,
    write: Protection,
    read: Protection,
    write_seq: u64,
    closed: bool,
}

impl fmt::Debug for DtlsClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DtlsClient")
            .field("peer", &self.socket.peer_addr().ok())
            .field("write_seq", &self.write_seq)
            .field("closed", &self.closed)
            .finish_non_exhaustive()
    }
}

impl DtlsClient {
    /// Run the handshake over `socket`, which must already be connected to the server.
    /// `identity` is the PSK identity, `psk` the raw pre-shared key.
    pub(crate) fn connect(
        socket: UdpSocket,
        identity: &[u8],
        psk: &[u8],
        cfg: &DtlsConfig,
    ) -> Result<Self> {
        if identity.is_empty() || identity.len() > usize::from(u16::MAX) {
            return Err(Error::invalid_params("bad PSK identity length"));
        }
        if psk.is_empty() || psk.len() > usize::from(u16::MAX) {
            return Err(Error::invalid_params("bad pre-shared key length"));
        }
        socket
            .peer_addr()
            .map_err(|e| Error::internal("DTLS socket is not connected").with_source(e))?;
        let mut client_random = [0u8; 32];
        getrandom::fill(&mut client_random)
            .map_err(|e| Error::internal("no random numbers for DTLS").with_source(e))?;
        let mut hs = Handshake {
            socket: &socket,
            identity,
            psk,
            client_random,
            server_random: [0; 32],
            ems: false,
            state: State::Hello,
            cookie: Vec::new(),
            hello_verify_count: 0,
            seen_server_hello: false,
            send_seq: 0,
            recv_seq: 0,
            epoch0_seq: 0,
            epoch1_seq: 0,
            transcript: Vec::new(),
            flight: Vec::new(),
            reasm: Reassembler::default(),
            pending: BTreeMap::new(),
            write: None,
            read: None,
            master: Zeroizing::new([0; 48]),
            server_ccs: false,
        };
        hs.run(cfg)?;
        let write_seq = hs.epoch1_seq;
        let (Some(write), Some(read)) = (hs.write.take(), hs.read.take()) else {
            return Err(Error::internal("DTLS handshake finished without keys"));
        };
        drop(hs);
        socket
            .set_nonblocking(true)
            .map_err(|e| io_error("socket setup", &e))?;
        Ok(Self {
            socket,
            write,
            read,
            write_seq,
            closed: false,
        })
    }

    /// Send one application data record. A datagram the OS cannot queue right now is dropped
    /// (the stream repeats frames anyway).
    pub(crate) fn send(&mut self, data: &[u8]) -> Result<()> {
        if self.closed {
            return Err(Error::device_io("the DTLS connection is closed")
                .with_reason(orlum_core::reason::OFFLINE));
        }
        if self.write_seq >= MAX_SEQ {
            return Err(Error::device_io(
                "DTLS sequence numbers are used up; reconnect",
            ));
        }
        let record = self
            .write
            .seal(CT_APPLICATION_DATA, 1, self.write_seq, data)?;
        self.write_seq += 1;
        match self.socket.send(&record) {
            Ok(_) => Ok(()),
            Err(e) if e.kind() == ErrorKind::WouldBlock => Ok(()),
            Err(e) => Err(io_error("send", &e)),
        }
    }

    /// Check, without blocking, whether the server ended the connection (close_notify, a
    /// fatal alert, or an ICMP "port unreachable").
    pub(crate) fn poll(&mut self) -> Result<()> {
        if self.closed {
            return Err(Error::device_io("the DTLS connection is closed")
                .with_reason(orlum_core::reason::OFFLINE));
        }
        let mut buf = [0u8; 2048];
        for _ in 0..16 {
            match self.socket.recv(&mut buf) {
                Ok(n) => {
                    for rec in parse_records(&buf[..n]) {
                        if rec.header.epoch != 1 || rec.header.ctype != CT_ALERT {
                            continue;
                        }
                        if let Some(p) = self.read.open(&rec.header, rec.fragment)
                            && let Err(e) = on_alert(&p)
                        {
                            self.closed = true;
                            return Err(e);
                        }
                    }
                }
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {
                    return Ok(());
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        ErrorKind::ConnectionReset | ErrorKind::ConnectionRefused
                    ) =>
                {
                    self.closed = true;
                    return Err(Error::device_io("the peer is no longer listening")
                        .with_reason(orlum_core::reason::OFFLINE));
                }
                Err(e) => return Err(io_error("receive", &e)),
            }
        }
        Ok(())
    }

    /// Send close_notify. Later sends fail.
    pub(crate) fn close(&mut self) -> Result<()> {
        if self.closed {
            return Ok(());
        }
        self.closed = true;
        let record = self.write.seal(
            CT_ALERT,
            1,
            self.write_seq,
            &[ALERT_WARNING, ALERT_CLOSE_NOTIFY],
        )?;
        self.write_seq += 1;
        match self.socket.send(&record) {
            Ok(_) => Ok(()),
            Err(e) if e.kind() == ErrorKind::WouldBlock => Ok(()),
            Err(e) => Err(io_error("send", &e)),
        }
    }
}

impl Drop for DtlsClient {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        let s: String = s.chars().filter(char::is_ascii_hexdigit).collect();
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    /// The widely published TLS 1.2 PRF (SHA-256) test vector; cross-checked with
    /// `openssl kdf ... TLS1-PRF`.
    #[test]
    fn prf_sha256_test_vector() {
        let secret = hex("9b be 43 6b a9 40 f0 17 b1 76 52 84 9a 71 db 35");
        let seed = hex("a0 ba 9f 93 6c da 31 18 27 a6 f7 96 ff d5 19 8c");
        let want = hex(
            "e3 f2 29 ba 72 7b e1 7b 8d 12 26 20 55 7c d4 53 c2 aa b2 1d 07 c3 d4 95 32 9b 52 d4
             e6 1e db 5a 6b 30 17 91 e9 0d 35 c9 c9 a4 6b 4e 14 ba f9 af 0f a0 22 f7 07 7d ef 17
             ab fd 37 97 c0 56 4b ab 4f bc 91 66 6e 9d ef 9b 97 fc e3 4f 79 67 89 ba a4 80 82 d1
             22 ee 42 c5 a7 2e 5a 51 10 ff f7 01 87 34 7b 66",
        );
        let mut out = vec![0u8; 100];
        prf(&secret, b"test label", &seed, &mut out);
        assert_eq!(out, want);
    }

    #[test]
    fn psk_premaster_layout() {
        let pm = psk_premaster(&[0xaa, 0xbb]);
        assert_eq!(&pm[..], &[0, 2, 0, 0, 0, 2, 0xaa, 0xbb]);
    }

    #[test]
    fn record_protection_round_trip() {
        let key = [7u8; 16];
        let iv = [1, 2, 3, 4];
        let p = Protection::new(&key, iv);
        let rec = p.seal(CT_APPLICATION_DATA, 1, 5, b"hello").unwrap();
        assert_eq!(rec.len(), RECORD_HEADER_LEN + 8 + 5 + 16);
        assert_eq!(rec[0], CT_APPLICATION_DATA);
        assert_eq!(&rec[1..3], &VERSION);
        assert_eq!(&rec[3..5], &[0, 1]);
        assert_eq!(&rec[5..11], &[0, 0, 0, 0, 0, 5]);
        // The explicit nonce is epoch || sequence number.
        assert_eq!(&rec[13..21], &[0, 1, 0, 0, 0, 0, 0, 5]);
        let parsed = parse_records(&rec);
        assert_eq!(parsed.len(), 1);
        let r = parsed[0];
        assert_eq!(r.header.seq, 5);
        assert_eq!(p.open(&r.header, r.fragment).unwrap(), b"hello");
        // Tampering with the ciphertext, the header (AAD) or the key fails.
        let mut bad = rec.clone();
        bad[22] ^= 1;
        let b = parse_records(&bad)[0];
        assert!(p.open(&b.header, b.fragment).is_none());
        let mut h = r.header;
        h.seq = 6;
        assert!(p.open(&h, r.fragment).is_none());
        let other = Protection::new(&[8u8; 16], iv);
        assert!(other.open(&r.header, r.fragment).is_none());
    }

    #[test]
    fn reassembles_fragments() {
        let msg = handshake_message(HS_SERVER_HELLO, 3, b"abcdef");
        let frags = parse_fragments(&msg).unwrap();
        assert_eq!(frags.len(), 1);
        let mut r = Reassembler::default();
        assert_eq!(r.push(&frags[0]).unwrap().unwrap().encode(), msg);
        let part = |off: usize, body: &'static [u8]| Fragment {
            msg_type: HS_SERVER_HELLO,
            length: 6,
            message_seq: 4,
            offset: off,
            body,
        };
        assert!(r.push(&part(3, b"def")).unwrap().is_none());
        assert!(r.push(&part(0, b"ab")).unwrap().is_none());
        let done = r.push(&part(1, b"bc")).unwrap().unwrap();
        assert_eq!(done.body, b"abcdef");
        assert_eq!(done.seq, 4);
        assert!(parse_fragments(&msg[..14]).is_none());
    }

    #[test]
    fn key_types_do_not_print_keys() {
        let p = Protection::new(&[0x42; 16], [0x43; 4]);
        let kb = key_block(&[0x44; 48], &[1; 32], &[2; 32]);
        let s = format!("{p:?} {kb:?}");
        assert!(s.contains("redacted"));
        assert!(!s.contains("66"), "{s}");
    }
}
