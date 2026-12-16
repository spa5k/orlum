// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Data tokens, expressions and checksums of protocol pack templates (design D3).
//!
//! An expression is a chain of terms joined left to right by `+ - * | & ^ << >>`, without
//! precedence or parentheses. A term is a decimal or `0x` literal or a variable (an optional
//! `$` prefix, then letters, digits, `_` and `.`). Arithmetic is 64-bit and wrapping.

use orlum_core::{Error, Result};

use super::schema::{ChecksumAlgo, TokenDef};

/// Binary operator of an expression.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Op {
    Add,
    Sub,
    Mul,
    Or,
    And,
    Xor,
    Shl,
    Shr,
}

/// One term of an expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Term {
    Lit(i64),
    Var(String),
}

/// A parsed expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expr {
    first: Term,
    rest: Vec<(Op, Term)>,
}

fn is_name_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || c == '$'
}

fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '.'
}

impl Expr {
    /// Parse `text`. The error is a plain description for the caller to place.
    pub fn parse(text: &str) -> Result<Self> {
        let chars: Vec<char> = text.chars().collect();
        let mut i = 0;
        let skip_ws = |i: &mut usize| {
            while *i < chars.len() && chars[*i].is_whitespace() {
                *i += 1;
            }
        };
        let term = |i: &mut usize| -> Result<Term> {
            skip_ws(i);
            let start = *i;
            let Some(&c) = chars.get(*i) else {
                return Err(Error::invalid_params(format!(
                    "expression '{text}' ends where a value is expected"
                )));
            };
            if c.is_ascii_digit() {
                while *i < chars.len() && chars[*i].is_ascii_alphanumeric() {
                    *i += 1;
                }
                let lit: String = chars[start..*i].iter().collect();
                let value =
                    if let Some(hex) = lit.strip_prefix("0x").or_else(|| lit.strip_prefix("0X")) {
                        i64::from_str_radix(hex, 16)
                    } else {
                        lit.parse::<i64>()
                    };
                value.map(Term::Lit).map_err(|_| {
                    Error::invalid_params(format!("'{lit}' is not a number in expression '{text}'"))
                })
            } else if is_name_start(c) {
                if c == '$' {
                    *i += 1;
                }
                let name_start = *i;
                while *i < chars.len() && is_name_char(chars[*i]) {
                    *i += 1;
                }
                let name: String = chars[name_start..*i].iter().collect();
                if name.is_empty() || !name.starts_with(|c: char| c.is_ascii_alphabetic()) {
                    return Err(Error::invalid_params(format!(
                        "bad variable name in expression '{text}'"
                    )));
                }
                Ok(Term::Var(name))
            } else {
                Err(Error::invalid_params(format!(
                    "unexpected '{c}' in expression '{text}' (a number or variable is expected)"
                )))
            }
        };
        let first = term(&mut i)?;
        let mut rest = Vec::new();
        loop {
            skip_ws(&mut i);
            if i >= chars.len() {
                break;
            }
            let two: String = chars[i..chars.len().min(i + 2)].iter().collect();
            let (op, width) = match (chars[i], two.as_str()) {
                (_, "<<") => (Op::Shl, 2),
                (_, ">>") => (Op::Shr, 2),
                ('+', _) => (Op::Add, 1),
                ('-', _) => (Op::Sub, 1),
                ('*', _) => (Op::Mul, 1),
                ('|', _) => (Op::Or, 1),
                ('&', _) => (Op::And, 1),
                ('^', _) => (Op::Xor, 1),
                (c, _) => {
                    return Err(Error::invalid_params(format!(
                        "unexpected '{c}' in expression '{text}' (an operator + - * | & ^ << >> is expected)"
                    )));
                }
            };
            i += width;
            rest.push((op, term(&mut i)?));
        }
        Ok(Self { first, rest })
    }

    /// Variables the expression reads, in order.
    pub fn vars(&self) -> impl Iterator<Item = &str> {
        std::iter::once(&self.first)
            .chain(self.rest.iter().map(|(_, t)| t))
            .filter_map(|t| match t {
                Term::Var(name) => Some(name.as_str()),
                Term::Lit(_) => None,
            })
    }

    /// Evaluate with `lookup` for variables. An unknown variable is an error (validation
    /// prevents it for loaded packs).
    pub fn eval(&self, lookup: &dyn Fn(&str) -> Option<i64>) -> Result<i64> {
        let value = |t: &Term| match t {
            Term::Lit(v) => Ok(*v),
            Term::Var(name) => lookup(name)
                .ok_or_else(|| Error::invalid_params(format!("unknown variable '{name}'"))),
        };
        let mut acc = value(&self.first)?;
        for (op, t) in &self.rest {
            let v = value(t)?;
            acc = match op {
                Op::Add => acc.wrapping_add(v),
                Op::Sub => acc.wrapping_sub(v),
                Op::Mul => acc.wrapping_mul(v),
                Op::Or => acc | v,
                Op::And => acc & v,
                Op::Xor => acc ^ v,
                Op::Shl => u32::try_from(v)
                    .ok()
                    .and_then(|s| acc.checked_shl(s))
                    .unwrap_or(0),
                Op::Shr => u32::try_from(v)
                    .ok()
                    .and_then(|s| acc.checked_shr(s))
                    .unwrap_or(0),
            };
        }
        Ok(acc)
    }
}

/// Colour channel of a `reds:N` / `greens:N` / `blues:N` token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Red,
    Green,
    Blue,
}

/// A compiled `data` token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Token {
    /// A literal byte.
    Byte(u8),
    /// One byte: the low 8 bits of the expression.
    Expr(Expr),
    /// Two bytes of the expression, little or big endian.
    U16 { expr: Expr, big_endian: bool },
    /// The chunk's colours, 3 bytes per LED in `direct.order`; padded to `N` LEDs if given.
    Colors(Option<usize>),
    /// One channel of the chunk's colours, padded to `N` bytes.
    Channel(Channel, usize),
    /// The chunk's colours as RGB565, 2 bytes per LED; padded to `N` LEDs if given.
    Rgb565 { n: Option<usize>, big_endian: bool },
    /// One `direct.entry` per LED of the chunk; `N` slots if given, unused ones filled with
    /// `direct.entry_pad`.
    Entries(Option<usize>),
    /// `len` bytes of the chunk's colour bytes (3 per LED in `direct.order`) from byte
    /// `offset`; bytes past the chunk's colours are zero.
    ColorBytes { offset: usize, len: usize },
}

/// Largest `color_bytes` offset.
pub(crate) const MAX_COLOR_BYTES_OFFSET: usize = 65535;

fn count_suffix(text: &str, prefix: &str, max: usize) -> Option<Result<usize>> {
    let rest = text.strip_prefix(prefix)?;
    Some(
        rest.trim()
            .parse::<usize>()
            .ok()
            .filter(|n| (1..=max).contains(n))
            .ok_or_else(|| {
                Error::invalid_params(format!("'{text}': the count after ':' must be 1 to {max}"))
            }),
    )
}

fn color_bytes(text: &str) -> Option<Result<Token>> {
    let rest = text.strip_prefix("color_bytes:")?;
    let parsed = rest.split_once(':').and_then(|(o, l)| {
        let offset = o.trim().parse::<usize>().ok()?;
        let len = l.trim().parse::<usize>().ok()?;
        (offset <= MAX_COLOR_BYTES_OFFSET && (1..=4096).contains(&len))
            .then_some(Token::ColorBytes { offset, len })
    });
    Some(parsed.ok_or_else(|| {
        Error::invalid_params(format!(
            "'{text}': expected color_bytes:OFFSET:LEN with OFFSET 0 to {MAX_COLOR_BYTES_OFFSET} and LEN 1 to 4096"
        ))
    }))
}

impl Token {
    /// Compile one token of a `data` array.
    pub fn parse(def: &TokenDef) -> Result<Self> {
        let text = match def {
            TokenDef::Int(v) => {
                return u8::try_from(*v)
                    .map(Token::Byte)
                    .map_err(|_| Error::invalid_params(format!("byte {v} is outside 0..=255")));
            }
            TokenDef::Text(s) => s.trim(),
        };
        if text == "colors" {
            return Ok(Self::Colors(None));
        }
        if let Some(n) = count_suffix(text, "colors:", 1365) {
            return n.map(|n| Self::Colors(Some(n)));
        }
        for (prefix, ch) in [
            ("reds:", Channel::Red),
            ("greens:", Channel::Green),
            ("blues:", Channel::Blue),
        ] {
            if let Some(n) = count_suffix(text, prefix, 1365) {
                return n.map(|n| Self::Channel(ch, n));
            }
        }
        for (name, big_endian) in [("rgb565le", false), ("rgb565be", true)] {
            if text == name {
                return Ok(Self::Rgb565 {
                    n: None,
                    big_endian,
                });
            }
            if let Some(n) = count_suffix(text, &format!("{name}:"), 2048) {
                return n.map(|n| Self::Rgb565 {
                    n: Some(n),
                    big_endian,
                });
            }
        }
        if text == "entries" {
            return Ok(Self::Entries(None));
        }
        if let Some(n) = count_suffix(text, "entries:", 4096) {
            return n.map(|n| Self::Entries(Some(n)));
        }
        if let Some(t) = color_bytes(text) {
            return t;
        }
        for (prefix, big_endian) in [("u16le(", false), ("u16be(", true)] {
            if let Some(inner) = text.strip_prefix(prefix) {
                let inner = inner.strip_suffix(')').ok_or_else(|| {
                    Error::invalid_params(format!("'{text}' is missing its closing ')'"))
                })?;
                return Ok(Self::U16 {
                    expr: Expr::parse(inner)?,
                    big_endian,
                });
            }
        }
        Expr::parse(text).map(Token::Expr)
    }

    /// Bytes this token occupies when a chunk has at most `max_chunk` LEDs (entries of 0
    /// bytes; see [`Token::width_in`]).
    pub fn width(&self, max_chunk: usize) -> usize {
        self.width_in(max_chunk, 0)
    }

    /// Bytes this token occupies when a chunk has at most `max_chunk` LEDs and one
    /// `direct.entry` is `entry_width` bytes.
    pub fn width_in(&self, max_chunk: usize, entry_width: usize) -> usize {
        match self {
            Self::Byte(_) | Self::Expr(_) => 1,
            Self::U16 { .. } => 2,
            Self::Colors(Some(n)) => 3 * n,
            Self::Colors(None) => 3 * max_chunk,
            Self::Channel(_, n) => *n,
            Self::Rgb565 { n: Some(n), .. } => 2 * n,
            Self::Rgb565 { n: None, .. } => 2 * max_chunk,
            Self::Entries(Some(n)) => entry_width * n,
            Self::Entries(None) => entry_width * max_chunk,
            Self::ColorBytes { len, .. } => *len,
        }
    }

    /// LEDs the token holds at most (`None`: as many as the chunk has, or no limit).
    pub fn capacity(&self) -> Option<usize> {
        match self {
            Self::Colors(Some(n))
            | Self::Channel(_, n)
            | Self::Rgb565 { n: Some(n), .. }
            | Self::Entries(Some(n)) => Some(*n),
            _ => None,
        }
    }

    /// Whether the token uses the chunk's colours.
    pub fn is_color(&self) -> bool {
        matches!(
            self,
            Self::Colors(_)
                | Self::Channel(..)
                | Self::Rgb565 { .. }
                | Self::Entries(_)
                | Self::ColorBytes { .. }
        )
    }

    /// Whether the token may appear in `direct.entry` (one LED: bytes, expressions, and the
    /// LED's own colour as `colors`, `rgb565le` or `rgb565be`).
    pub fn fits_entry(&self) -> bool {
        matches!(
            self,
            Self::Byte(_)
                | Self::Expr(_)
                | Self::U16 { .. }
                | Self::Colors(None)
                | Self::Rgb565 { n: None, .. }
        )
    }

    /// Variables this token reads.
    pub fn vars(&self) -> Vec<&str> {
        match self {
            Self::Expr(e) | Self::U16 { expr: e, .. } => e.vars().collect(),
            _ => Vec::new(),
        }
    }
}

/// A compiled checksum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checksum {
    pub algo: ChecksumAlgo,
    pub from: usize,
    pub to: usize,
    pub at: usize,
    /// `const_minus_sum8` constant, `crc8` polynomial.
    pub value: u8,
    /// `crc8` initial value.
    pub init: u8,
}

impl Checksum {
    /// Compute the checksum of `bytes` (already the `from..=to` range). One-byte algorithms
    /// return the value in the low byte.
    pub fn compute(&self, bytes: &[u8]) -> u16 {
        let sum8 = bytes.iter().fold(0u8, |a, b| a.wrapping_add(*b));
        match self.algo {
            ChecksumAlgo::Xor => u16::from(bytes.iter().fold(0u8, |a, b| a ^ b)),
            ChecksumAlgo::Sum8 => u16::from(sum8),
            ChecksumAlgo::NegSum8 => u16::from(0u8.wrapping_sub(sum8)),
            ChecksumAlgo::ConstMinusSum8 => u16::from(self.value.wrapping_sub(sum8)),
            ChecksumAlgo::Crc8 => {
                let mut crc = self.init;
                for b in bytes {
                    crc ^= b;
                    for _ in 0..8 {
                        crc = if crc & 0x80 != 0 {
                            (crc << 1) ^ self.value
                        } else {
                            crc << 1
                        };
                    }
                }
                u16::from(crc)
            }
            ChecksumAlgo::Sum16Le | ChecksumAlgo::Sum16Be => bytes
                .iter()
                .fold(0u16, |a, b| a.wrapping_add(u16::from(*b))),
        }
    }

    /// Compute over `buf[from..=to]` and write the result at `at`.
    pub fn apply(&self, buf: &mut [u8]) {
        let value = self.compute(&buf[self.from..=self.to]);
        match self.algo {
            ChecksumAlgo::Sum16Le => {
                buf[self.at..self.at + 2].copy_from_slice(&value.to_le_bytes());
            }
            ChecksumAlgo::Sum16Be => {
                buf[self.at..self.at + 2].copy_from_slice(&value.to_be_bytes());
            }
            _ => buf[self.at] = value as u8,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eval(text: &str, vars: &[(&str, i64)]) -> i64 {
        let e = Expr::parse(text).expect("parses");
        e.eval(&|n| vars.iter().find(|(k, _)| *k == n).map(|(_, v)| *v))
            .expect("evaluates")
    }

    #[test]
    fn literals_and_left_to_right() {
        assert_eq!(eval("7", &[]), 7);
        assert_eq!(eval("0x1F", &[]), 31);
        assert_eq!(eval("1 + 2 * 3", &[]), 9, "no precedence: (1 + 2) * 3");
        assert_eq!(eval("0x10|1", &[]), 0x11);
        assert_eq!(eval("0xff & 0x0f ^ 0x01", &[]), 0x0e);
        assert_eq!(eval("1 << 4 >> 2", &[]), 4);
        assert_eq!(eval("2 - 5", &[]), -3);
        assert_eq!(eval("1 << 99", &[]), 0, "an oversized shift gives 0");
    }

    #[test]
    fn variables() {
        assert_eq!(eval("count - 1", &[("count", 22)]), 21);
        assert_eq!(eval("$tid", &[("tid", 0x3f)]), 0x3f);
        assert_eq!(eval("c0.r + 1", &[("c0.r", 9)]), 10);
        let e = Expr::parse("start + $len * zone").expect("parses");
        assert_eq!(e.vars().collect::<Vec<_>>(), ["start", "len", "zone"]);
        assert!(e.eval(&|_| None).is_err());
    }

    #[test]
    fn expression_errors() {
        for bad in ["", "1 +", "1 % 2", "(1)", "0xZZ", "1 2", "+1", "$", "$1"] {
            assert!(Expr::parse(bad).is_err(), "{bad:?} should not parse");
        }
    }

    #[test]
    fn tokens() {
        assert_eq!(
            Token::parse(&TokenDef::Int(0x22)).ok(),
            Some(Token::Byte(0x22))
        );
        assert!(Token::parse(&TokenDef::Int(256)).is_err());
        assert!(Token::parse(&TokenDef::Int(-1)).is_err());
        let t = |s: &str| Token::parse(&TokenDef::Text(s.to_owned()));
        assert_eq!(t("colors").ok(), Some(Token::Colors(None)));
        assert_eq!(t("colors:20").ok(), Some(Token::Colors(Some(20))));
        assert_eq!(t("greens:8").ok(), Some(Token::Channel(Channel::Green, 8)));
        assert!(t("colors:0").is_err());
        assert!(t("reds:x").is_err());
        assert!(matches!(
            t("u16be(start * 3)"),
            Ok(Token::U16 {
                big_endian: true,
                ..
            })
        ));
        assert!(t("u16le(start").is_err());
        assert!(matches!(t("row"), Ok(Token::Expr(_))));
        assert_eq!(t("colors:4").map(|t| t.width(9)).ok(), Some(12));
        assert_eq!(t("colors").map(|t| t.width(9)).ok(), Some(27));
        assert_eq!(t("blues:5").map(|t| t.width(9)).ok(), Some(5));
        assert_eq!(t("u16le(1)").map(|t| t.width(9)).ok(), Some(2));
    }

    fn sum(algo: ChecksumAlgo, value: u8, init: u8, bytes: &[u8]) -> u16 {
        Checksum {
            algo,
            from: 0,
            to: 0,
            at: 0,
            value,
            init,
        }
        .compute(bytes)
    }

    #[test]
    fn checksum_algorithms() {
        let data = [0x01, 0x02, 0x04, 0xf0];
        assert_eq!(sum(ChecksumAlgo::Xor, 0, 0, &data), 0xf7);
        assert_eq!(sum(ChecksumAlgo::Sum8, 0, 0, &data), 0xf7);
        assert_eq!(sum(ChecksumAlgo::Sum8, 0, 0, &[0xff, 0x02]), 0x01);
        assert_eq!(sum(ChecksumAlgo::NegSum8, 0, 0, &data), 0x09);
        assert_eq!(sum(ChecksumAlgo::ConstMinusSum8, 0xff, 0, &data), 0x08);
        // CRC-8/SMBUS (poly 0x07, init 0) of "123456789" is 0xF4.
        assert_eq!(sum(ChecksumAlgo::Crc8, 0x07, 0x00, b"123456789"), 0xf4);
        // CRC-8/MAXIM-style MSB-first with poly 0x31, init 0xFF (CRC-8/NRSC-5) is 0xF7.
        assert_eq!(sum(ChecksumAlgo::Crc8, 0x31, 0xff, b"123456789"), 0xf7);
        assert_eq!(
            sum(ChecksumAlgo::Sum16Le, 0, 0, &[0xff, 0xff, 0x03]),
            0x0201
        );
        let mut buf = [0xff, 0xff, 0x03, 0, 0];
        let c = Checksum {
            algo: ChecksumAlgo::Sum16Be,
            from: 0,
            to: 2,
            at: 3,
            value: 0,
            init: 0,
        };
        c.apply(&mut buf);
        assert_eq!(buf[3..], [0x02, 0x01]);
        let c = Checksum {
            algo: ChecksumAlgo::Sum16Le,
            ..c
        };
        c.apply(&mut buf);
        assert_eq!(buf[3..], [0x01, 0x02]);
        let c = Checksum {
            algo: ChecksumAlgo::Xor,
            from: 1,
            to: 2,
            at: 4,
            value: 0,
            init: 0,
        };
        c.apply(&mut buf);
        assert_eq!(buf[4], 0xff ^ 0x03);
    }
}
