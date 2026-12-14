// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Shared grammar text, tool descriptions and the advisory-policy instructions.

use std::fmt::Write as _;

use orlum_core::{EffectInfo, ParamKind, ParamValue};

/// Selector grammar, with an example of each form.
pub const SELECTOR_GRAMMAR: &str = "\
Selector grammar (the `selector` argument):
- `all`: every device. Example: `all`
- an exact device id `<bus>:<vid4>:<pid4>:<discriminator>` as returned by list_devices. Example: `hid:1b1c:1b2d:a1b2c3d4`
- `kind:<kind>`: every device of a kind (motherboard, dram, gpu, keyboard, mouse, mousepad, headset, cooler, fan_hub, led_strip, light, speaker, microphone, system, other). Example: `kind:keyboard`
- `name:<glob>`: devices whose name matches a case-insensitive glob (`*` and `?`); quote values containing commas. Example: `name:*Strix*`
- `zone:<device-id>/<zone-name>`: one zone of one device. Example: `zone:hid:1b1c:1b2d:a1b2c3d4/Logo`
- `led:<device-id>/<zone-name>/<led-name>`: one light, such as one key, for set_color only. Quote names that contain `/`, `,` or quotes. Example: `led:hid:1b1c:1b2d:a1b2c3d4/Keys/W`
- a comma-separated union of the above. Example: `kind:keyboard, kind:mouse`
A bare kind word such as `keyboard` is not valid; write `kind:keyboard`.";

/// Short selector summary used in error hints.
pub const SELECTOR_HINT: &str = "Selectors: `all`, a device id from list_devices, `kind:<kind>` (e.g. `kind:keyboard`), `name:<glob>` (e.g. `name:*Strix*`), `zone:<device-id>/<zone-name>`, `led:<device-id>/<zone-name>/<led-name>`, or a comma-separated union.";

/// Color input forms, with an example of each.
pub const COLOR_GRAMMAR: &str = "\
Color forms (the `color` argument):
- `#rgb`: `#f80`
- `#rrggbb`: `#ff8800`
- `rrggbb` (bare 6-digit hex): `ff8800`
- `rgb(r, g, b)`: `rgb(255, 136, 0)`
- `hsl(h, s%, l%)`: `hsl(32, 100%, 50%)`
- CSS color names: `red`, `teal`, `rebeccapurple`
- `off`: black (LEDs off)
- Kelvin white temperatures 1000k–40000k: `2700k` (warm white), `6500k` (daylight)";

/// Short color summary used in error hints.
pub const COLOR_HINT: &str = "Accepted colors: `#rgb`, `#rrggbb`, `rrggbb`, `rgb(r,g,b)`, `hsl(h,s%,l%)`, CSS names such as `red`, `off`, or Kelvin such as `2700k`.";

/// Advisory policy, returned as the `initialize` instructions.
pub const INSTRUCTIONS: &str = "\
Orlum controls the RGB lighting of this Windows PC (keyboards, mice, RAM, GPUs, fans, LED strips, smart lights). \
Start with list_devices to learn device ids, kinds, zones and statuses, then use set_color or apply_effect with a selector. \
Use get_state to see what each device currently shows and who changed it last. \
Profiles are named snapshots: load_profile applies one, save_profile stores the current state. \
Non-lighting settings and readings (battery, DPI, buttons, audio, sensors) are device properties: read them with get_properties and change one with set_property. \
Always confirm with the user before overwriting an existing profile (save_profile with overwrite: true). \
Tool errors are JSON {\"ok\":false,\"error\":{\"code\",\"message\",\"hint\"}}; follow the hint to self-correct. \
Policy: the client name, change attribution and rate limit (10 lighting changes per second) are advisory, not a security boundary. \
Any interactive user on this machine can reach the Orlum service directly through the `orlum` CLI, and this server grants nothing beyond what that CLI can do. \
If a user points their agent at Orlum, what the agent does is up to that user.";

pub fn list_devices_description() -> String {
    format!(
        "List the RGB lighting devices Orlum knows about. Call this first to learn device ids, names, kinds, zones and statuses before targeting devices, and again whenever a selector matches nothing. \
Returns {{devices: [{{id, name, vendor, kind, status, hint?, led_count, zones: [{{name, led_count}}], capabilities, properties: [{{id, label, access}}]}}], conflicts: [...]}}. \
A device whose status is not `ok` may carry a `hint` to relay to the user. `conflicts` lists vendor RGB software or Windows Dynamic Lighting that may fight Orlum for the hardware.\n\n\
The optional `selector` filters the list (default `all`).\n\n{SELECTOR_GRAMMAR}"
    )
}

pub fn get_state_description() -> String {
    format!(
        "Read the current desired lighting state without changing anything. Call it to see what each device shows now, or to verify a change. \
Returns {{devices: [{{id, source, brightness, status, last_change}}], active_profile}}. `source` is tagged by `kind` (`static` with `colors`, `hardware_mode` with `mode_name`, `effect` with `effect_id` and `params`, `off`, `external`) or null when Orlum does not manage the device. \
`last_change` is {{client, method, at}} for the last change (for example client `mcp:claude-code`) or null. `active_profile` is the loaded profile name, or null.\n\n\
The optional `selector` limits the devices (default `all`).\n\n{SELECTOR_GRAMMAR}"
    )
}

pub fn set_color_description() -> String {
    format!(
        "Set devices (or zones) to one static color. Use it for requests like \"make my keyboard red\" or \"warm white everywhere\". \
Stops any running effect on the targeted devices. Optional `brightness` (0.0–1.0) scales the output. \
Returns {{devices: [{{id, outcome, code?, message?}}], color, brightness}}: `outcome` is `applied`, `deferred` (device busy; applied when it is free), `skipped`, `absent` or `failed`; `color` is the normalized `#rrggbb` value. \
The call succeeds if at least one device is applied or deferred. Limited to 10 lighting changes per second per session: batch targets into one comma-separated selector instead of many calls.\n\n\
{SELECTOR_GRAMMAR}\n\n{COLOR_GRAMMAR}"
    )
}

pub fn apply_effect_description(effects: &[EffectInfo]) -> String {
    let mut out = String::from(
        "Run a software lighting effect (animated or static) on devices. Use it for requests like \"rainbow on everything\" or \"slow breathing blue keyboard\". \
`selector` defaults to `all`; `params` is an object of effect parameters (omitted ones use their defaults); optional `brightness` is 0.0–1.0. \
Returns {devices: [{id, outcome, code?, message?}], effect, params} where `params` are the effective values with defaults filled in. Devices that cannot be driven directly are `skipped` with code `unsupported`. \
Shares the 10-changes-per-second limit with set_color.\n\nAvailable effects:\n",
    );
    out.push_str(&effect_list(effects));
    out.push_str(
        "\nColor parameters accept `#rrggbb` hex; color lists are arrays of `#rrggbb` strings.\n\n",
    );
    out.push_str(SELECTOR_GRAMMAR);
    out
}

pub fn load_profile_description() -> String {
    "Apply a stored lighting profile by name. A profile is what the Orlum app calls a scene. Use it when the user names a saved setup or scene (for example \"gaming\"); pass the profile `name`, not the scene's display name. \
Returns {name, devices: [{id, outcome, code?, message?}]}: devices listed in the profile but not connected are `absent`, devices that cannot take their entry are `skipped`. \
An unknown name fails with `not_found` and a hint listing the existing profiles, each with its scene display name in parentheses when one is set (for example `evening (\"Evening\")`)."
        .to_owned()
}

pub fn save_profile_description() -> String {
    "Save the current lighting state of all devices as a named profile (what the Orlum app calls a scene), to restore later with load_profile. \
Returns {name, overwritten}. Without `overwrite: true`, saving over an existing profile fails with `already_exists`; only retry with `overwrite: true` after the user agreed to replace that profile. \
Names are 1–64 characters from a-z, 0-9, `-` and `_`, starting with a letter or digit."
        .to_owned()
}

/// One line per effect with its parameters, types, ranges and defaults.
pub fn effect_list(effects: &[EffectInfo]) -> String {
    let mut out = String::new();
    for e in effects {
        let _ = write!(out, "- `{}` ({}): {}", e.id, e.name, e.description);
        if e.params.is_empty() {
            out.push_str(" No parameters.\n");
            continue;
        }
        out.push_str(" Parameters:\n");
        for p in &e.params {
            let _ = write!(out, "  - `{}` ", p.key);
            match &p.kind {
                ParamKind::Color => out.push_str("color"),
                ParamKind::ColorList { min_len, max_len } => {
                    let _ = write!(out, "color list, {min_len}–{max_len} colors");
                }
                ParamKind::Number {
                    min,
                    max,
                    step,
                    unit,
                } => {
                    let _ = write!(out, "number {min}–{max}, step {step}");
                    if let Some(u) = unit {
                        let _ = write!(out, " ({u})");
                    }
                }
                ParamKind::Enum { options } => {
                    let _ = write!(out, "one of {}", options.join(", "));
                }
                ParamKind::Bool => out.push_str("boolean"),
            }
            let _ = write!(out, ", default {}", format_value(&p.default));
            if let Some(d) = &p.description {
                let _ = write!(out, ": {d}");
            }
            out.push('\n');
        }
    }
    out
}

pub fn format_value(v: &ParamValue) -> String {
    serde_json::to_string(v).unwrap_or_else(|_| "?".to_owned())
}

/// Comma-separated effect ids, for hints.
pub fn effect_ids(effects: &[EffectInfo]) -> String {
    effects
        .iter()
        .map(|e| e.id.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}
