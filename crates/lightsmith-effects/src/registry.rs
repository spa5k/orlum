// SPDX-License-Identifier: GPL-3.0-or-later
//! Registry mapping stable effect ids to metadata and constructors.

use std::fmt;

use lightsmith_core::{EffectInfo, Error, Result};

use crate::builtin::register_builtins;
use crate::{Effect, NormalizedParams};

struct Entry {
    info: EffectInfo,
    ctor: fn() -> Box<dyn Effect>,
}

/// Registry of available software effects, preserving registration order.
#[derive(Default)]
pub struct Registry {
    entries: Vec<Entry>,
}

impl Registry {
    /// Create an empty registry.
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Create a registry pre-populated with the five built-in effects in contract order:
    /// `static`, `breathing`, `spectrum-cycle`, `rainbow-wave`, `gradient`.
    pub fn builtin() -> Self {
        let mut reg = Self::new();
        register_builtins(&mut reg);
        reg
    }

    /// Register an effect by its [`EffectInfo`] and constructor.
    ///
    /// If an effect with the same `info.id` is already registered, it is replaced in place.
    pub fn register(&mut self, info: EffectInfo, ctor: fn() -> Box<dyn Effect>) {
        if let Some(existing) = self.entries.iter_mut().find(|e| e.info.id == info.id) {
            existing.info = info;
            existing.ctor = ctor;
        } else {
            self.entries.push(Entry { info, ctor });
        }
    }

    /// Return metadata for all registered effects in deterministic registration order.
    pub fn list(&self) -> Vec<EffectInfo> {
        self.entries.iter().map(|e| e.info.clone()).collect()
    }

    /// Look up metadata for an effect by id.
    pub fn info(&self, id: &str) -> Option<&EffectInfo> {
        self.entries
            .iter()
            .find(|e| e.info.id == id)
            .map(|e| &e.info)
    }

    /// Construct an effect with its default parameters, then apply `params`.
    ///
    /// Returns `not_found` for an unknown id, with a hint listing the available ids.
    pub fn create(&self, id: &str, params: &NormalizedParams) -> Result<Box<dyn Effect>> {
        let Some(entry) = self.entries.iter().find(|e| e.info.id == id) else {
            return Err(self.unknown_effect_error(id));
        };

        let mut effect = (entry.ctor)();
        for (key, value) in params {
            effect.set_param(key, value)?;
        }
        Ok(effect)
    }

    fn unknown_effect_error(&self, id: &str) -> Error {
        let err = Error::not_found(format!("unknown effect '{id}'"));
        if self.entries.is_empty() {
            err.with_hint("No effects are registered. Run 'lightsmith effect list' for details.")
        } else {
            let ids: Vec<&str> = self.entries.iter().map(|e| e.info.id.as_str()).collect();
            err.with_hint(format!(
                "Available effects: {}. Run 'lightsmith effect list' for details.",
                ids.join(", ")
            ))
        }
    }
}

impl fmt::Debug for Registry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ids: Vec<&str> = self.entries.iter().map(|e| e.info.id.as_str()).collect();
        f.debug_struct("Registry").field("effects", &ids).finish()
    }
}
