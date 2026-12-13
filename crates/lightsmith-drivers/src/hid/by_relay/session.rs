// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Compx "BY" 2.4 GHz receiver 20-byte report `0x13` protocol session over [`Transport`].
//!
//! Pure protocol code; builds and runs tests on every OS. Every write passes through
//! [`send_packet`], which enforces the command allow-list (`0x05` model query, `0x4A`
//! battery query, `0x88` RAM-only live frame) and never uses HID feature reports.
//!
//! Protocol notes: `docs/protocols/aula.md` ("The F75's 2.4 GHz receiver").

use std::time::{Duration, Instant};

use lightsmith_core::{Error, Result};

use super::packet::{
    CHECKSUM_INDEX, PushOutcome, REPORT_ID, REPORT_LEN, ReassembleError, Reassembler, checksum,
    cmd, parse_packet,
};
use crate::transport::Transport;

/// HID vendor usage page of the BY relay collection.
pub const USAGE_PAGE: u16 = 0xFF02;
/// HID vendor usage of the BY relay collection.
pub const USAGE: u16 = 0x0002;
/// How long one read query waits for its reply (measured in `docs/protocols/aula.md`).
pub const REPLY_TIMEOUT: Duration = Duration::from_millis(300);
/// How long one model query attempt waits for its reply. Longer than [`REPLY_TIMEOUT`]
/// because the model reply has never been timed on the owner's receiver.
pub const MODEL_REPLY_TIMEOUT: Duration = Duration::from_millis(500);
/// Pause before retrying a silent battery query once (a keyboard just switched to 2.4 GHz
/// misses the first question).
pub const RETRY_WAIT: Duration = Duration::from_millis(200);
/// Upper bound on unrelated input reports (such as unsolicited `0x0A` status frames)
/// skipped during a single query attempt.
const MAX_SKIP_PACKETS: usize = 16;
/// Byte offset of the model byte inside the command `0x05` reply body (reply byte 10).
const MODEL_BODY_INDEX: usize = 5;
/// Battery state byte for running on battery power (level in byte 5 is real).
const BATTERY_STATE_ON_BATTERY: u8 = 0x01;
/// High nibble mask of the battery state byte (`0x10` while charging on the cable).
const BATTERY_STATE_CHARGING_MASK: u8 = 0xF0;

/// Decoded battery reading from a command `0x4A` reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BatteryReading {
    /// Charge percentage (`1..=100`), or `None` while on the cable where the receiver pins
    /// the level byte at 100 regardless of actual charge.
    pub level: Option<u8>,
    /// `true` while charging / on the cable (high nibble of the state byte is non-zero).
    pub charging: bool,
}

/// Outcome of one request/reply exchange.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueryOutcome {
    Reply(Vec<u8>),
    Timeout,
    DeviceError(String),
}

/// Transmit one validated 20-byte report `0x13` packet.
///
/// Enforces the strict command allow-list (`0x05`, `0x4A`, `0x88`), report id (`0x13`) and
/// checksum before touching the transport. Never calls feature-report APIs.
pub fn send_packet(t: &mut dyn Transport, pkt: &[u8; REPORT_LEN]) -> Result<()> {
    if pkt[0] != REPORT_ID {
        return Err(Error::internal(format!(
            "by_relay_keyboard: refusing to send report id 0x{:02X} (expected 0x{REPORT_ID:02X})",
            pkt[0]
        )));
    }
    if !cmd::ALLOWED.contains(&pkt[1]) {
        return Err(Error::internal(format!(
            "by_relay_keyboard: refusing to send disallowed command 0x{:02X}",
            pkt[1]
        )));
    }
    let want_chk = checksum(pkt);
    if pkt[CHECKSUM_INDEX] != want_chk {
        return Err(Error::internal(format!(
            "by_relay_keyboard: refusing to send packet with invalid checksum 0x{:02X} (expected 0x{want_chk:02X})",
            pkt[CHECKSUM_INDEX]
        )));
    }
    t.write(pkt)?;
    Ok(())
}

/// Build an empty read query with the given packet-count byte.
///
/// Vendor tools disagree on byte 2 of a read query: MCHOSE M HUB sends `total = 1`
/// (`13 4a 01 00 … 5e`), the sanshoku F75 bench sends it zeroed (`13 4a 00 … 5d`). Both
/// battery forms are answered; `total = 0` cannot come from [`encode_packet`], which only
/// builds well-formed numbered packets.
pub fn read_query(command: u8, total: u8) -> [u8; REPORT_LEN] {
    let mut pkt = [0u8; REPORT_LEN];
    pkt[0] = REPORT_ID;
    pkt[1] = command;
    pkt[2] = total;
    pkt[CHECKSUM_INDEX] = checksum(&pkt);
    pkt
}

/// Send one single-packet read query and collect/reassemble its reply until `timeout`.
/// Unrelated frames (such as unsolicited `0x0A` status packets) are skipped.
pub fn query_reply(t: &mut dyn Transport, command: u8, timeout: Duration) -> Result<QueryOutcome> {
    query_reply_with(t, &read_query(command, 1), timeout)
}

/// [`query_reply`] for a prepared request packet (see [`read_query`]).
fn query_reply_with(
    t: &mut dyn Transport,
    req: &[u8; REPORT_LEN],
    timeout: Duration,
) -> Result<QueryOutcome> {
    let command = req[1];
    send_packet(t, req)?;

    let deadline = Instant::now() + timeout;
    let mut buf = [0u8; REPORT_LEN];
    let mut reasm = Reassembler::new(command);
    let mut skipped = 0usize;

    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Ok(QueryOutcome::Timeout);
        }
        let n = t.read_timeout(&mut buf, left)?;
        if n == 0 {
            return Ok(QueryOutcome::Timeout);
        }
        let Ok(pkt) = parse_packet(&buf[..n]) else {
            skipped += 1;
            if skipped > MAX_SKIP_PACKETS {
                return Ok(QueryOutcome::Timeout);
            }
            continue;
        };
        match reasm.push(pkt) {
            Ok(PushOutcome::Ignored) => {
                skipped += 1;
                if skipped > MAX_SKIP_PACKETS {
                    return Ok(QueryOutcome::Timeout);
                }
            }
            Ok(PushOutcome::NeedMore) => {}
            Ok(PushOutcome::Complete) => {
                return Ok(QueryOutcome::Reply(reasm.take_body().unwrap_or_default()));
            }
            Err(ReassembleError::DeviceErrorBit(raw_cmd)) => {
                return Ok(QueryOutcome::DeviceError(format!(
                    "device flagged error bit on reply command 0x{raw_cmd:02X}"
                )));
            }
            Err(ReassembleError::InconsistentTotal { expected, got }) => {
                return Ok(QueryOutcome::DeviceError(format!(
                    "inconsistent reply packet count (expected {expected}, got {got})"
                )));
            }
        }
    }
}

/// Ask the read-only model query and return the model byte at reply byte 10 (body byte 5).
///
/// Two attempts: `13 05 01 00 … 19` (M HUB form), then `13 05 00 00 … 18` (sanshoku form)
/// after `retry_wait`, each waiting [`MODEL_REPLY_TIMEOUT`]. A keyboard can miss the first
/// question after a quiet spell, and firmware batches may accept only one form.
///
/// Returns `Ok(None)` when neither attempt gets a usable reply (silence, error bit, or a
/// body too short to hold the model byte); `Err` only on transport I/O failures. Callers
/// confirm the keyboard is present with [`probe_presence`] first, so `None` here means
/// "present but does not identify itself", not "asleep".
pub fn query_model(t: &mut dyn Transport, retry_wait: Duration) -> Result<Option<u8>> {
    for (attempt, total) in [1u8, 0u8].into_iter().enumerate() {
        if attempt > 0 && !retry_wait.is_zero() {
            std::thread::sleep(retry_wait);
        }
        match query_reply_with(t, &read_query(cmd::MODEL, total), MODEL_REPLY_TIMEOUT)? {
            QueryOutcome::Reply(body) => match body.get(MODEL_BODY_INDEX) {
                Some(&b) => return Ok(Some(b)),
                None => tracing::debug!(
                    body_len = body.len(),
                    "BY relay model reply too short to hold the model byte"
                ),
            },
            QueryOutcome::Timeout => {
                tracing::debug!(total, "no reply to BY relay model query");
            }
            QueryOutcome::DeviceError(msg) => {
                tracing::debug!(total, error = %msg, "BY relay model query rejected");
            }
        }
    }
    Ok(None)
}

/// Answer to the presence probe ([`probe_presence`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    /// The keyboard answered the battery query; the reading if its power state is known.
    Answered(Option<BatteryReading>),
    /// No answer to either battery question (asleep, off, on its cable, or out of range).
    Silent,
}

/// Probe for the keyboard with the battery query (`13 4a 01 00 … 5e`), the one read the
/// owner's F75 receiver is measured to answer, retrying once after `retry_wait`.
pub fn probe_presence(t: &mut dyn Transport, retry_wait: Duration) -> Result<Presence> {
    let outcome = match query_reply(t, cmd::BATTERY, REPLY_TIMEOUT)? {
        QueryOutcome::Timeout => {
            if !retry_wait.is_zero() {
                std::thread::sleep(retry_wait);
            }
            query_reply(t, cmd::BATTERY, REPLY_TIMEOUT)?
        }
        other => other,
    };
    Ok(match outcome {
        QueryOutcome::Reply(body) => Presence::Answered(decode_battery(&body)),
        // A flagged reply still proves something answered on the far side of the receiver.
        QueryOutcome::DeviceError(_) => Presence::Answered(None),
        QueryOutcome::Timeout => Presence::Silent,
    })
}

/// The `offline` open error for a keyboard that answered nothing.
pub fn offline_error() -> Error {
    Error::device_io(format!(
        "no reply to the BY relay battery query within {} ms (asked twice)",
        REPLY_TIMEOUT.as_millis()
    ))
    .with_reason("offline")
    .with_hint(
        "The keyboard behind this 2.4 GHz receiver did not answer; it may be asleep, switched off, on its cable, or out of range. Lightsmith asks again every minute or so and opens it once it answers; pressing a key wakes it.",
    )
}

/// Decode a command `0x4A` reply body (`[level, state]`) into a [`BatteryReading`].
///
/// - State byte high nibble non-zero (e.g. `0x10` while on the cable): reports charging with
///   no level (the receiver pins the level byte at 100 on the cable).
/// - State byte `0x01` (on battery): reports discharging with level `1..=100`.
/// - Any other state or out-of-range level returns `None` rather than guessing.
pub fn decode_battery(body: &[u8]) -> Option<BatteryReading> {
    if body.len() < 2 {
        return None;
    }
    let raw_level = body[0];
    let state = body[1];
    if (state & BATTERY_STATE_CHARGING_MASK) != 0 {
        return Some(BatteryReading {
            level: None,
            charging: true,
        });
    }
    if state == BATTERY_STATE_ON_BATTERY && (1..=100).contains(&raw_level) {
        return Some(BatteryReading {
            level: Some(raw_level),
            charging: false,
        });
    }
    None
}

/// Send the read-only battery query (`13 4a 01 00 ... 5e`), retrying once after
/// `retry_wait` if the first question goes unanswered.
///
/// Returns `Ok(None)` when the keyboard is silent (asleep/out of range) or returns an
/// unrecognised power state; returns `Err` only on transport I/O failures.
pub fn query_battery(
    t: &mut dyn Transport,
    retry_wait: Duration,
) -> Result<Option<BatteryReading>> {
    Ok(match probe_presence(t, retry_wait)? {
        Presence::Answered(reading) => reading,
        Presence::Silent => None,
    })
}

/// Write every packet of one live `0x88` lighting frame (unacknowledged).
pub fn write_live_frame(t: &mut dyn Transport, packets: &[[u8; REPORT_LEN]]) -> Result<()> {
    for pkt in packets {
        send_packet(t, pkt)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::packet::encode_packet;
    use super::*;
    use crate::transport::{RecordingTransport, TransportOp};

    #[test]
    fn decode_battery_handles_battery_cable_and_invalid_states() {
        // Measured on owner's F75: 100%, on battery.
        assert_eq!(
            decode_battery(&[0x64, 0x01]),
            Some(BatteryReading {
                level: Some(100),
                charging: false,
            })
        );
        // Measured in sanshoku: 97%, on battery.
        assert_eq!(
            decode_battery(&[0x61, 0x01]),
            Some(BatteryReading {
                level: Some(97),
                charging: false,
            })
        );
        // Measured on cable: state 0x10 pins level at 100 -> charging with no level.
        assert_eq!(
            decode_battery(&[0x64, 0x10]),
            Some(BatteryReading {
                level: None,
                charging: true,
            })
        );
        // Out-of-range level or unknown state -> None.
        assert_eq!(decode_battery(&[0x00, 0x01]), None);
        assert_eq!(decode_battery(&[0x65, 0x01]), None);
        assert_eq!(decode_battery(&[0x50, 0x00]), None);
        assert_eq!(decode_battery(&[0x50]), None);
    }

    #[test]
    fn send_packet_rejects_every_command_outside_allow_list() {
        for command in 0u8..=u8::MAX {
            let mut t = RecordingTransport::new();
            let pkt = encode_packet(command, 1, 0, 0, &[]).expect("encode");
            let res = send_packet(&mut t, &pkt);
            if cmd::ALLOWED.contains(&command) {
                assert!(res.is_ok(), "allowed command 0x{command:02X} rejected");
                assert_eq!(t.ops(), &[TransportOp::Write(pkt.to_vec())]);
            } else {
                assert!(
                    res.is_err(),
                    "disallowed command 0x{command:02X} must be rejected"
                );
                assert!(
                    t.ops().is_empty(),
                    "disallowed command 0x{command:02X} must not touch transport"
                );
            }
        }
    }

    #[test]
    fn query_model_skips_unsolicited_status_and_reads_byte_10() {
        let unsolicited = encode_packet(cmd::UNSOLICITED_STATUS, 1, 0, 0, &[0x01, 0x02]).unwrap();
        let reply = encode_packet(
            cmd::MODEL,
            1,
            0,
            0,
            &[0x03, 0x00, 0x00, 0x00, 0x00, 0xCD, 0x01, 0x00, 0x00, 0x00],
        )
        .unwrap();
        let mut t = RecordingTransport::with_reads([unsolicited.to_vec(), reply.to_vec()]);
        assert_eq!(
            query_model(&mut t, Duration::ZERO).expect("model"),
            Some(0xCD)
        );
    }

    fn writes(t: &RecordingTransport) -> Vec<Vec<u8>> {
        t.ops()
            .iter()
            .filter_map(|op| match op {
                TransportOp::Write(b) => Some(b.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn query_model_asks_both_forms_then_reports_unknown() {
        let mut t = RecordingTransport::with_reads([Vec::new(), Vec::new()]);
        assert_eq!(query_model(&mut t, Duration::ZERO).expect("io ok"), None);
        let mut first = [0u8; REPORT_LEN];
        first[..4].copy_from_slice(&[0x13, 0x05, 0x01, 0x00]);
        first[19] = 0x19;
        let mut second = [0u8; REPORT_LEN];
        second[..2].copy_from_slice(&[0x13, 0x05]);
        second[19] = 0x18;
        assert_eq!(writes(&t), vec![first.to_vec(), second.to_vec()]);
    }

    #[test]
    fn query_model_second_form_answers() {
        let reply = encode_packet(
            cmd::MODEL,
            1,
            0,
            0,
            &[0x03, 0x00, 0x00, 0x00, 0x00, 0xCD, 0x01, 0x00, 0x00, 0x00],
        )
        .unwrap();
        let mut t = RecordingTransport::with_reads([Vec::new(), reply.to_vec()]);
        assert_eq!(
            query_model(&mut t, Duration::ZERO).expect("model"),
            Some(0xCD)
        );
    }

    #[test]
    fn read_query_forms_pass_the_send_guard() {
        for total in [0u8, 1] {
            let mut t = RecordingTransport::new();
            send_packet(&mut t, &read_query(cmd::BATTERY, total)).expect("battery form");
            send_packet(&mut t, &read_query(cmd::MODEL, total)).expect("model form");
        }
        assert_eq!(read_query(cmd::BATTERY, 1)[19], 0x5E);
        assert_eq!(read_query(cmd::BATTERY, 0)[19], 0x5D);
    }

    #[test]
    fn silent_presence_probe_and_offline_error() {
        let mut t = RecordingTransport::with_reads([Vec::new(), Vec::new()]);
        assert_eq!(
            probe_presence(&mut t, Duration::ZERO).expect("io ok"),
            Presence::Silent
        );
        assert_eq!(writes(&t).len(), 2);
        let err = offline_error();
        assert_eq!(err.reason(), Some("offline"));
        assert_eq!(
            crate::classify_open_error(&err),
            Some(lightsmith_core::DeviceStatus::Offline)
        );
    }

    #[test]
    fn presence_probe_answered_even_with_unknown_power_state() {
        let reply = encode_packet(cmd::BATTERY, 1, 0, 0, &[0x50, 0x00]).unwrap();
        let mut t = RecordingTransport::with_reads([reply.to_vec()]);
        assert_eq!(
            probe_presence(&mut t, Duration::ZERO).expect("io ok"),
            Presence::Answered(None)
        );
    }

    #[test]
    fn query_battery_retries_once_after_silence() {
        let reply = encode_packet(cmd::BATTERY, 1, 0, 0, &[0x61, 0x01]).unwrap();
        // First read times out (empty), retry gets 97% on battery.
        let mut t = RecordingTransport::with_reads([Vec::new(), reply.to_vec()]);
        let reading = query_battery(&mut t, Duration::ZERO)
            .expect("battery")
            .expect("reading");
        assert_eq!(
            reading,
            BatteryReading {
                level: Some(97),
                charging: false,
            }
        );
        let writes: Vec<&[u8]> = t
            .ops()
            .iter()
            .filter_map(|op| match op {
                TransportOp::Write(b) => Some(b.as_slice()),
                _ => None,
            })
            .collect();
        assert_eq!(writes.len(), 2);
    }
}
