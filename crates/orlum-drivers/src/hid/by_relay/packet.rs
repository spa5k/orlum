// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Compx "BY" 2.4 GHz receiver 20-byte report `0x13` packet layer (portable, no I/O).
//!
//! Wire format (20 bytes including the leading report id):
//! - byte 0: `0x13` (report id)
//! - byte 1: command (on replies bit 7 = checksum/protocol error flag; match with `& 0x7F`)
//! - byte 2: total packet count of this message (1-based)
//! - byte 3: 0-based index of this packet
//! - byte 4: `(flags << 4) | body_len` (`body_len` in `0..=14`)
//! - bytes 5..=18: body (up to 14 bytes, zero-padded)
//! - byte 19: checksum = low byte of the sum of bytes `0..=18`
//!
//! Protocol notes: `docs/protocols/aula.md` ("The F75's 2.4 GHz receiver").

use orlum_core::{Error, Result};

/// HID report id of the 20-byte BY relay channel on collection `ff02:0002`.
pub(crate) const REPORT_ID: u8 = 0x13;
/// Total wire length of one report, including the report-id byte.
pub(crate) const REPORT_LEN: usize = 20;
/// Maximum payload bytes carried by a single packet (bytes 5..=18).
pub(crate) const MAX_BODY_LEN: usize = 14;
/// Index of the trailing 8-bit additive checksum byte.
pub(crate) const CHECKSUM_INDEX: usize = REPORT_LEN - 1;
/// Command-byte bit 7: set by the device when a checksum or command error occurs.
pub(crate) const ERROR_BIT: u8 = 0x80;

/// BY relay command bytes.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "protocol table: the skipped and never-sent commands are checked by the tests"
    )
)]
pub(crate) mod cmd {
    /// Read-only model/identity query (reply byte 10 / body byte 5 = model byte).
    pub(crate) const MODEL: u8 = 0x05;
    /// Unsolicited status frame pushed by the receiver; always skipped.
    pub(crate) const UNSOLICITED_STATUS: u8 = 0x0A;
    /// Read-only battery query (reply body `[level, power_state]`).
    pub(crate) const BATTERY: u8 = 0x4A;
    /// RAM-only live per-key / whole-board lighting frame (unacknowledged).
    pub(crate) const LIVE_FRAME: u8 = 0x88;

    /// The only commands this driver is permitted to transmit.
    pub(crate) const ALLOWED: [u8; 3] = [MODEL, BATTERY, LIVE_FRAME];

    /// Documented BY relay commands this driver must never transmit (flash-backed config
    /// and palette blocks, keymap/macros, DIY per-key flash, reset, undocumented init).
    pub(crate) const NEVER_SENT: [u8; 12] = [
        0x01, // write keymap
        0x02, // write DIY per-key colours
        0x03, // write macros
        0x04, // write config block (flash)
        0x06, // reset
        0x07, // undocumented vendor init
        0x09, // write palette block (flash)
        0x41, // read keymap
        0x42, // read DIY per-key colours
        0x43, // read macros
        0x44, // read config block
        0x49, // read palette block
    ];
}

/// High-nibble operation/mode flags in packet byte 4.
pub(crate) mod flags {
    /// Read query (`0x05`, `0x4A`, ...).
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "protocol table: queries are built with flags 0 directly; the tests use it"
        )
    )]
    pub(crate) const READ: u8 = 0;
    /// Block write (not used by this driver).
    #[expect(
        dead_code,
        reason = "protocol table: documents the block-write flag this driver never sends"
    )]
    pub(crate) const WRITE: u8 = 1;
    /// `0x88` live frame mode 1: per-key `R G B count slot...` colour groups.
    pub(crate) const FRAME_KEYS: u8 = 1;
    /// `0x88` live frame mode 2: single `R G B` colour for the whole board.
    pub(crate) const FRAME_BOARD: u8 = 2;
}

/// Low byte of the sum of bytes `0..19` (indices `0..=18`).
pub(crate) fn checksum(packet: &[u8]) -> u8 {
    let n = packet.len().min(CHECKSUM_INDEX);
    packet[..n].iter().fold(0u8, |acc, &b| acc.wrapping_add(b))
}

/// Encode a single 20-byte report `0x13` packet with its trailing checksum.
pub(crate) fn encode_packet(
    command: u8,
    total: u8,
    index: u8,
    flags: u8,
    body: &[u8],
) -> Result<[u8; REPORT_LEN]> {
    if body.len() > MAX_BODY_LEN {
        return Err(Error::invalid_params(format!(
            "BY relay packet body is {} bytes, maximum is {MAX_BODY_LEN}",
            body.len()
        )));
    }
    if flags > 0x0F {
        return Err(Error::invalid_params(format!(
            "BY relay packet flags 0x{flags:02X} must fit in 4 bits"
        )));
    }
    if total == 0 || index >= total {
        return Err(Error::invalid_params(format!(
            "BY relay packet index {index} invalid for total {total}"
        )));
    }
    let mut pkt = [0u8; REPORT_LEN];
    pkt[0] = REPORT_ID;
    pkt[1] = command;
    pkt[2] = total;
    pkt[3] = index;
    pkt[4] = (flags << 4) | (body.len() as u8);
    pkt[5..5 + body.len()].copy_from_slice(body);
    pkt[CHECKSUM_INDEX] = checksum(&pkt);
    Ok(pkt)
}

/// Split a message body into numbered 20-byte packets carrying up to 14 body bytes each.
/// An empty body produces one packet with `total = 1`, `index = 0`, `len = 0`.
pub(crate) fn split_message(command: u8, flags: u8, body: &[u8]) -> Result<Vec<[u8; REPORT_LEN]>> {
    if body.is_empty() {
        return Ok(vec![encode_packet(command, 1, 0, flags, &[])?]);
    }
    let total_usize = body.len().div_ceil(MAX_BODY_LEN);
    let total = u8::try_from(total_usize).map_err(|_| {
        Error::invalid_params(format!(
            "BY relay message of {} bytes needs {total_usize} packets (max 255)",
            body.len()
        ))
    })?;
    let mut out = Vec::with_capacity(total_usize);
    for (idx, chunk) in body.chunks(MAX_BODY_LEN).enumerate() {
        out.push(encode_packet(command, total, idx as u8, flags, chunk)?);
    }
    Ok(out)
}

/// A structurally valid, checksum-verified report `0x13` reply packet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ParsedPacket {
    /// Command byte masked with `& 0x7F`.
    pub command: u8,
    /// `true` when bit 7 (`0x80`) was set on the command byte (device flagged an error).
    pub error: bool,
    /// Total number of packets in this message (`>= 1`).
    pub total: u8,
    /// 0-based index of this packet (`< total`).
    pub index: u8,
    /// High nibble of byte 4.
    pub flags: u8,
    /// Packet body slice (`0..=14` bytes).
    pub body: Vec<u8>,
}

/// Validate and parse a raw 20-byte report `0x13` input packet. A packet that fails
/// structural validation is a `device_io` error naming what is wrong with it.
pub(crate) fn parse_packet(raw: &[u8]) -> Result<ParsedPacket> {
    if raw.len() != REPORT_LEN {
        return Err(Error::device_io(format!(
            "reply packet is {} bytes, not {REPORT_LEN}",
            raw.len()
        )));
    }
    let report_id = raw[0];
    if report_id != REPORT_ID {
        return Err(Error::device_io(format!(
            "reply packet has report id 0x{report_id:02X}, not 0x{REPORT_ID:02X}"
        )));
    }
    if checksum(raw) != raw[CHECKSUM_INDEX] {
        return Err(Error::device_io("reply packet has a bad checksum"));
    }
    let body_len = usize::from(raw[4] & 0x0F);
    if body_len > MAX_BODY_LEN {
        return Err(Error::device_io(format!(
            "reply packet body length {body_len} is over {MAX_BODY_LEN}"
        )));
    }
    let total = raw[2];
    let index = raw[3];
    if total == 0 || index >= total {
        return Err(Error::device_io(format!(
            "reply packet index {index} is outside a total of {total}"
        )));
    }
    Ok(ParsedPacket {
        command: raw[1] & !ERROR_BIT,
        error: (raw[1] & ERROR_BIT) != 0,
        total,
        index,
        flags: raw[4] >> 4,
        body: raw[5..5 + body_len].to_vec(),
    })
}

/// Outcome of pushing one parsed packet into [`Reassembler`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PushOutcome {
    /// Packet belonged to a different command (e.g. unsolicited `0x0A` status); ignored.
    Ignored,
    /// Packet accepted; more packets of the message are still missing.
    NeedMore,
    /// Every packet `0..total` has arrived.
    Complete,
}

/// Reassembles a single- or multi-packet reply for one expected command.
#[derive(Debug, Clone)]
pub(crate) struct Reassembler {
    expected_command: u8,
    total: Option<u8>,
    slots: Vec<Option<Vec<u8>>>,
    received: usize,
}

impl Reassembler {
    /// Create a reassembler expecting replies to `expected_command` (masked to 7 bits).
    pub(crate) fn new(expected_command: u8) -> Self {
        Self {
            expected_command: expected_command & !ERROR_BIT,
            total: None,
            slots: Vec::new(),
            received: 0,
        }
    }

    /// Feed one validated packet. Unrelated commands are ignored. A reply with error bit 7
    /// set, or a later packet that declares a different total than the first, is a
    /// `device_io` error.
    pub(crate) fn push(&mut self, pkt: ParsedPacket) -> Result<PushOutcome> {
        if pkt.command != self.expected_command {
            return Ok(PushOutcome::Ignored);
        }
        if pkt.error {
            return Err(Error::device_io(format!(
                "device flagged error bit on reply command 0x{:02X}",
                pkt.command | ERROR_BIT
            )));
        }
        match self.total {
            None => {
                self.total = Some(pkt.total);
                self.slots = vec![None; usize::from(pkt.total)];
            }
            Some(expected) if expected != pkt.total => {
                return Err(Error::device_io(format!(
                    "inconsistent reply packet count (expected {expected}, got {})",
                    pkt.total
                )));
            }
            Some(_) => {}
        }
        let slot = &mut self.slots[usize::from(pkt.index)];
        if slot.is_none() {
            self.received += 1;
        }
        *slot = Some(pkt.body);
        if self.is_complete() {
            Ok(PushOutcome::Complete)
        } else {
            Ok(PushOutcome::NeedMore)
        }
    }

    /// `true` once every packet `0..total` has been received.
    pub(crate) fn is_complete(&self) -> bool {
        self.total
            .is_some_and(|total| self.received == usize::from(total))
    }

    /// Concatenate all reassembled packet bodies in index order, or `None` if incomplete.
    pub(crate) fn take_body(self) -> Option<Vec<u8>> {
        if !self.is_complete() {
            return None;
        }
        let mut out = Vec::new();
        for chunk in self.slots {
            out.extend_from_slice(&chunk?);
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn golden_battery_query_frame() {
        let pkts = split_message(cmd::BATTERY, flags::READ, &[]).expect("battery query");
        assert_eq!(pkts.len(), 1);
        let mut want = [0u8; REPORT_LEN];
        want[..4].copy_from_slice(&[0x13, 0x4A, 0x01, 0x00]);
        want[19] = 0x5E;
        assert_eq!(pkts[0], want);
    }

    #[test]
    fn golden_model_query_frame() {
        let pkts = split_message(cmd::MODEL, flags::READ, &[]).expect("model query");
        assert_eq!(pkts.len(), 1);
        let mut want = [0u8; REPORT_LEN];
        want[..4].copy_from_slice(&[0x13, 0x05, 0x01, 0x00]);
        want[19] = 0x19;
        assert_eq!(pkts[0], want);
    }

    #[test]
    fn golden_whole_board_red_frame() {
        let pkt = encode_packet(
            cmd::LIVE_FRAME,
            1,
            0,
            flags::FRAME_BOARD,
            &[0xFF, 0x00, 0x00],
        )
        .expect("whole board red");
        let mut want = [0u8; REPORT_LEN];
        want[..8].copy_from_slice(&[0x13, 0x88, 0x01, 0x00, 0x23, 0xFF, 0x00, 0x00]);
        want[19] = 0xBE;
        assert_eq!(pkt, want);
    }

    #[test]
    fn golden_single_key_dark_blue_frame() {
        // Slot 0x2c (key U), RGB = (0x00, 0x00, 0x8b), count = 1.
        let pkt = encode_packet(
            cmd::LIVE_FRAME,
            1,
            0,
            flags::FRAME_KEYS,
            &[0x00, 0x00, 0x8B, 0x01, 0x2C],
        )
        .expect("single key");
        let mut want = [0u8; REPORT_LEN];
        want[..10].copy_from_slice(&[0x13, 0x88, 0x01, 0x00, 0x15, 0x00, 0x00, 0x8B, 0x01, 0x2C]);
        want[19] = 0x69;
        assert_eq!(pkt, want);
    }

    #[test]
    fn split_and_reassemble_multi_packet_message_out_of_order() {
        let payload: Vec<u8> = (0u8..31).collect(); // 14 + 14 + 3 = 3 packets
        let pkts = split_message(cmd::MODEL, flags::READ, &payload).expect("split");
        assert_eq!(pkts.len(), 3);
        assert_eq!(pkts[0][2..5], [3, 0, 14]);
        assert_eq!(pkts[1][2..5], [3, 1, 14]);
        assert_eq!(pkts[2][2..5], [3, 2, 3]);

        // Interleave an unsolicited 0x0A status packet and deliver packets out of order.
        let unsolicited = encode_packet(cmd::UNSOLICITED_STATUS, 1, 0, 0, &[1, 2]).expect("0a");
        let mut reasm = Reassembler::new(cmd::MODEL);
        assert_eq!(
            reasm
                .push(parse_packet(&unsolicited).expect("parse 0a"))
                .expect("push"),
            PushOutcome::Ignored
        );
        assert_eq!(
            reasm
                .push(parse_packet(&pkts[2]).expect("parse 2"))
                .expect("push"),
            PushOutcome::NeedMore
        );
        assert_eq!(
            reasm
                .push(parse_packet(&pkts[0]).expect("parse 0"))
                .expect("push"),
            PushOutcome::NeedMore
        );
        assert!(!reasm.is_complete());
        assert_eq!(
            reasm
                .push(parse_packet(&pkts[1]).expect("parse 1"))
                .expect("push"),
            PushOutcome::Complete
        );
        assert_eq!(reasm.take_body(), Some(payload));
    }

    #[test]
    fn reply_validation_rejects_bad_packets() {
        let mut good = [0u8; REPORT_LEN];
        good[..7].copy_from_slice(&[0x13, 0x4A, 0x01, 0x00, 0x02, 0x64, 0x01]);
        good[19] = 0xC5;
        let parsed = parse_packet(&good).expect("valid battery reply");
        assert_eq!(parsed.command, cmd::BATTERY);
        assert!(!parsed.error);
        assert_eq!(parsed.body, vec![0x64, 0x01]);

        // Short packet.
        let msg = |raw: &[u8]| parse_packet(raw).expect_err("invalid").message().to_owned();
        assert_eq!(msg(&good[..19]), "reply packet is 19 bytes, not 20");

        // Wrong report id.
        let mut bad_id = good;
        bad_id[0] = 0x08;
        bad_id[19] = checksum(&bad_id);
        assert_eq!(msg(&bad_id), "reply packet has report id 0x08, not 0x13");

        // Bad checksum.
        let mut bad_chk = good;
        bad_chk[19] ^= 0x01;
        assert_eq!(msg(&bad_chk), "reply packet has a bad checksum");

        // Body length > 14 (low nibble = 15).
        let mut bad_len = good;
        bad_len[4] = 0x0F;
        bad_len[19] = checksum(&bad_len);
        assert_eq!(msg(&bad_len), "reply packet body length 15 is over 14");

        // Index out of range (index == total) or total == 0.
        let mut bad_idx = good;
        bad_idx[2] = 1;
        bad_idx[3] = 1;
        bad_idx[19] = checksum(&bad_idx);
        assert_eq!(
            msg(&bad_idx),
            "reply packet index 1 is outside a total of 1"
        );

        let mut zero_total = good;
        zero_total[2] = 0;
        zero_total[3] = 0;
        zero_total[19] = checksum(&zero_total);
        assert_eq!(
            msg(&zero_total),
            "reply packet index 0 is outside a total of 0"
        );

        // Error bit 7 set on command byte.
        let mut err_pkt = good;
        err_pkt[1] = cmd::BATTERY | ERROR_BIT;
        err_pkt[19] = checksum(&err_pkt);
        let parsed_err = parse_packet(&err_pkt).expect("error bit still parses");
        assert_eq!(parsed_err.command, cmd::BATTERY);
        assert!(parsed_err.error);
        let mut reasm = Reassembler::new(cmd::BATTERY);
        let e = reasm.push(parsed_err).expect_err("error bit");
        assert_eq!(e.code(), orlum_core::ErrorCode::DeviceIo);
        assert_eq!(
            e.message(),
            "device flagged error bit on reply command 0xCA"
        );
    }

    #[test]
    fn reassembler_rejects_inconsistent_total() {
        let p0 = parse_packet(&encode_packet(cmd::MODEL, 2, 0, 0, &[1, 2]).expect("p0")).unwrap();
        let p1 = parse_packet(&encode_packet(cmd::MODEL, 3, 1, 0, &[3, 4]).expect("p1")).unwrap();
        let mut reasm = Reassembler::new(cmd::MODEL);
        assert_eq!(reasm.push(p0).expect("p0"), PushOutcome::NeedMore);
        assert_eq!(
            reasm.push(p1).expect_err("inconsistent").message(),
            "inconsistent reply packet count (expected 2, got 3)"
        );
    }
}
