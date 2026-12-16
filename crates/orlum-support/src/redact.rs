// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Privacy redaction engine and fail-closed leftover scanner (design D7).
//!
//! Serial numbers, container IDs, USB port chains, and device instance paths are mapped to
//! deterministic per-session `redacted:<8hex>` tokens using HMAC-SHA256 with a random
//! per-session salt (stable within a bundle, unlinkable across sessions).
//! Usernames, machine names, profile paths, SIDs, MACs, IPs, and e-mail addresses are
//! replaced with neutral placeholders.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::path::Path;

use orlum_core::hex;
use orlum_core::{Error, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Raw device secrets kept locally in `session.json` (never written into a bundle) so that
/// redaction, capture scrubbing, and the fail-closed leftover scan can find every occurrence.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalSecrets {
    #[serde(default)]
    pub serials: Vec<String>,
    #[serde(default)]
    pub container_ids: Vec<String>,
    #[serde(default)]
    pub port_chains: Vec<String>,
    #[serde(default)]
    pub instance_ids: Vec<String>,
}

impl LocalSecrets {
    pub fn add_serial(&mut self, value: String) {
        push_unique(&mut self.serials, value);
    }

    pub fn add_container_id(&mut self, value: String) {
        push_unique(&mut self.container_ids, value);
    }

    pub fn add_port_chain(&mut self, value: String) {
        push_unique(&mut self.port_chains, value);
    }

    pub fn add_instance_id(&mut self, value: String) {
        push_unique(&mut self.instance_ids, value);
    }
}

fn push_unique(vec: &mut Vec<String>, value: String) {
    let trimmed = value.trim().to_owned();
    if trimmed.is_empty() {
        return;
    }
    if !vec.iter().any(|v| v.eq_ignore_ascii_case(&trimmed)) {
        vec.push(trimmed);
    }
}

/// Host identity values captured from the current environment for redaction and leftover scan.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HostIdentity {
    pub username: Option<String>,
    pub machine_name: Option<String>,
    pub domain: Option<String>,
    pub user_profile: Option<String>,
    pub local_app_data: Option<String>,
    pub program_data: Option<String>,
}

impl HostIdentity {
    /// Collect host identity from standard environment variables (Windows and Unix).
    pub fn from_env() -> Self {
        let env_non_empty = |key: &str| {
            std::env::var(key)
                .ok()
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
        };
        let username = env_non_empty("USERNAME").or_else(|| env_non_empty("USER"));
        let machine_name = env_non_empty("COMPUTERNAME").or_else(|| env_non_empty("HOSTNAME"));
        let domain = env_non_empty("USERDOMAIN").filter(|d| {
            machine_name
                .as_deref()
                .is_none_or(|m| !d.eq_ignore_ascii_case(m))
        });
        let user_profile = env_non_empty("USERPROFILE").or_else(|| env_non_empty("HOME"));
        let local_app_data = env_non_empty("LOCALAPPDATA");
        let program_data = env_non_empty("ProgramData");
        Self {
            username,
            machine_name,
            domain,
            user_profile,
            local_app_data,
            program_data,
        }
    }
}

/// Generate a fresh 32-byte random salt encoded as 64 lowercase hex characters.
pub fn generate_salt_hex() -> String {
    let mut bytes = [0u8; 32];
    fastrand::fill(&mut bytes);
    hex::encode(&bytes)
}

/// Decode a hex-encoded salt into raw bytes.
pub fn decode_salt_hex(hex: &str) -> Result<Vec<u8>> {
    crate::model::parse_hex_bytes(hex)
}

/// Compute SHA-256 of `data` and return 64 lowercase hex characters.
pub fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    hex::encode(&digest)
}

/// Pure-Rust HMAC-SHA256 (RFC 2104) built on `sha2::Sha256`.
pub fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    const BLOCK_LEN: usize = 64;
    let mut key_block = [0u8; BLOCK_LEN];
    if key.len() > BLOCK_LEN {
        let hashed = Sha256::digest(key);
        key_block[..32].copy_from_slice(&hashed);
    } else {
        key_block[..key.len()].copy_from_slice(key);
    }

    let mut ipad = [0x36u8; BLOCK_LEN];
    let mut opad = [0x5cu8; BLOCK_LEN];
    for i in 0..BLOCK_LEN {
        ipad[i] ^= key_block[i];
        opad[i] ^= key_block[i];
    }

    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(message);
    let inner_hash = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_hash);
    let out = outer.finalize();
    let mut result = [0u8; 32];
    result.copy_from_slice(&out);
    result
}

/// Stateful per-session redactor tracking hit counts per rule for `REVIEW.md` and `manifest.json`.
#[derive(Debug, Clone)]
pub struct Redactor {
    salt: Vec<u8>,
    secrets: LocalSecrets,
    host: HostIdentity,
    counts: BTreeMap<String, usize>,
}

impl Redactor {
    pub fn new(salt: Vec<u8>, secrets: LocalSecrets, host: HostIdentity) -> Self {
        Self {
            salt,
            secrets,
            host,
            counts: BTreeMap::new(),
        }
    }

    /// Construct a fresh ephemeral redactor (for one-off `support enumerate` runs).
    pub fn ephemeral() -> Self {
        let mut salt = vec![0u8; 32];
        fastrand::fill(&mut salt);
        Self::new(salt, LocalSecrets::default(), HostIdentity::from_env())
    }

    /// Compute a stable per-session `redacted:<8hex>` token for `raw_value`.
    ///
    /// Normalized case-insensitively on ASCII so the same serial appearing in uppercase inside a
    /// Windows device path and in mixed case in a string descriptor produces the identical token.
    pub fn token_for(&self, namespace: &str, raw_value: &str) -> String {
        let normalized = raw_value.trim().to_ascii_lowercase();
        let mut msg = Vec::with_capacity(namespace.len() + 1 + normalized.len());
        msg.extend_from_slice(namespace.as_bytes());
        msg.push(b':');
        msg.extend_from_slice(normalized.as_bytes());
        let mac = hmac_sha256(&self.salt, &msg);
        format!(
            "redacted:{:02x}{:02x}{:02x}{:02x}",
            mac[0], mac[1], mac[2], mac[3]
        )
    }

    /// Redact a single structured field value (e.g. `serial`, `port_chain`, `container_id`, `instance_id`).
    pub fn redact_identifier(&mut self, rule: &str, raw_value: &str) -> String {
        self.record(rule, 1);
        self.token_for(rule, raw_value)
    }

    fn record(&mut self, rule: &str, hits: usize) {
        if hits > 0 {
            *self.counts.entry(rule.to_owned()).or_insert(0) += hits;
        }
    }

    /// Cumulative redaction counts by rule name (sorted deterministically).
    pub fn counts(&self) -> &BTreeMap<String, usize> {
        &self.counts
    }

    /// Apply every redaction rule to an arbitrary text document (JSON, Markdown, notes, etc.).
    pub fn redact_text(&mut self, input: &str) -> String {
        let mut text = input.to_owned();

        // 1. Known device serials first (so a serial embedded inside a path maps to the exact
        // same `redacted:<8hex>` token everywhere it appeared).
        let serials = self.secrets.serials.clone();
        for s in &serials {
            if s.len() >= 3 {
                let tok = self.token_for("serial", s);
                let (next, n) = replace_ascii_case_insensitive(&text, s, &tok);
                self.record("serial", n);
                text = next;
            }
        }

        // 2. Known container IDs, port chains, and device instance paths (longest first).
        let container_ids = self.secrets.container_ids.clone();
        for c in &container_ids {
            if c.len() >= 4 {
                let tok = self.token_for("container_id", c);
                let (next, n) = replace_ascii_case_insensitive(&text, c, &tok);
                self.record("container_id", n);
                text = next;
            }
        }

        let port_chains = self.secrets.port_chains.clone();
        for p in &port_chains {
            if p.len() >= 4 {
                let tok = self.token_for("port_chain", p);
                let (next, n) = replace_ascii_case_insensitive(&text, p, &tok);
                self.record("port_chain", n);
                text = next;
            }
        }

        let instance_ids = self.secrets.instance_ids.clone();
        for inst in &instance_ids {
            if inst.len() >= 4 {
                let tok = self.token_for("instance_path", inst);
                let (next, n) = replace_ascii_case_insensitive(&text, inst, &tok);
                self.record("instance_path", n);
                text = next;
            }
        }

        // 3. Profile and data paths BEFORE username replacement so paths turn into clean
        // environment-variable form (`%LOCALAPPDATA%`, `%ProgramData%`, `%USERPROFILE%`).
        // Handle both raw (`C:\Users\foo`) and JSON-escaped (`C:\\Users\\foo`) backslashes.
        let path_rules: [(&Option<String>, &str, &str); 3] = [
            (&self.host.local_app_data, "%LOCALAPPDATA%", "profile_path"),
            (&self.host.program_data, "%ProgramData%", "profile_path"),
            (&self.host.user_profile, "%USERPROFILE%", "profile_path"),
        ];
        let mut owned_path_rules: Vec<(String, &'static str, &'static str)> = Vec::new();
        for (opt, repl, rule) in path_rules {
            if let Some(p) = opt {
                owned_path_rules.push((p.clone(), repl, rule));
                let json_escaped = p.replace('\\', "\\\\");
                if json_escaped != *p {
                    owned_path_rules.push((json_escaped, repl, rule));
                }
                let forward_slash = p.replace('\\', "/");
                if forward_slash != *p {
                    owned_path_rules.push((forward_slash, repl, rule));
                }
            }
        }
        // Longest path first so `%LOCALAPPDATA%` matches before `%USERPROFILE%`.
        owned_path_rules.sort_by_key(|a| std::cmp::Reverse(a.0.len()));
        for (needle, repl, rule) in &owned_path_rules {
            let (next, n) = replace_ascii_case_insensitive(&text, needle, repl);
            self.record(rule, n);
            text = next;
        }

        // 4. Generic `\Users\<name>` / `/Users/<name>` / `/home/<name>` path segments.
        let (next, n) = redact_user_path_segments(&text);
        self.record("profile_path", n);
        text = next;

        // 5. Machine name, domain, and username (word-bounded on ASCII alphanumerics so short
        // names like "mark" or "win" never corrupt JSON field keys such as `marks` or `windows`,
        // while matching paths, quotes, spaces, underscores, hyphens, `@`, etc.).
        if let Some(machine) = self.host.machine_name.clone()
            && machine.len() >= 3
        {
            let (next, n) = replace_ascii_word_ci(&text, &machine, "<machine>");
            self.record("machine_name", n);
            text = next;
        }
        if let Some(domain) = self.host.domain.clone()
            && domain.len() >= 3
        {
            let (next, n) = replace_ascii_word_ci(&text, &domain, "<machine>");
            self.record("domain", n);
            text = next;
        }
        if let Some(user) = self.host.username.clone()
            && user.len() >= 3
        {
            let (next, n) = replace_ascii_word_ci(&text, &user, "<user>");
            self.record("username", n);
            text = next;
        }

        // 6. Pattern-based redactions: SIDs, e-mail addresses, MAC addresses, IPv4, IPv6.
        let (next, n) = redact_sids(&text);
        self.record("sid", n);
        text = next;

        let (next, n) = redact_emails(&text);
        self.record("email", n);
        text = next;

        let (next, n) = redact_macs(&text);
        self.record("mac", n);
        text = next;

        let (next, n) = redact_ipv4(&text);
        self.record("ip", n);
        text = next;

        let (next, n) = redact_ipv6(&text);
        self.record("ip", n);
        text = next;

        text
    }
}

/// One finding reported by the fail-closed leftover scanner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftoverHit {
    pub file: String,
    pub label: String,
    pub encoding: &'static str,
    pub offset: usize,
}

/// Scan every `(relative_path, bytes)` entry in a bundle for the current username, machine name,
/// and original serial strings in both UTF-8 and UTF-16LE (ASCII case-insensitive).
///
/// Returns `Ok(())` only if zero hits are found; fails closed with `Error::internal` naming the
/// first hit's file, encoding, and byte offset otherwise.
pub fn leftover_scan(
    files: &[(&str, &[u8])],
    secrets: &LocalSecrets,
    host: &HostIdentity,
) -> Result<()> {
    let mut needles: Vec<(&'static str, String, bool)> = Vec::new();
    if let Some(ref u) = host.username
        && u.len() >= 3
    {
        needles.push(("username", u.clone(), true));
    }
    if let Some(ref m) = host.machine_name
        && m.len() >= 3
    {
        needles.push(("machine_name", m.clone(), true));
    }
    for s in &secrets.serials {
        if s.len() >= 4 {
            needles.push(("serial", s.clone(), false));
        }
    }

    for &(rel_path, content) in files {
        for (label, needle, word_bounded) in &needles {
            if let Some(offset) = find_utf8_ci(content, needle, *word_bounded) {
                return Err(Error::internal(format!(
                    "leftover privacy scan failed: found {label} (UTF-8) in '{rel_path}' at byte offset {offset}"
                ))
                .with_hint(
                    "No bundle archive was created. Inspect the session data or file a bug before sharing anything.",
                ));
            }
            if let Some(offset) = find_utf16le_ci(content, needle, *word_bounded) {
                return Err(Error::internal(format!(
                    "leftover privacy scan failed: found {label} (UTF-16LE) in '{rel_path}' at byte offset {offset}"
                ))
                .with_hint(
                    "No bundle archive was created. Inspect the session data or file a bug before sharing anything.",
                ));
            }
        }
    }
    Ok(())
}

/// Convenience wrapper scanning a directory of already-written files on disk.
pub fn leftover_scan_dir(
    dir: &Path,
    rel_paths: &[String],
    secrets: &LocalSecrets,
    host: &HostIdentity,
) -> Result<()> {
    let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(rel_paths.len());
    for rel in rel_paths {
        let full = dir.join(rel);
        let bytes = std::fs::read(&full).map_err(|e| {
            Error::internal(format!(
                "cannot read staged file '{}' for leftover scan",
                full.display()
            ))
            .with_source(e)
        })?;
        loaded.push((rel.clone(), bytes));
    }
    let refs: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(p, b)| (p.as_str(), b.as_slice()))
        .collect();
    leftover_scan(&refs, secrets, host)
}

/// Overwrite every UTF-16LE and UTF-8 occurrence of `serials` in `packet` with same-length `'X'`
/// filler, returning the number of overwrites performed.
pub fn scrub_serials_in_bytes(packet: &mut [u8], serials: &[String]) -> usize {
    let mut total = 0usize;
    for serial in serials {
        if serial.len() < 4 {
            continue;
        }
        // UTF-16LE overwrite (USB string descriptors use UTF-16LE).
        let u16_units: Vec<u16> = serial.encode_utf16().collect();
        let needle_len = u16_units.len() * 2;
        if needle_len > 0 && packet.len() >= needle_len {
            let mut pos = 0;
            while pos + needle_len <= packet.len() {
                if matches_utf16le_ci(&packet[pos..pos + needle_len], &u16_units) {
                    for chunk in packet[pos..pos + needle_len].as_chunks_mut::<2>().0 {
                        chunk[0] = b'X';
                        chunk[1] = 0;
                    }
                    total += 1;
                    pos += needle_len;
                } else {
                    pos += 1;
                }
            }
        }
        // ASCII / UTF-8 overwrite.
        let needle = serial.as_bytes();
        if packet.len() >= needle.len() {
            let mut pos = 0;
            while pos + needle.len() <= packet.len() {
                if packet[pos..pos + needle.len()].eq_ignore_ascii_case(needle) {
                    for b in &mut packet[pos..pos + needle.len()] {
                        *b = b'X';
                    }
                    total += 1;
                    pos += needle.len();
                } else {
                    pos += 1;
                }
            }
        }
    }
    total
}

fn find_utf8_ci(haystack: &[u8], needle: &str, word_bounded: bool) -> Option<usize> {
    let nb = needle.as_bytes();
    if nb.is_empty() || haystack.len() < nb.len() {
        return None;
    }
    let first_lo = nb[0].to_ascii_lowercase();
    let first_hi = nb[0].to_ascii_uppercase();
    for i in 0..=haystack.len() - nb.len() {
        let b = haystack[i];
        if (b == first_lo || b == first_hi) && haystack[i..i + nb.len()].eq_ignore_ascii_case(nb) {
            if word_bounded {
                let left_ok = i == 0 || !haystack[i - 1].is_ascii_alphanumeric();
                let right_ok = i + nb.len() == haystack.len()
                    || !haystack[i + nb.len()].is_ascii_alphanumeric();
                if !(left_ok && right_ok) {
                    continue;
                }
            }
            return Some(i);
        }
    }
    None
}

fn find_utf16le_ci(haystack: &[u8], needle: &str, word_bounded: bool) -> Option<usize> {
    let units: Vec<u16> = needle.encode_utf16().collect();
    let byte_len = units.len() * 2;
    if byte_len == 0 || haystack.len() < byte_len {
        return None;
    }
    for i in 0..=haystack.len() - byte_len {
        if matches_utf16le_ci(&haystack[i..i + byte_len], &units) {
            if word_bounded {
                let left_ok = i < 2
                    || !is_u16_ascii_alnum(u16::from_le_bytes([haystack[i - 2], haystack[i - 1]]));
                let right_ok = i + byte_len + 2 > haystack.len()
                    || !is_u16_ascii_alnum(u16::from_le_bytes([
                        haystack[i + byte_len],
                        haystack[i + byte_len + 1],
                    ]));
                if !(left_ok && right_ok) {
                    continue;
                }
            }
            return Some(i);
        }
    }
    None
}

fn is_u16_ascii_alnum(u: u16) -> bool {
    u < 128 && (u as u8).is_ascii_alphanumeric()
}

fn matches_utf16le_ci(slice: &[u8], units: &[u16]) -> bool {
    for (idx, &u) in units.iter().enumerate() {
        let cu = u16::from_le_bytes([slice[idx * 2], slice[idx * 2 + 1]]);
        if cu == u {
            continue;
        }
        if cu < 128 && u < 128 && (cu as u8).eq_ignore_ascii_case(&(u as u8)) {
            continue;
        }
        return false;
    }
    true
}

fn replace_ascii_case_insensitive(text: &str, needle: &str, replacement: &str) -> (String, usize) {
    replace_ascii_ci_inner(text, needle, replacement, false)
}

fn replace_ascii_word_ci(text: &str, needle: &str, replacement: &str) -> (String, usize) {
    replace_ascii_ci_inner(text, needle, replacement, true)
}

fn replace_ascii_ci_inner(
    text: &str,
    needle: &str,
    replacement: &str,
    word_bounded: bool,
) -> (String, usize) {
    if needle.is_empty() || text.len() < needle.len() {
        return (text.to_owned(), 0);
    }
    let bytes = text.as_bytes();
    let nb = needle.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut count = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        if i + nb.len() <= bytes.len()
            && text.is_char_boundary(i)
            && text.is_char_boundary(i + nb.len())
            && bytes[i..i + nb.len()].eq_ignore_ascii_case(nb)
        {
            let bounded_ok = !word_bounded
                || ((i == 0 || !bytes[i - 1].is_ascii_alphanumeric())
                    && (i + nb.len() == bytes.len()
                        || !bytes[i + nb.len()].is_ascii_alphanumeric()));
            if bounded_ok {
                out.push_str(replacement);
                count += 1;
                i += nb.len();
                continue;
            }
        }
        let Some(ch) = text[i..].chars().next() else {
            break;
        };
        out.push(ch);
        i += ch.len_utf8();
    }
    (out, count)
}

fn redact_user_path_segments(text: &str) -> (String, usize) {
    let mut out = text.to_owned();
    let mut total = 0usize;
    for prefix in [":\\Users\\", ":\\\\Users\\\\", "/Users/", "/home/"] {
        let mut next = String::with_capacity(out.len());
        let mut rest = out.as_str();
        while let Some(pos) = find_ascii_ci_str(rest, prefix) {
            next.push_str(&rest[..pos + prefix.len()]);
            let after = &rest[pos + prefix.len()..];
            let seg_len = after
                .bytes()
                .take_while(|&b| {
                    !matches!(
                        b,
                        b'\\' | b'/' | b'"' | b'\'' | b' ' | b'\t' | b'\r' | b'\n' | b',' | b')'
                    )
                })
                .count();
            let seg = &after[..seg_len];
            if !seg.is_empty()
                && seg != "<user>"
                && !seg.eq_ignore_ascii_case("Public")
                && !seg.eq_ignore_ascii_case("Default")
            {
                next.push_str("<user>");
                total += 1;
                rest = &after[seg_len..];
            } else {
                next.push_str(seg);
                rest = &after[seg_len..];
            }
        }
        next.push_str(rest);
        out = next;
    }
    (out, total)
}

fn find_ascii_ci_str(haystack: &str, needle: &str) -> Option<usize> {
    let hb = haystack.as_bytes();
    let nb = needle.as_bytes();
    if nb.is_empty() || hb.len() < nb.len() {
        return None;
    }
    for i in 0..=hb.len() - nb.len() {
        if haystack.is_char_boundary(i)
            && haystack.is_char_boundary(i + nb.len())
            && hb[i..i + nb.len()].eq_ignore_ascii_case(nb)
        {
            return Some(i);
        }
    }
    None
}

/// Replace Windows SIDs (`S-1-<authority>-<subauthority>...`) with `<sid>`.
fn redact_sids(text: &str) -> (String, usize) {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut count = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i..].starts_with(b"S-1-")
            && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric())
            && let Some(end) = match_sid(bytes, i)
        {
            out.push_str("<sid>");
            count += 1;
            i = end;
            continue;
        }
        let Some(ch) = text[i..].chars().next() else {
            break;
        };
        out.push(ch);
        i += ch.len_utf8();
    }
    (out, count)
}

fn match_sid(bytes: &[u8], start: usize) -> Option<usize> {
    let mut i = start + 4; // after "S-1-"
    let mut groups = 0usize;
    loop {
        let d_start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i == d_start {
            break;
        }
        groups += 1;
        if i < bytes.len() && bytes[i] == b'-' {
            i += 1;
        } else {
            break;
        }
    }
    // Trim trailing '-' if it wasn't followed by digits.
    if i > start && bytes[i - 1] == b'-' {
        i -= 1;
    }
    (groups >= 2).then_some(i)
}

/// Replace e-mail addresses (`local@domain.tld`) with `<email>`.
fn redact_emails(text: &str) -> (String, usize) {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut count = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        if let Some(end) = match_email_at(bytes, i) {
            out.push_str("<email>");
            count += 1;
            i = end;
            continue;
        }
        let Some(ch) = text[i..].chars().next() else {
            break;
        };
        out.push(ch);
        i += ch.len_utf8();
    }
    (out, count)
}

fn is_email_local(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'%' | b'+' | b'-')
}

fn is_email_domain(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-')
}

fn match_email_at(bytes: &[u8], start: usize) -> Option<usize> {
    if start > 0 && is_email_local(bytes[start - 1]) {
        return None;
    }
    if !bytes[start].is_ascii_alphanumeric() {
        return None;
    }
    let mut i = start;
    while i < bytes.len() && is_email_local(bytes[i]) {
        i += 1;
    }
    if i == start || i >= bytes.len() || bytes[i] != b'@' {
        return None;
    }
    let dom_start = i + 1;
    i = dom_start;
    while i < bytes.len() && is_email_domain(bytes[i]) {
        i += 1;
    }
    // Strip trailing dots/hyphens.
    while i > dom_start && matches!(bytes[i - 1], b'.' | b'-') {
        i -= 1;
    }
    let domain = &bytes[dom_start..i];
    let dot = domain.iter().rposition(|&b| b == b'.')?;
    let tld = &domain[dot + 1..];
    if dot == 0 || tld.len() < 2 || !tld.iter().all(u8::is_ascii_alphabetic) {
        return None;
    }
    Some(i)
}

/// Replace 6-octet colon- or hyphen-separated MAC addresses (`aa:bb:cc:dd:ee:ff`) with `<mac>`.
fn redact_macs(text: &str) -> (String, usize) {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut count = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        if i + 17 <= bytes.len()
            && (i == 0 || !bytes[i - 1].is_ascii_hexdigit())
            && (i + 17 == bytes.len() || !bytes[i + 17].is_ascii_hexdigit())
            && is_mac(&bytes[i..i + 17])
        {
            out.push_str("<mac>");
            count += 1;
            i += 17;
            continue;
        }
        let Some(ch) = text[i..].chars().next() else {
            break;
        };
        out.push(ch);
        i += ch.len_utf8();
    }
    (out, count)
}

fn is_mac(slice: &[u8]) -> bool {
    let sep = slice[2];
    if sep != b':' && sep != b'-' {
        return false;
    }
    for octet in 0..6 {
        let base = octet * 3;
        if !slice[base].is_ascii_hexdigit() || !slice[base + 1].is_ascii_hexdigit() {
            return false;
        }
        if octet < 5 && slice[base + 2] != sep {
            return false;
        }
    }
    true
}

/// Replace IPv4 addresses (`a.b.c.d`, each 0..=255) with `<ip>`.
fn redact_ipv4(text: &str) -> (String, usize) {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut count = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit()
            && (i == 0 || (!bytes[i - 1].is_ascii_alphanumeric() && bytes[i - 1] != b'.'))
            && let Some(end) = match_ipv4(bytes, i)
        {
            out.push_str("<ip>");
            count += 1;
            i = end;
            continue;
        }
        let Some(ch) = text[i..].chars().next() else {
            break;
        };
        out.push(ch);
        i += ch.len_utf8();
    }
    (out, count)
}

fn match_ipv4(bytes: &[u8], start: usize) -> Option<usize> {
    let mut i = start;
    for part in 0..4 {
        let d_start = i;
        let mut val: u16 = 0;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            val = val
                .saturating_mul(10)
                .saturating_add(u16::from(bytes[i] - b'0'));
            i += 1;
            if i - d_start > 3 {
                return None;
            }
        }
        if i == d_start || val > 255 {
            return None;
        }
        if part < 3 {
            if i >= bytes.len() || bytes[i] != b'.' {
                return None;
            }
            i += 1;
        }
    }
    if i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'.') {
        return None;
    }
    Some(i)
}

/// Replace IPv6 addresses (validated via `std::net::Ipv6Addr`) with `<ip>`.
fn redact_ipv6(text: &str) -> (String, usize) {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut count = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        if (bytes[i].is_ascii_hexdigit() || bytes[i] == b':')
            && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric())
            && let Some(end) = match_ipv6(text, i)
        {
            out.push_str("<ip>");
            count += 1;
            i = end;
            continue;
        }
        let Some(ch) = text[i..].chars().next() else {
            break;
        };
        out.push(ch);
        i += ch.len_utf8();
    }
    (out, count)
}

fn match_ipv6(text: &str, start: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut i = start;
    let mut colons = 0usize;
    while i < bytes.len() && (bytes[i].is_ascii_hexdigit() || bytes[i] == b':') {
        if bytes[i] == b':' {
            colons += 1;
        }
        i += 1;
    }
    if colons < 2 || i - start < 3 {
        return None;
    }
    // Avoid matching time literals like 12:34:56 or hex:hex:hex tokens with < 3 colons unless `::`
    let candidate = &text[start..i];
    if colons == 2 && !candidate.contains("::") {
        return None;
    }
    if candidate.parse::<std::net::Ipv6Addr>().is_ok() {
        Some(i)
    } else {
        None
    }
}
