// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! USB ids that mean "waiting for firmware". Nothing that sends captured or described bytes
//! (replay, protocol packs) may talk to one of them.

/// Whether `vid:pid` is a known bootloader or DFU device (exact pairs and ranges).
pub const fn is_known_bootloader(vid: u16, pid: u16) -> bool {
    matches!(
        (vid, pid),
        (0x0483, 0xDF11)                            // STMicroelectronics STM32 DFU
            | (0x03EB, 0x2FF0..=0x2FFF)             // Atmel / Microchip DFU bootloaders
            | (0x2E8A, 0x0003)                      // Raspberry Pi RP2040 BOOTSEL
            | (0x16C0, 0x0478)                      // PJRC Teensy HalfKay bootloader
            | (0x2341, 0x0036 | 0x0037)             // Arduino Leonardo / Micro bootloader
            | (0x1B4F, 0x9203 | 0x9205 | 0x9207)    // SparkFun bootloader
            | (0x04B4, 0x8613 | 0x00F3)             // Cypress FX2/FX3 bootloader
            | (0x1915, 0x521F)                      // Nordic Semiconductor USB DFU
            | (0x04D8, 0x003C)                      // Microchip HID bootloader
            | (0x046D, 0xAAAA | 0xAAAB)             // Logitech firmware bootloader
            | (0x093A, 0x0000) // Generic invalid / recovery PID
    )
}

#[cfg(test)]
mod tests {
    use super::is_known_bootloader;

    #[test]
    fn exact_pairs_and_ranges() {
        assert!(is_known_bootloader(0x0483, 0xDF11));
        assert!(is_known_bootloader(0x03EB, 0x2FF7));
        assert!(!is_known_bootloader(0x03EB, 0x3000));
        assert!(!is_known_bootloader(0x0483, 0x5740));
    }
}
