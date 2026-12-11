// SPDX-License-Identifier: GPL-3.0-or-later
//! Byte-level driver transport abstraction and recording test double.

use std::collections::VecDeque;
use std::time::Duration;

use lightsmith_core::{Error, Result};

/// Low-level byte transport used by hardware drivers (e.g. HID reports).
pub trait Transport: Send {
    /// Write an output report/packet, returning the number of bytes written.
    fn write(&mut self, data: &[u8]) -> Result<usize>;

    /// Send a HID feature report.
    fn send_feature_report(&mut self, data: &[u8]) -> Result<()>;

    /// Fetch a HID feature report into `buf` (with `buf[0]` holding the report ID),
    /// returning the number of bytes read.
    fn get_feature_report(&mut self, buf: &mut [u8]) -> Result<usize>;

    /// Read an input report/packet into `buf` within `timeout`, returning the number of bytes read.
    fn read_timeout(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize>;
}

/// One operation recorded by [`RecordingTransport`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransportOp {
    Write(Vec<u8>),
    SendFeatureReport(Vec<u8>),
    GetFeatureReport {
        report_id: u8,
        response: Vec<u8>,
    },
    ReadTimeout {
        timeout: Duration,
        response: Vec<u8>,
    },
}

/// In-memory [`Transport`] that logs every byte operation and replays scripted read responses.
#[derive(Debug, Default)]
pub struct RecordingTransport {
    ops: Vec<TransportOp>,
    scripted_reads: VecDeque<Vec<u8>>,
}

impl RecordingTransport {
    /// Create an empty recording transport with no scripted responses.
    pub fn new() -> Self {
        Self::default()
    }

    /// Create a recording transport preloaded with scripted responses for reads and feature gets.
    pub fn with_reads(reads: impl IntoIterator<Item = Vec<u8>>) -> Self {
        Self {
            ops: Vec::new(),
            scripted_reads: reads.into_iter().collect(),
        }
    }

    /// Enqueue a scripted response for the next `get_feature_report` or `read_timeout` call.
    pub fn push_read(&mut self, response: impl Into<Vec<u8>>) {
        self.scripted_reads.push_back(response.into());
    }

    /// Recorded operations in call order.
    pub fn ops(&self) -> &[TransportOp] {
        &self.ops
    }

    /// Drain and return all recorded operations.
    pub fn take_ops(&mut self) -> Vec<TransportOp> {
        std::mem::take(&mut self.ops)
    }

    /// Clear the recorded operation log without modifying remaining scripted reads.
    pub fn clear(&mut self) {
        self.ops.clear();
    }

    /// Number of scripted responses still queued.
    pub fn remaining_reads(&self) -> usize {
        self.scripted_reads.len()
    }

    fn next_read(&mut self, op: &'static str) -> Result<Vec<u8>> {
        self.scripted_reads.pop_front().ok_or_else(|| {
            Error::device_io(format!(
                "recording transport exhausted scripted reads during {op}"
            ))
        })
    }
}

impl Transport for RecordingTransport {
    fn write(&mut self, data: &[u8]) -> Result<usize> {
        self.ops.push(TransportOp::Write(data.to_vec()));
        Ok(data.len())
    }

    fn send_feature_report(&mut self, data: &[u8]) -> Result<()> {
        self.ops.push(TransportOp::SendFeatureReport(data.to_vec()));
        Ok(())
    }

    fn get_feature_report(&mut self, buf: &mut [u8]) -> Result<usize> {
        let report_id = buf.first().copied().unwrap_or(0);
        let response = self.next_read("get_feature_report")?;
        let n = response.len().min(buf.len());
        buf[..n].copy_from_slice(&response[..n]);
        self.ops.push(TransportOp::GetFeatureReport {
            report_id,
            response: response[..n].to_vec(),
        });
        Ok(n)
    }

    fn read_timeout(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize> {
        let response = self.next_read("read_timeout")?;
        let n = response.len().min(buf.len());
        buf[..n].copy_from_slice(&response[..n]);
        self.ops.push(TransportOp::ReadTimeout {
            timeout,
            response: response[..n].to_vec(),
        });
        Ok(n)
    }
}
