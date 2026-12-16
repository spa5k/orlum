// SPDX-License-Identifier: GPL-3.0-or-later
// Ported from OpenRGB: Controllers/MSIMotherboardController/MSIMotherboard761Controller/MSIMotherboard761Controller.cpp @ efb0857028a05ed28ad186a5c0ca322935bc89e9 (upstream GPL-2.0-or-later)
// Upstream author: rom4ster (11 Jun 2025). Part of the OpenRGB project.
//! Board configurations of the 761 variant (upstream `board_names` / `board_configs`).
//!
//! Upstream keys the table on `"MSI " + <DMI baseboard product>`; see [`config_key`].

/// Which zones a board exposes (upstream `zone_set1` / `zone_set2`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoneSet {
    /// JAF, JARGB 1-3.
    Set1,
    /// JAF, JARGB 1-3 plus a 10-LED JPIPE 1 ("IO Shield"). Not implemented: such boards
    /// are published as `unsupported`.
    Set2WithPipe1,
}

/// One board entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoardConfig {
    pub name: &'static str,
    pub zones: ZoneSet,
}

const fn set1(name: &'static str) -> BoardConfig {
    BoardConfig {
        name,
        zones: ZoneSet::Set1,
    }
}

const fn set2(name: &'static str) -> BoardConfig {
    BoardConfig {
        name,
        zones: ZoneSet::Set2WithPipe1,
    }
}

/// All 761-variant boards known upstream. Every entry uses zone-based direct mode
/// upstream, but the upstream controller always reports per-LED direct support.
pub(crate) static BOARDS: &[BoardConfig] = &[
    set1("MSI MAG X870 TOMAHAWK WIFI (MS-7E51)"),
    set1("MSI MAG B850M MORTAR WIFI (MS-7E61)"),
    set1("MSI MPG B850I EDGE TI WIFI (MS-7E79)"),
    set1("MSI X870 GAMING PLUS WIFI (MS-7E47)"),
    set1("MSI B850 GAMING PLUS WIFI6E (MS-7E80)"),
    set1("MSI B850M GAMING PLUS WIFI6E (MS-7E81)"),
    set1("MSI MPG X870E CARBON WIFI (MS-7E49)"),
    set1("MSI Z890 GAMING PLUS WIFI (MS-7E34)"),
    set1("MSI Z890 GAMING PLUS WIFI6E (MS-7E34)"),
    set1("MSI X870E GAMING PLUS WIFI (MS-7E70)"),
    set1("MSI MAG X870E TOMAHAWK WIFI (MS-7E59)"),
    set1("MSI PRO B850-P WIFI (MS-7E56)"),
    set1("MSI B850M GAMING PLUS WIFI (MS-7E66)"),
    set1("MSI PRO X870E-P WIFI (MS-7E70)"),
    set1("MSI MPG X870I EDGE TI EVO WIFI (MS-7E50)"),
    set1("MSI B850 GAMING PLUS WIFI (MS-7E56)"),
    set1("MSI PRO X870-P WIFI (MS-7E47)"),
    set2("MSI MPG X870E EDGE TI WIFI (MS-7E59)"),
    set1("MSI MAG B850 TOMAHAWK MAX WIFI (MS-7E62)"),
    set1("MSI PRO B850M-P WIFI (MS-7E71)"),
    set1("MSI MAG Z890 TOMAHAWK WIFI (MS-7E32)"),
    set2("MSI MPG B850 EDGE TI WIFI (MS-7E62)"),
    set1("MSI PRO B850M-VC WIFI6E (MS-7E71)"),
    set1("MSI MAG B850 TOMAHAWK WIFI (MS-7E53)"),
    set1("MSI MEG Z890 UNIFY-X (MS-7E20)"),
    set1("MSI PRO X870E-S EVO WIFI (MS-7E86)"),
    set1("MSI MAG X870E GAMING MAX WIFI (MS-7E86)"),
    set1("MSI PRO Z890-P WIFI (MS-7E34)"),
    set1("MSI B850 GAMING PLUS WIFI PZ (MS-7E75)"),
    set1("MSI MAG X870E TOMAHAWK MAX WIFI PZ (MS-7E84)"),
    set1("MSI PRO B850M-A WIFI PZ (MS-7E78)"),
    set1("MSI B850MPOWER (MS-7E83)"),
    set1("MSI B840M GAMING WIFI6E (MS-7E76)"),
    set1("MSI PRO B850M-A WIFI (MS-7E66)"),
    set1("MSI PRO B850-S WIFI6E (MS-7E80)"),
    set1("MSI B850M GAMING WIFI (MS-7E82)"),
    set1("MSI PRO B850-S EVO WIFI (MS-7E97)"),
    set1("MSI B850M GAMING WIFI6E (MS-7E87)"),
    set1("MSI PRO B840-P WIFI (MS-7E57)"),
    set1("MSI MEG X870E ACE MAX (MS-7E85)"),
    set1("MSI B850 GAMING PRO WIFI6E (MS-7E89)"),
    set1("MSI PRO B860-P WIFI (MS-7E41)"),
    set1("MSI MAG X870E TOMAHAWK MAX WIFI (MS-7E59)"),
];

/// Lookup key for a DMI baseboard product string (upstream: `"MSI " + getMainboard()`).
pub fn config_key(baseboard_product: &str) -> String {
    format!("MSI {}", baseboard_product.trim())
}

/// Exact-match lookup, as upstream does.
pub fn board_config(key: &str) -> Option<BoardConfig> {
    BOARDS.iter().copied().find(|b| b.name == key)
}
