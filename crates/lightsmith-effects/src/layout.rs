// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Deterministic auto-generated spatial layout across a group of devices (design D4).

use std::ops::Range;

use lightsmith_core::{DeviceId, DeviceInfo, LedPos, Zone, ZoneShape};

/// Horizontal gap between adjacent equal-width device cells before normalization.
const DEVICE_GAP: f64 = 0.1;

/// Normalized 2D LED positions across a group of devices and each device's slice range.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Layout {
    /// Flat LED positions in `[0.0, 1.0]^2` (origin top-left, `+y` down), ordered by
    /// device layout order, then zone order, then LED index order.
    pub positions: Vec<LedPos>,
    /// Per-device LED slice ranges into [`Self::positions`], in device layout order.
    pub ranges: Vec<(DeviceId, Range<usize>)>,
}

/// Build a deterministic normalized layout over `devices`.
///
/// Ordering is independent of input order: devices appearing in `layout_order` come first
/// in that order, followed by the remaining devices in ascending [`DeviceId`] order.
/// Each device occupies an equal-width cell left to right with a `0.1` cell gap, normalized
/// so the group spans `[0.0, 1.0]`. Within a device, zones stack top to bottom with band
/// heights proportional to their row count (Matrix: height; Linear and Single: 1).
pub fn build(devices: &[&DeviceInfo], layout_order: &[DeviceId]) -> Layout {
    if devices.is_empty() {
        return Layout::default();
    }

    let mut ordered: Vec<&DeviceInfo> = devices.to_vec();
    let order_rank = |id: &DeviceId| {
        layout_order
            .iter()
            .position(|entry| entry == id)
            .unwrap_or(usize::MAX)
    };
    ordered.sort_by(|a, b| (order_rank(&a.id), &a.id).cmp(&(order_rank(&b.id), &b.id)));

    let device_count = ordered.len();
    let total_width = device_count as f64 + (device_count - 1) as f64 * DEVICE_GAP;
    let total_leds: usize = ordered.iter().map(|d| d.led_count()).sum();

    let mut positions = Vec::with_capacity(total_leds);
    let mut ranges = Vec::with_capacity(device_count);

    for (device_idx, info) in ordered.iter().enumerate() {
        let start = positions.len();
        let cell_start = device_idx as f64 * (1.0 + DEVICE_GAP);
        let total_rows: usize = info.zones.iter().map(zone_row_count).sum();

        let mut row_cursor: usize = 0;
        for zone in &info.zones {
            let rows = zone_row_count(zone);
            let band_top = row_cursor as f64 / total_rows as f64;
            let band_height = rows as f64 / total_rows as f64;
            let band_center = band_top + 0.5 * band_height;
            row_cursor += rows;

            let zone_len = zone.len();
            if zone_len == 0 {
                continue;
            }

            match zone.shape() {
                ZoneShape::Single => {
                    let x = normalize_coord((cell_start + 0.5) / total_width);
                    let y = normalize_coord(band_center);
                    for _ in 0..zone_len {
                        positions.push(LedPos { x, y });
                    }
                }
                ZoneShape::Linear => {
                    let y = normalize_coord(band_center);
                    let denom = zone_len as f64;
                    for i in 0..zone_len {
                        let local_x = (i as f64 + 0.5) / denom;
                        let x = normalize_coord((cell_start + local_x) / total_width);
                        positions.push(LedPos { x, y });
                    }
                }
                ZoneShape::Matrix => {
                    let fallback = LedPos {
                        x: normalize_coord((cell_start + 0.5) / total_width),
                        y: normalize_coord(band_center),
                    };
                    let mut zone_positions = vec![fallback; zone_len];
                    if let Some(matrix) = zone.matrix_layout()
                        && matrix.width > 0
                        && matrix.height > 0
                    {
                        let w = matrix.width;
                        let h = matrix.height;
                        for (cell_idx, cell) in matrix.cells.iter().enumerate() {
                            if let Some(led_idx) = *cell
                                && led_idx < zone_len
                            {
                                let col = cell_idx % w;
                                let row = cell_idx / w;
                                let local_x = (col as f64 + 0.5) / w as f64;
                                let x = normalize_coord((cell_start + local_x) / total_width);
                                let y = normalize_coord(
                                    band_top + ((row as f64 + 0.5) / h as f64) * band_height,
                                );
                                zone_positions[led_idx] = LedPos { x, y };
                            }
                        }
                    } else {
                        let y = normalize_coord(band_center);
                        let denom = zone_len as f64;
                        for (i, slot) in zone_positions.iter_mut().enumerate() {
                            let local_x = (i as f64 + 0.5) / denom;
                            *slot = LedPos {
                                x: normalize_coord((cell_start + local_x) / total_width),
                                y,
                            };
                        }
                    }
                    positions.extend(zone_positions);
                }
            }
        }

        let end = positions.len();
        ranges.push((info.id.clone(), start..end));
    }

    Layout { positions, ranges }
}

fn zone_row_count(zone: &Zone) -> usize {
    match zone.shape() {
        ZoneShape::Matrix => zone.matrix_height().unwrap_or(1).max(1),
        ZoneShape::Linear | ZoneShape::Single => 1,
    }
}

#[inline]
fn normalize_coord(v: f64) -> f32 {
    if v.is_finite() {
        (v as f32).clamp(0.0, 1.0)
    } else {
        0.0
    }
}
