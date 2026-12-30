// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Loader tests by section (moved unchanged from the single-file `config.rs`).

use orlum_drivers::net::hue::HueBridgeConfig;
use orlum_drivers::net::lights::NetLightConfig;

use super::hue::default_hue;
use super::*;

mod drivers_tests {
    use super::*;
    use orlum_drivers::Stability;

    #[test]
    fn defaults_allow_every_driver() {
        let (cfg, warnings) = load_str("");
        assert!(warnings.is_empty());
        let gate = cfg.drivers.gate();
        assert!(gate.allows_named("msi_mysticlight", Stability::Verified));
        assert!(gate.allows_named("razer_chroma", Stability::Experimental));
        assert!(cfg.drivers.user_packs);
    }

    #[test]
    fn enable_disable_and_flags() {
        let (cfg, warnings) = load_str(
            "[drivers]\nenable = [\"razer_chroma\", \" qmk_via \"]\ndisable = [\"lamparray\", \"qmk_via\"]\nexperimental = false\nuser_packs = false\n",
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        let gate = cfg.drivers.gate();
        assert!(gate.allows_named("razer_chroma", Stability::Experimental));
        assert!(!gate.allows_named("qmk_via", Stability::Experimental));
        assert!(!gate.allows_named("lamparray", Stability::Verified));
        assert!(!gate.allows_named("nzxt_hue2", Stability::Experimental));
        assert!(!cfg.drivers.user_packs);
        let (cfg, _) = load_str("[drivers]\nexperimental = true\n");
        assert!(
            cfg.drivers
                .gate()
                .allows_named("nzxt_hue2", Stability::Experimental)
        );
    }

    #[test]
    fn wrong_types_warn_and_fall_back() {
        let (cfg, warnings) =
            load_str("[drivers]\nexperimental = \"yes\"\nenable = \"x\"\nbogus = 1\n");
        assert_eq!(warnings.len(), 3, "{warnings:?}");
        assert_eq!(cfg.drivers, DriversSection::default());
    }
}

mod openrgb_tests {
    use super::*;

    #[test]
    fn openrgb_defaults_values_and_warnings() {
        let (cfg, _) = load_str("");
        assert_eq!(cfg.openrgb, OpenRgbConfig::default());
        assert!(!cfg.openrgb.enabled);
        let (cfg, warnings) =
            load_str("[openrgb]\nenabled = true\nhost = \" 10.0.0.2 \"\nport = 6743\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(cfg.openrgb.enabled);
        assert_eq!(cfg.openrgb.host, "10.0.0.2");
        assert_eq!(cfg.openrgb.port, 6743);
        let (cfg, warnings) =
            load_str("[openrgb]\nenabled = 1\nhost = \"\"\nport = 70000\nbogus = 1\n");
        assert_eq!(warnings.len(), 4, "{warnings:?}");
        assert_eq!(cfg.openrgb, OpenRgbConfig::default());
    }
}

mod smbus_tests {
    use super::*;

    #[test]
    fn smbus_is_off_by_default() {
        let (cfg, warnings) = load_str("");
        assert!(warnings.is_empty());
        assert_eq!(cfg.smbus, SmbusConfig::default());
        assert!(!cfg.smbus.enabled);
        assert!(!cfg.smbus.allow_remap);
        assert!(!cfg.smbus.piix4_aux_port);
    }

    #[test]
    fn smbus_values_and_warnings() {
        let dir = if cfg!(windows) {
            "C:\\\\Orlum\\\\pawnio"
        } else {
            "/opt/orlum/pawnio"
        };
        let (cfg, warnings) = load_str(&format!(
            "[smbus]\nenabled = true\nallow_remap = true\npiix4_aux_port = true\nmodule_dirs = [\"{dir}\"]\n"
        ));
        #[cfg(windows)]
        assert!(warnings.is_empty(), "{warnings:?}");
        // Off Windows the one warning says SMBus is not available (add-macos-app D12).
        #[cfg(not(windows))]
        assert!(
            warnings.len() == 1
                && warnings
                    .iter()
                    .all(|w| w.code == platform::UNSUPPORTED_ON_THIS_SYSTEM),
            "{warnings:?}"
        );
        assert!(cfg.smbus.enabled);
        assert!(cfg.smbus.allow_remap);
        assert!(cfg.smbus.piix4_aux_port);
        assert_eq!(cfg.smbus.module_dirs.len(), 1);
        assert!(cfg.smbus.module_dirs[0].is_absolute());

        let (cfg, warnings) = load_str(
            "[smbus]\nenabled = \"yes\"\nallow_remap = 1\npiix4_aux_port = \"no\"\nmodule_dirs = [\"relative\"]\nbogus = 1\n",
        );
        assert_eq!(warnings.len(), 5, "{warnings:?}");
        assert_eq!(cfg.smbus, SmbusConfig::default());

        let (cfg, warnings) = load_str("smbus = 3\n");
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert_eq!(cfg.smbus, SmbusConfig::default());
    }
}

mod net_light_tests {
    use super::*;

    #[test]
    fn net_light_sections() {
        let (cfg, warnings) = load_str("");
        assert!(warnings.is_empty());
        for c in [&cfg.govee, &cfg.elgato, &cfg.nanoleaf] {
            assert_eq!(*c, NetLightConfig::default());
            assert!(!c.enabled && c.discovery);
        }
        let (cfg, warnings) = load_str(
            "[nanoleaf]\nenabled = true\ndiscovery = false\n[[nanoleaf.device]]\nhost = \"10.0.0.5\"\nname = \"Wall\"\ntoken = \"abc\"\n[govee]\nenabled = true\n[[govee.device]]\nhost = \"10.0.0.6\"\n",
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(cfg.nanoleaf.enabled && !cfg.nanoleaf.discovery);
        assert_eq!(cfg.nanoleaf.device[0].token.as_deref(), Some("abc"));
        assert_eq!(cfg.nanoleaf.device[0].name.as_deref(), Some("Wall"));
        assert_eq!(cfg.govee.device[0].host, "10.0.0.6");
        let (cfg, warnings) = load_str(
            "[elgato]\nenabled = 1\nbogus = 1\n[[elgato.device]]\nhost = \"\"\n[[elgato.device]]\nhost = \"h\"\ntoken = \"t\"\n",
        );
        assert_eq!(warnings.len(), 4, "{warnings:?}");
        assert!(!cfg.elgato.enabled);
        assert_eq!(cfg.elgato.device.len(), 1);
        assert_eq!(cfg.elgato.device[0].token, None);
    }

    #[test]
    fn lan_light_sections() {
        let (cfg, warnings) = load_str("");
        assert!(warnings.is_empty());
        assert_eq!(cfg.lan_lights, LightsConfig::default());
        let (cfg, warnings) = load_str(
            "[lifx]\nenabled = true\ndiscovery = false\n[[lifx.device]]\nhost = \"10.0.0.7\"\nname = \"Desk\"\n[twinkly]\nenabled = true\ntoken = \"x\"\n",
        );
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(cfg.lan_lights.lifx.enabled && !cfg.lan_lights.lifx.discovery);
        assert_eq!(cfg.lan_lights.lifx.device[0].name.as_deref(), Some("Desk"));
        assert!(cfg.lan_lights.twinkly.enabled);
        assert!(!cfg.lan_lights.wiz.enabled && !cfg.lan_lights.kasa.enabled);
    }
}

mod gigabyte_gpu_tests {
    use super::*;
    use orlum_drivers::gpu_i2c::gigabyte::{Layout, LayoutChoice};

    #[test]
    fn layout_overrides() {
        let (cfg, warnings) = load_str("");
        assert!(warnings.is_empty());
        assert!(cfg.gigabyte_gpu.layouts.is_empty());
        let (cfg, warnings) = load_str(
            "[gigabyte_gpu.layout]\n\"1458:4183\" = \"gaming\"\n\"1458:41CA\" = \"none\"\n",
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(
            cfg.gigabyte_gpu.layouts.get(&(0x1458, 0x4183)),
            Some(&LayoutChoice::Layout(Layout::Gaming))
        );
        assert_eq!(
            cfg.gigabyte_gpu.layouts.get(&(0x1458, 0x41ca)),
            Some(&LayoutChoice::Disabled)
        );
        // Bad keys, bad values and unknown keys warn and are ignored.
        let (cfg, warnings) = load_str(
            "[gigabyte_gpu]\nbogus = 1\n[gigabyte_gpu.layout]\n\"4183\" = \"gaming\"\n\"1458:4183\" = \"rainbow\"\n\"1458:4184\" = 3\n",
        );
        assert_eq!(warnings.len(), 4, "{warnings:?}");
        assert!(cfg.gigabyte_gpu.layouts.is_empty());
        assert!(
            warnings
                .iter()
                .any(|w| w.hint.as_deref().is_some_and(|h| h.contains("all_zones")))
        );
        let (_, warnings) = load_str("[gigabyte_gpu]\nlayout = \"gaming\"\n");
        assert_eq!(warnings.len(), 1, "{warnings:?}");
    }
}

mod rongyuan_tests {
    use super::*;

    #[test]
    fn swap_color_flag_parsing_and_warnings() {
        let (cfg, warnings) = load_str("");
        assert!(warnings.is_empty());
        assert!(cfg.rongyuan.swap_color_flag.is_empty());

        let (cfg, warnings) =
            load_str("[rongyuan]\nswap_color_flag = [\"3151:4015\", \" 3151:502D \"]\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(cfg.rongyuan.swaps_color_flag(0x3151, 0x4015));
        assert!(cfg.rongyuan.swaps_color_flag(0x3151, 0x502D));
        assert!(!cfg.rongyuan.swaps_color_flag(0x3151, 0x5030));

        // Bad entries and unknown keys warn and are ignored while valid entries stay.
        let (cfg, warnings) = load_str(
            "[rongyuan]\nbogus = 1\nswap_color_flag = [\"3151:4015\", \"bad\", \"3151:40\", 123]\n",
        );
        assert_eq!(warnings.len(), 4, "{warnings:?}");
        assert!(cfg.rongyuan.swaps_color_flag(0x3151, 0x4015));
        assert_eq!(cfg.rongyuan.swap_color_flag.len(), 1);

        let (cfg, warnings) = load_str("[rongyuan]\nswap_color_flag = \"3151:4015\"\n");
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(cfg.rongyuan.swap_color_flag.is_empty());

        let (cfg, warnings) = load_str("rongyuan = true\n");
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(cfg.rongyuan.swap_color_flag.is_empty());
    }
}

mod adlx_sensor_tests {
    use super::*;

    #[test]
    fn sensors_adlx_key() {
        let (cfg, warnings) = load_str("");
        assert!(warnings.is_empty());
        assert!(cfg.sensors.adlx);
        let (cfg, warnings) = load_str("[sensors]\nadlx = false\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(!cfg.sensors.adlx);
        let (cfg, warnings) = load_str("[sensors]\nadlx = \"no\"\n");
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(cfg.sensors.adlx);
    }
}

mod hue_tests {
    use super::*;

    #[test]
    fn hue_defaults_values_and_warnings() {
        let (cfg, warnings) = load_str("");
        assert!(warnings.is_empty());
        assert_eq!(cfg.hue, default_hue());
        assert!(!cfg.hue.enabled && cfg.hue.discovery && cfg.hue.bridges.is_empty());

        let (cfg, warnings) = load_str(
            "[hue]\nenabled = true\ndiscovery = false\n[[hue.bridge]]\nhost = \" 192.168.1.2 \"\n[[hue.bridge]]\nhost = \"hue.local\"\n",
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(cfg.hue.enabled && !cfg.hue.discovery);
        assert_eq!(
            cfg.hue.bridges,
            [
                HueBridgeConfig {
                    host: "192.168.1.2".to_owned()
                },
                HueBridgeConfig {
                    host: "hue.local".to_owned()
                },
            ]
        );

        // Wrong types warn and fall back; unknown keys warn. (`toml` tables are iterated in
        // key order, so the warnings are compared regardless of their order.)
        let (cfg, warnings) = load_str(
            "[hue]\nenabled = 1\ndiscovery = \"yes\"\nbogus = 1\n[[hue.bridge]]\nhost = \"\"\n[[hue.bridge]]\nhost = \"h\"\nname = \"Kitchen\"\n",
        );
        assert_eq!(warnings.len(), 5, "{warnings:?}");
        let mut codes: Vec<&str> = warnings.iter().map(|w| w.code.as_str()).collect();
        codes.sort_unstable();
        assert_eq!(
            codes,
            [
                "config_invalid",
                "config_invalid",
                "config_invalid",
                "config_unknown_key",
                "config_unknown_key",
            ]
        );
        let messages: Vec<String> = warnings.iter().map(|w| w.message.clone()).collect();
        for part in [
            "hue.enabled",
            "hue.discovery",
            "hue.bridge[0].host",
            "hue.bridge[1].name",
            "'hue.bogus'",
        ] {
            assert!(
                messages.iter().any(|m| m.contains(part)),
                "no warning mentions {part}: {messages:?}"
            );
        }
        assert_eq!(
            cfg.hue,
            HueConfig {
                bridges: vec![HueBridgeConfig {
                    host: "h".to_owned()
                }],
                ..default_hue()
            }
        );
        assert!(!cfg.hue.enabled && cfg.hue.discovery);

        // A section that is not a table, or a `bridge` that is not an array, keeps the defaults.
        let (cfg, warnings) = load_str("hue = true\n");
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert_eq!(cfg.hue, default_hue());
        let (cfg, warnings) = load_str("[hue]\nbridge = \"192.168.1.2\"\n");
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert_eq!(cfg.hue, default_hue());
    }
}
