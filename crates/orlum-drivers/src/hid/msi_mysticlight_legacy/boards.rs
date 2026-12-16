// SPDX-License-Identifier: GPL-3.0-or-later
// Ported from OpenRGB: Controllers/MSIMotherboardController/MSIMotherboardControllerDetect.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/MSIMotherboardController/MSIMotherboard112Controller/MSIMotherboard112Controller.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/MSIMotherboardController/MSIMotherboard162Controller/MSIMotherboard162Controller.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/MSIMotherboardController/MSIMotherboard185Controller/MSIMotherboard185Controller.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Upstream authors: thombo (17 Dec 2022, MSIMotherboard112Controller.cpp); T-bond (03 Apr 2020)
// and Adam Honse (06 Mar 2021), MSIMotherboard162Controller.cpp and
// MSIMotherboard185Controller.cpp; MSIMotherboardControllerDetect.cpp has no author line.
// Part of the OpenRGB project.
//! Device and board tables of the legacy Mystic Light variants.
//!
//! - [`PIDS`]: every `1462:<pid>` the upstream detector registers (usage page `0x0001`,
//!   usage `0x00`). The PIDs upstream keeps behind `ENABLE_UNTESTED_MYSTIC_LIGHT` (bricking
//!   risk) and the ones it lists only as Linux udev rules are left out.
//! - [`BOARDS_162`] / [`BOARDS_185`]: upstream's per-board zone sets and onboard LED counts.
//!   Boards not in a table get upstream's defaults. The 112 variant has one fixed layout.
//!
//! The variant is not taken from these tables: it is the length of the board's `0x52`
//! feature report (112, 162 or 185 bytes), as upstream decides it.

use super::protocol::{Area, Board, Layout};

/// MSI USB vendor id of the per-board Mystic Light controllers.
pub(crate) const VID: u16 = 0x1462;

/// Board PIDs registered by the upstream detector (VID [`VID`]), in upstream order.
pub(crate) static PIDS: &[u16] = &[
    0x1720, 0x7B12, 0x7B16, 0x7B17, 0x7B18, 0x7B50, 0x7B85, 0x7B92, 0x7B93, 0x7C02, 0x7C34, 0x7C35,
    0x7C36, 0x7C37, 0x7C56, 0x7C59, 0x7C60, 0x7C67, 0x7C71, 0x7C73, 0x7C75, 0x7C76, 0x7C77, 0x7C79,
    0x7C80, 0x7C81, 0x7C82, 0x7C83, 0x7C84, 0x7C86, 0x7C87, 0x7C90, 0x7C91, 0x7C92, 0x7C94, 0x7C95,
    0x7C98, 0x7D03, 0x7D04, 0x7D06, 0x7D07, 0x7D08, 0x7D09, 0x7D13, 0x7D14, 0x7D15, 0x7D17, 0x7D18,
    0x7D19, 0x7D20, 0x7D25, 0x7D27, 0x7D28, 0x7D29, 0x7D30, 0x7D31, 0x7D32, 0x7D33, 0x7D36, 0x7D37,
    0x7D38, 0x7D40, 0x7D41, 0x7D42, 0x7D43, 0x7D46, 0x7D50, 0x7D51, 0x7D52, 0x7D53, 0x7D54, 0x7D59,
    0x7D67, 0x7D69, 0x7D70, 0x7D73, 0x7D74, 0x7D75, 0x7D76, 0x7D77, 0x7D78, 0x7D86, 0x7D88, 0x7D89,
    0x7D90, 0x7D91, 0x7D93, 0x7D96, 0x7D97, 0x7D98, 0x7D99, 0x7E01, 0x7E03, 0x7E06, 0x7E07, 0x7E09,
    0x7E10, 0x7E20, 0x7E30, 0x7E32, 0x7E34, 0x7E59, 0x7E66, 0x7E70, 0x7E76, 0x7E80, 0x7E81, 0x7E86,
    0xB926,
];

/// One board row: zone set, onboard LEDs behind the sync master and the minimum controller
/// firmware (APROM) version upstream requires (0 = any).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BoardRow {
    pub id: u16,
    pub onboard_leds: usize,
    pub areas: &'static [Area],
    pub min_firmware: u8,
}

use Area::{
    JCorsair as COR, JPipe1 as P1, JPipe2 as P2, JRainbow1 as R1, JRainbow2 as R2, JRainbow3 as R3,
    JRgb1 as G1, JRgb2 as G2, Onboard as ON,
};

/// 112 variant: upstream `zones_set` (7 onboard records; LEDs 0-5 drive slots 1-6).
pub(crate) const AREAS_112: &[Area] = &[G1, R1, COR, ON];
/// Onboard LEDs of the 112 variant that have their own record.
pub(crate) const ONBOARD_112: usize = 6;

const SET162_0: &[Area] = &[G1, G2, R1, COR, ON];
const SET162_1: &[Area] = &[G1, G2, R1, ON];
const SET162_2: &[Area] = &[G1, G2, R1, R2, ON];
const SET162_3: &[Area] = &[R1, ON];

const fn b162(id: u16, onboard_leds: usize, areas: &'static [Area]) -> BoardRow {
    BoardRow {
        id,
        onboard_leds,
        areas,
        min_firmware: 0,
    }
}

/// 162 variant board configurations (upstream `board_configs`).
pub(crate) static BOARDS_162: &[BoardRow] = &[
    b162(0x1720, 10, SET162_0), // MPG Z390 GAMING EDGE AC
    b162(0x7B12, 10, SET162_0), // MEG Z390 ACE
    b162(0x7B17, 10, SET162_0), // MPG Z390 GAMING PRO CARBON
    b162(0x7B18, 6, SET162_1),  // MAG Z390 TOMAHAWK
    b162(0x7B50, 6, SET162_2),  // MPG Z390M GAMING EDGE AC
    b162(0x7B85, 7, SET162_0),  // B450 GAMING PRO CARBON
    b162(0x7B92, 10, SET162_0), // MEG X399 CREATION
    b162(0xB926, 3, SET162_3),  // MPG B460 TRIDENT AS
];

/// 162 default for boards not in [`BOARDS_162`]: 10 onboard LEDs, `zones_set0`.
pub(crate) const DEFAULT_162: (usize, &[Area]) = (10, SET162_0);

const SET185_ALL: &[Area] = &[G1, G2, R1, R2, COR, P1, P2, ON];
const SET185_0: &[Area] = &[G1, G2, R1, R2, ON];
const SET185_1: &[Area] = &[G1, R1, R2, COR];
const SET185_2: &[Area] = &[G1, R1, R2, ON];
const SET185_3: &[Area] = &[G1, R1, R2, COR, P1, ON];
const SET185_5: &[Area] = &[G1, R1];
const SET185_6: &[Area] = &[R1];
const SET185_7: &[Area] = &[G1, G2, R1, R2, P1, ON];
const SET185_8: &[Area] = &[G1, R1, R2, COR, P1, P2];
const SET185_9: &[Area] = &[G1, R1, R2, COR, P1];
const SET185_10: &[Area] = &[G1, R1, R2, R3];
const SET185_11: &[Area] = &[G1, R1, R2];
const SET185_12: &[Area] = &[G1, R1, R2, R3, P1, ON];
const SET185_13: &[Area] = &[G1, G2, R1, R2];
const SET185_14: &[Area] = &[R1, R2];
const SET185_15: &[Area] = &[G1, R1, R2, R3, P1, P2, ON];
const SET185_16: &[Area] = &[G1, R1, R2, R3, P1, P2];
const SET185_17: &[Area] = &[G1, G2, R1, R2, P1];
const SET185_18: &[Area] = &[G1, R1, R2, R3, P1];
const SET185_19: &[Area] = &[R1, R2, R3];
const SET185_20: &[Area] = &[G1];
const SET185_21: &[Area] = &[G1, G2, R1, R2, COR, P1, P2, ON];

const fn b185(id: u16, onboard_leds: usize, areas: &'static [Area], min_firmware: u8) -> BoardRow {
    BoardRow {
        id,
        onboard_leds,
        areas,
        min_firmware,
    }
}

/// 185 variant board configurations (upstream `board_configs`; the per-LED columns are not
/// used because this driver sets colours per zone).
pub(crate) static BOARDS_185: &[BoardRow] = &[
    b185(0x7B93, 6, SET185_3, 0),  // MPG X570 GAMING PRO CARBON WIFI
    b185(0x7C34, 0, SET185_8, 0),  // MEG X570 GODLIKE
    b185(0x7C35, 0, SET185_9, 0),  // MEG X570 ACE
    b185(0x7C36, 6, SET185_3, 0),  // PRESTIGE X570 CREATION
    b185(0x7C37, 6, SET185_0, 0),  // MPG X570 GAMING PLUS
    b185(0x7C56, 6, SET185_2, 6),  // MPG B550 GAMING PLUS
    b185(0x7C59, 0, SET185_9, 0),  // CREATOR TRX40
    b185(0x7C60, 6, SET185_1, 0),  // TRX40-A PRO
    b185(0x7C67, 6, SET185_5, 0),  // MAG B365M MORTAR
    b185(0x7C71, 6, SET185_3, 0),  // MEG Z490 ACE
    b185(0x7C73, 6, SET185_3, 0),  // MPG Z490 GAMING CARBON WIFI
    b185(0x7C75, 6, SET185_2, 0),  // MPG Z490 GAMING PLUS
    b185(0x7C76, 6, SET185_0, 0),  // MPG Z490M GAMING EDGE
    b185(0x7C77, 0, SET185_14, 0), // MEG Z490I UNIFY
    b185(0x7C79, 6, SET185_0, 0),  // MPG Z490 GAMING EDGE WIFI
    b185(0x7C80, 6, SET185_0, 0),  // MAG Z490 TOMAHAWK
    b185(0x7C02, 6, SET185_0, 0),  // MAG B450 TOMAHAWK MAX
    b185(0x7C81, 6, SET185_0, 0),  // MAG B460 TOMAHAWK
    b185(0x7C82, 6, SET185_5, 0),  // MAG B460M MORTAR WIFI
    b185(0x7C83, 6, SET185_5, 0),  // B460M PRO-VDH WIFI
    b185(0x7C84, 6, SET185_0, 0),  // MAG X570 TOMAHAWK WIFI
    b185(0x7C86, 6, SET185_5, 0),  // MPG B460I GAMING EDGE
    b185(0x7C87, 6, SET185_13, 0), // B450M BAZOOKA MAX WIFI
    b185(0x7C90, 6, SET185_3, 0),  // MPG B550 GAMING CARBON WIFI
    b185(0x7C91, 6, SET185_0, 0),  // MAG B550 TOMAHAWK
    b185(0x7C92, 6, SET185_6, 0),  // MPG B550I GAMING EDGE WIFI
    b185(0x7C94, 6, SET185_11, 0), // MAG B550M MORTAR
    b185(0x7C95, 6, SET185_0, 0),  // B550M PRO-VDH WIFI
    b185(0x7C98, 6, SET185_5, 0),  // Z490 PLUS
    b185(0x7D03, 0, SET185_8, 0),  // MPG Z590 GODLIKE
    b185(0x7D06, 4, SET185_3, 0),  // MPG Z590 GAMING FORCE
    b185(0x7D07, 4, SET185_7, 0),  // MPG Z590 GAMING EDGE WIFI
    b185(0x7D08, 6, SET185_0, 0),  // MAG Z590 TOMAHAWK
    b185(0x7D09, 6, SET185_11, 0), // Z590-A PRO WIFI
    b185(0x7D13, 6, SET185_1, 0),  // MEG B550 UNIFY
    b185(0x7D14, 6, SET185_5, 0),  // A520M PRO
    b185(0x7D15, 6, SET185_0, 0),  // MAG B560 TOMAHAWK WIFI
    b185(0x7D17, 6, SET185_11, 0), // MAG B560M MORTAR
    b185(0x7D18, 6, SET185_5, 0),  // MAG B560M PRO-VDH
    b185(0x7D19, 6, SET185_5, 0),  // MPG B560I GAMIING EDGE WIFI
    b185(0x7D20, 6, SET185_5, 0),  // MAG B560M PRO
    b185(0x7D25, 6, SET185_11, 0), // PRO Z690-A WIFI DDR4
    b185(0x7D27, 6, SET185_1, 0),  // MEG Z690 ACE
    b185(0x7D28, 6, SET185_1, 0),  // MEG Z690 UNIFY-X
    b185(0x7D29, 6, SET185_6, 0),  // MEG Z690I UNIFY
    b185(0x7D30, 6, SET185_3, 0),  // MPG Z690 CARBON WIFI
    b185(0x7D31, 4, SET185_12, 0), // MPG EDGE WIFI DDR4
    b185(0x7D32, 1, SET185_10, 0), // MAG Z690 TOMAHAWK WIFI DDR4
    b185(0x7D33, 6, SET185_5, 0),  // PRO Z790-VC WIFI
    b185(0x7D36, 6, SET185_5, 0),  // PRO Z690-P DDR4
    b185(0x7D37, 6, SET185_11, 0), // PRO B760M-VC WIFI (MS-7D37) - fans on JRAINBOW2
    b185(0x7D38, 0, SET185_1, 0),  // MEG Z590 UNIFY-X
    b185(0x7D40, 0, SET185_5, 0),  // MPG B760i EDGE WIFI DDR4
    b185(0x7D41, 6, SET185_13, 0), // MAG B660M TOMAHAWK WIFI DDR4
    b185(0x7D42, 6, SET185_11, 0), // MAG B660 MORTAR WIFI DDR4
    b185(0x7D43, 0, SET185_11, 0), // PRO B660M-A WIFI DDR4
    b185(0x7D46, 0, SET185_11, 0), // PRO H610M-G DDR4
    b185(0x7D50, 6, SET185_3, 0),  // MEG X570S ACE MAX
    b185(0x7D51, 6, SET185_1, 0),  // MEG X570S UNIFY-X MAX
    b185(0x7D52, 6, SET185_3, 0),  // MPG X570S CARBON EK X
    b185(0x7D53, 6, SET185_0, 0),  // MPG X570S EDGE MAX WIFI
    b185(0x7D54, 6, SET185_0, 0),  // MAG X570S TOMAHAWK MAX WIFI
    b185(0x7D59, 0, SET185_11, 0), // PRO B660-A DDR4
    b185(0x7D67, 0, SET185_11, 0), // PRO X670-P WIFI
    b185(0x7D69, 9, SET185_15, 0), // MEG X670E ACE
    b185(0x7D70, 0, SET185_9, 0),  // MPG X670E Carbon WIFI
    b185(0x7D73, 1, SET185_6, 0),  // MPG B650I EDGE WIFI
    b185(0x7D74, 0, SET185_18, 0), // MPG B650 CARBON WIFI
    b185(0x7D75, 0, SET185_13, 0), // MAG B650 TOMAHAWK WIFI
    b185(0x7D76, 0, SET185_13, 0), // MAG B650M MORTAR WIFI
    b185(0x7D77, 0, SET185_13, 0), // PRO B650M-A WIFI
    b185(0x7D78, 0, SET185_13, 0), // PRO B650-P WIFI
    b185(0x7D86, 0, SET185_16, 0), // MEG Z790 ACE
    b185(0x7D88, 0, SET185_20, 0), // MPG Z790-S WIFI
    b185(0x7D89, 0, SET185_18, 0), // MPG Z790 CARBON WIFI
    b185(0x7D90, 0, SET185_11, 0), // B760M BOMBER DDR4
    b185(0x7D91, 1, SET185_10, 0), // MAG Z790 TOMAHAWK WIFI
    b185(0x7D93, 6, SET185_2, 0),  // Z790 GAMING PRO WIFI
    b185(0x7D96, 0, SET185_13, 0), // MAG B760 TOMAHAWK WIFI DDR5
    b185(0x7D97, 6, SET185_11, 0), // MAG B660 MORTAR MAX WIFI DDR4
    b185(0x7D98, 0, SET185_11, 0), // PRO B760-P WIFI DDR4
    b185(0x7D99, 6, SET185_11, 0), // PRO B760M-A WIFI DDR4
    b185(0x7E01, 0, SET185_11, 0), // MAG B760M MORTAR MAX
    b185(0x7E03, 6, SET185_6, 0),  // MPG Z790I EDGE WIFI
    b185(0x7E06, 0, SET185_11, 0), // PRO Z790-P WIFI DDR4
    b185(0x7E07, 0, SET185_10, 0), // PRO Z790-A WIFI DDR4
    b185(0x7E09, 0, SET185_19, 0), // B650M PROJECT ZERO
    b185(0x7E10, 0, SET185_17, 0), // MPG B650 EDGE WIFI
    b185(0x7E12, 0, SET185_13, 0), // MAG X670E TOMAHAWK WIFI
    b185(0x0076, 0, SET185_13, 0), // MAG X670E TOMAHAWK WIFI (Common PID)
    b185(0x7E16, 0, SET185_13, 0), // X670E GAMING PLUS WIFI
    b185(0x7E24, 0, SET185_13, 0), // B650M GAMING PLUS WIFI
    b185(0x7E25, 1, SET185_10, 0), // MAG Z790 TOMAHAWK MAX WIFI
    b185(0x7E26, 0, SET185_13, 0), // B650 GAMING PLUS WIFI
    b185(0x7E27, 0, SET185_13, 0), // PRO B650M-P
    b185(0x7E28, 6, SET185_21, 0), // MSI PRO A620M-B (MS-7E28)
    b185(0x7E30, 0, SET185_13, 0), // B650M GAMING WIFI (MS-7E30)
];

/// 185 default for boards not in [`BOARDS_185`]: 6 onboard LEDs, all zones.
pub(crate) const DEFAULT_185: (usize, &[Area]) = (6, SET185_ALL);

/// The row for board `id` of `layout`, else upstream's default for the variant.
pub(crate) fn board_row(layout: Layout, id: u16) -> BoardRow {
    let (table, (onboard_leds, areas)): (&[BoardRow], _) = match layout {
        Layout::L112 => (&[], (ONBOARD_112, AREAS_112)),
        Layout::L162 => (BOARDS_162, DEFAULT_162),
        Layout::L185 => (BOARDS_185, DEFAULT_185),
    };
    table
        .iter()
        .copied()
        .find(|r| r.id == id)
        .unwrap_or(BoardRow {
            id,
            onboard_leds,
            areas,
            min_firmware: 0,
        })
}

/// The board layout the driver writes for `row`.
pub(crate) fn board(layout: Layout, row: BoardRow) -> Board {
    Board {
        layout,
        id: row.id,
        areas: row.areas,
        onboard_leds: row.onboard_leds,
    }
}

/// Board id of a 185 board on the common `0db0:0076` controller: upstream reads it from the
/// first four characters of the serial number, as hex.
pub(crate) fn common_board_id(serial: Option<&str>) -> Option<u16> {
    let head = serial?.get(..4)?;
    u16::from_str_radix(head, 16).ok()
}
