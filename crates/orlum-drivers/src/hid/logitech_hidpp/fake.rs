// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! A made-up HID++ 2.0 device for the tests: it has the features it is given and answers each
//! function with fixed bytes, so tests do not depend on the order of the requests.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use orlum_core::{Error, Result};

use super::session::{INDEX_DIRECT, encode};
use crate::transport::Transport;

/// First parameters of a request, and the parameters of its reply.
type Answer = (Vec<u8>, Vec<u8>);

#[derive(Default)]
struct State {
    /// Feature id and version; the index is the position + 1.
    features: Vec<(u16, u8)>,
    /// (feature index, function, first parameters) to reply parameters. The longest match of
    /// the parameters wins.
    answers: HashMap<(u8, u8), Vec<Answer>>,
    pending: VecDeque<Vec<u8>>,
    /// Requests other than feature lookups: (feature id, function, parameters).
    log: Vec<(u16, u8, Vec<u8>)>,
    asleep: bool,
}

/// Clones share one device, so a test keeps a handle after the driver took one.
#[derive(Clone, Default)]
pub(crate) struct FakeHidpp(Arc<Mutex<State>>);

impl FakeHidpp {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Add a feature with answers `(function, first parameters, reply)`.
    pub(crate) fn with(self, id: u16, version: u8, answers: &[(u8, &[u8], &[u8])]) -> Self {
        self.0.lock().expect("lock").features.push((id, version));
        for (function, params, reply) in answers {
            self.answer(id, *function, params, reply);
        }
        self
    }

    /// Add or replace one answer.
    pub(crate) fn answer(&self, id: u16, function: u8, params: &[u8], reply: &[u8]) {
        let mut s = self.0.lock().expect("lock");
        let at = s.features.iter().position(|f| f.0 == id).expect("feature");
        let index = u8::try_from(at + 1).expect("index");
        let list = s.answers.entry((index, function)).or_default();
        list.retain(|(p, _)| p != params);
        list.push((params.to_vec(), reply.to_vec()));
    }

    pub(crate) fn sleep(&self, asleep: bool) {
        self.0.lock().expect("lock").asleep = asleep;
    }

    /// The requests since the last call, without feature lookups and trailing zeros.
    pub(crate) fn take_log(&self) -> Vec<(u16, u8, Vec<u8>)> {
        std::mem::take(&mut self.0.lock().expect("lock").log)
    }
}

impl Transport for FakeHidpp {
    fn write(&mut self, data: &[u8]) -> Result<usize> {
        let mut s = self.0.lock().expect("lock");
        let (index, function, params) = (data[2], data[3] >> 4, &data[4..]);
        if s.asleep || data[1] != INDEX_DIRECT {
            return Ok(data.len());
        }
        let reply = if index == 0 {
            match function {
                0 => {
                    let id = u16::from_be_bytes([params[0], params[1]]);
                    let found = s.features.iter().position(|f| f.0 == id);
                    found.map_or_else(
                        || vec![0],
                        |at| vec![u8::try_from(at + 1).expect("index"), 0, s.features[at].1],
                    )
                }
                _ => vec![4, 2, 0x5A],
            }
        } else {
            let id = s.features[usize::from(index) - 1].0;
            let used = params.iter().rposition(|b| *b != 0).map_or(0, |n| n + 1);
            s.log.push((id, function, params[..used].to_vec()));
            let answer = s
                .answers
                .get(&(index, function))
                .and_then(|list| {
                    list.iter()
                        .filter(|(p, _)| params.starts_with(p))
                        .max_by_key(|(p, _)| p.len())
                })
                .map(|(_, r)| r.clone());
            let Some(answer) = answer else {
                // Invalid function.
                s.pending
                    .push_back(vec![0x11, INDEX_DIRECT, 0xFF, index, data[3], 0x07, 0]);
                return Ok(data.len());
            };
            answer
        };
        s.pending
            .push_back(encode(INDEX_DIRECT, index, function, &reply).to_vec());
        Ok(data.len())
    }

    fn read_timeout(&mut self, buf: &mut [u8], _timeout: Duration) -> Result<usize> {
        let Some(r) = self.0.lock().expect("lock").pending.pop_front() else {
            return Ok(0);
        };
        buf[..r.len()].copy_from_slice(&r);
        Ok(r.len())
    }

    fn send_feature_report(&mut self, _data: &[u8]) -> Result<()> {
        Err(Error::unsupported("no feature reports"))
    }

    fn get_feature_report(&mut self, _buf: &mut [u8]) -> Result<usize> {
        Err(Error::unsupported("no feature reports"))
    }
}
