// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Philips Hue bridge pairing: `hue.discover`, `hue.pair`, `hue.list` and `hue.forget`
//! (openspec change add-smbus-gpu-hue-devices, design D5).
//!
//! Pairing needs a press on the bridge's link button, so a user starts it (CLI or UI),
//! never a scan, and each `hue.pair` call is one attempt. The engine only picks the bridge
//! and calls the driver. Keys stay in the driver's key store: they never reach this module,
//! a result or the log.
//!
//! The four methods work in every mode (service, `run`, standalone) and need no elevation:
//! the daemon writes the key store, not the caller.

use std::time::Duration;

use orlum_core::{Error, Result};
use orlum_drivers::Stability;
use orlum_drivers::net::hue::{self, BridgeInfo, HueConfig, KeyStore};
use orlum_proto::types::{
    ClientInfo, HueBridge, HueBridgesResult, HueDiscoverParams, HueForgetResult, HuePairParams,
    HuePairResult, Warning, find_hue_bridge, hue_bridge_by_id, select_unpaired_hue_bridge,
};

use crate::engine::{Engine, HostMode};

/// Warning code of a `hue.pair` result whose bridge is paired but not driven yet.
const WARN_DISABLED: &str = "hue_disabled";
/// Warning code when the bridge that answered is not the one `bridge_id` named.
const WARN_MISMATCH: &str = "bridge_id_mismatch";

/// How long `hue.discover` looks for bridges when `timeout_ms` is not given, and its bounds.
const DISCOVER_DEFAULT: Duration = Duration::from_millis(3000);
const DISCOVER_MIN: Duration = Duration::from_millis(500);
const DISCOVER_MAX: Duration = Duration::from_secs(10);

/// The name Orlum is listed under in the Hue app's linked applications.
const CLIENT_NAME: &str = "Orlum";

/// What the engine needs from the Hue driver. The real implementation calls
/// `orlum_drivers::net::hue`; tests use a fake, so no test contacts a bridge.
pub trait HueBackend: Send + Sync {
    /// Bridges reachable for at most `timeout`: discovered ones, configured hosts and the
    /// bridges already in the key store.
    fn discover(&self, timeout: Duration) -> Result<Vec<BridgeInfo>>;
    /// One pairing attempt with the bridge at `host`.
    fn pair(&self, host: &str) -> Result<BridgeInfo>;
    /// Paired bridges, read from the key store.
    fn list(&self) -> Result<Vec<BridgeInfo>>;
    /// Remove the key of `bridge_id`. `true` when one was stored.
    fn forget(&self, bridge_id: &str) -> Result<bool>;
}

/// [`HueBackend`] backed by `orlum_drivers::net::hue`.
pub(crate) struct DriverHueBackend {
    cfg: HueConfig,
    store: KeyStore,
}

impl DriverHueBackend {
    pub(crate) fn new(cfg: HueConfig) -> Self {
        Self {
            store: KeyStore::new(cfg.store_dir.clone()),
            cfg,
        }
    }
}

impl HueBackend for DriverHueBackend {
    fn discover(&self, timeout: Duration) -> Result<Vec<BridgeInfo>> {
        hue::discover(&self.cfg, &self.store, timeout)
    }

    fn pair(&self, host: &str) -> Result<BridgeInfo> {
        hue::pair(&self.store, host, CLIENT_NAME)
    }

    fn list(&self) -> Result<Vec<BridgeInfo>> {
        self.store.list()
    }

    fn forget(&self, bridge_id: &str) -> Result<bool> {
        self.store.forget(bridge_id)
    }
}

/// Which bridge one `hue.pair` call addresses.
#[derive(Debug, Clone, PartialEq, Eq)]
struct PairTarget {
    /// The address to pair with.
    host: String,
    /// The id the caller named, to check against the bridge that answers.
    bridge_id: Option<String>,
}

/// A value that must not be blank.
fn required<'a>(value: &'a str, what: &str, hint: &str) -> Result<&'a str> {
    let value = value.trim();
    if value.is_empty() {
        Err(Error::invalid_params(format!("{what} cannot be empty")).with_hint(hint))
    } else {
        Ok(value)
    }
}

/// How to name a bridge to `hue.pair`.
const NAME_A_BRIDGE: &str = "Give the bridge's address (`--host <host>`), its id (`--bridge <id>`), or neither to pair the only bridge that is not paired yet.";

/// Resolve `hue.discover {timeout_ms}`: 3000 ms unless given, never under 500 or over 10000.
fn discover_timeout(timeout_ms: Option<u64>) -> Duration {
    Duration::from_millis(timeout_ms.unwrap_or(3000)).clamp(DISCOVER_MIN, DISCOVER_MAX)
}

/// Choose the bridge a `hue.pair` call addresses.
fn pair_target(
    backend: &dyn HueBackend,
    host: Option<&str>,
    bridge_id: Option<&str>,
) -> Result<PairTarget> {
    let host = host
        .map(|h| required(h, "host", NAME_A_BRIDGE))
        .transpose()?;
    let bridge_id = bridge_id
        .map(|id| required(id, "bridge_id", NAME_A_BRIDGE))
        .transpose()?;
    if let Some(host) = host {
        // The caller names the address: pair there and only check the id afterwards.
        return Ok(PairTarget {
            host: host.to_owned(),
            bridge_id: bridge_id.map(str::to_owned),
        });
    }
    // The caller names the bridge, or nothing: look where the bridges are. Selecting never
    // takes longer than the default discovery time.
    let bridges = wire(backend.discover(DISCOVER_DEFAULT)?);
    let bridge = match bridge_id {
        Some(id) => find_hue_bridge(&bridges, id)?,
        None => select_unpaired_hue_bridge(&bridges)?,
    };
    Ok(PairTarget {
        host: bridge.host.clone(),
        bridge_id: bridge_id.map(|_| bridge.bridge_id.clone()),
    })
}

/// Log a failed `hue.*` call and return its error as the driver gave it. A link button that
/// was not pressed yet is the normal answer while the user goes to the bridge, so only
/// other failures are warnings.
fn failed(method: &'static str, e: Error) -> Error {
    if e.reason() == Some(orlum_core::reason::LINK_BUTTON_NOT_PRESSED) {
        tracing::debug!(method, error = %e, "bridge refused the request");
    } else {
        tracing::warn!(method, error = %e, "Hue request failed");
    }
    e
}

/// One `hue.pair` call against `backend`: choose the bridge, make one attempt, and only
/// after a success call `paired` (the engine rescans there, so the bridge's lights open).
fn pair_once(
    backend: &dyn HueBackend,
    host: Option<&str>,
    bridge_id: Option<&str>,
    paired: impl FnOnce(&BridgeInfo),
) -> Result<(PairTarget, BridgeInfo)> {
    let target = pair_target(backend, host, bridge_id).map_err(|e| failed("hue.pair", e))?;
    let info = backend
        .pair(&target.host)
        .map_err(|e| failed("hue.pair", e))?;
    paired(&info);
    Ok((target, info))
}

/// One `hue.forget` call against `backend`. An unknown id is `not_found` / `no_bridge` and
/// `forgotten` does not run; it runs once a key was removed.
fn forget_once(
    backend: &dyn HueBackend,
    bridge_id: &str,
    forgotten: impl FnOnce(&HueForgetResult),
) -> Result<HueForgetResult> {
    let wanted = required(
        bridge_id,
        "bridge_id",
        "Give the bridge id shown by `orlum hue list`.",
    )
    .map_err(|e| failed("hue.forget", e))?;
    let paired = wire(backend.list().map_err(|e| failed("hue.forget", e))?);
    let Some(bridge) = hue_bridge_by_id(&paired, wanted) else {
        return Err(failed(
            "hue.forget",
            Error::not_found(format!("no Hue bridge with id '{wanted}' is paired"))
                .with_reason(orlum_core::reason::NO_BRIDGE)
                .with_hint("Run `orlum hue list` to see the paired bridges."),
        ));
    };
    let bridge_id = bridge.bridge_id.clone();
    let removed = backend
        .forget(&bridge_id)
        .map_err(|e| failed("hue.forget", e))?;
    let result = HueForgetResult { bridge_id, removed };
    if result.removed {
        forgotten(&result);
    }
    Ok(result)
}

/// Driver bridge records as the wire type (the same fields; there is no key to drop).
fn wire(bridges: Vec<BridgeInfo>) -> Vec<HueBridge> {
    bridges
        .into_iter()
        .map(|b| HueBridge {
            bridge_id: b.bridge_id,
            host: b.host,
            name: b.name,
            model: b.model,
            paired: b.paired,
        })
        .collect()
}

impl Engine {
    /// `hue.discover`.
    pub(crate) fn hue_discover(&self, p: HueDiscoverParams) -> Result<HueBridgesResult> {
        let bridges = self
            .hue
            .discover(discover_timeout(p.timeout_ms))
            .map_err(|e| failed("hue.discover", e))?;
        Ok(HueBridgesResult {
            bridges: wire(bridges),
        })
    }

    /// `hue.pair`: one attempt. A success is followed by the same rescan `devices.rescan`
    /// runs, so the bridge's lights open without a restart.
    pub(crate) fn hue_pair(&self, client: &ClientInfo, p: HuePairParams) -> Result<HuePairResult> {
        let (target, info) = pair_once(
            self.hue.as_ref(),
            p.host.as_deref(),
            p.bridge_id.as_deref(),
            |info| {
                tracing::info!(
                    client = %client.attribution(),
                    method = "hue.pair",
                    driver = hue::DRIVER,
                    bridge_id = %info.bridge_id,
                    host = %info.host,
                    "Hue bridge paired"
                );
                self.rescan();
            },
        )?;
        let mut warnings = Vec::new();
        if let Some(wanted) = target.bridge_id
            && !wanted.eq_ignore_ascii_case(&info.bridge_id)
        {
            warnings.push(Warning {
                code: WARN_MISMATCH.to_owned(),
                message: format!(
                    "the bridge at {} has id {}, not the requested {}; it was paired",
                    info.host, info.bridge_id, wanted
                ),
                hint: Some(format!(
                    "Run `orlum hue forget {}` if that pairing was not meant.",
                    info.bridge_id
                )),
            });
        }
        warnings.extend(self.hue_disabled_warning(&info.bridge_id));
        Ok(HuePairResult {
            bridge: HueBridge {
                bridge_id: info.bridge_id,
                host: info.host,
                name: info.name,
                model: info.model,
                paired: true,
            },
            warnings,
        })
    }

    /// `hue.list`: the paired bridges.
    pub(crate) fn hue_list(&self) -> Result<HueBridgesResult> {
        let bridges = self.hue.list().map_err(|e| failed("hue.list", e))?;
        Ok(HueBridgesResult {
            bridges: wire(bridges),
        })
    }

    /// `hue.forget`. A removed key is followed by a rescan, so the bridge's lights leave
    /// the device list without a restart.
    pub(crate) fn hue_forget(
        &self,
        client: &ClientInfo,
        bridge_id: &str,
    ) -> Result<HueForgetResult> {
        forget_once(self.hue.as_ref(), bridge_id, |result| {
            tracing::info!(
                client = %client.attribution(),
                method = "hue.forget",
                driver = hue::DRIVER,
                bridge_id = %result.bridge_id,
                "Hue bridge forgotten"
            );
            self.rescan();
        })
    }

    /// The `hue_disabled` warning of a `hue.pair` result while the paired bridge's lights
    /// would not be driven: `[hue]` is switched off, or the `hue` driver is not allowed in
    /// `[drivers]`. `None` when the bridge's lights are driven.
    fn hue_disabled_warning(&self, bridge_id: &str) -> Option<Warning> {
        let config = self.config();
        let gate = config.drivers.gate();
        let mut why = Vec::new();
        let mut fix = Vec::new();
        if !config.hue.enabled {
            why.push("`[hue]` is switched off".to_owned());
            fix.push("set `enabled = true` in `[hue]`".to_owned());
        }
        // `hue` is an experimental driver until it is confirmed on real hardware.
        if gate.disable.contains(hue::DRIVER) {
            why.push(format!(
                "`{}` is listed in `[drivers] disable`",
                hue::DRIVER
            ));
            fix.push(format!(
                "remove `\"{}\"` from `disable` under `[drivers]`",
                hue::DRIVER
            ));
        } else if !gate.allows_named(hue::DRIVER, Stability::Experimental) {
            why.push(format!(
                "the experimental `{}` driver is switched off in `[drivers]`",
                hue::DRIVER
            ));
            fix.push(format!(
                "add `\"{}\"` to `enable` under `[drivers]`",
                hue::DRIVER
            ));
        }
        if why.is_empty() {
            return None;
        }
        let again = match self.mode {
            HostMode::Standalone => "run the command again",
            HostMode::Service | HostMode::Run => "restart Orlum",
        };
        Some(Warning {
            code: WARN_DISABLED.to_owned(),
            message: format!(
                "Hue bridge {bridge_id} is paired, but its lights are not controlled yet: {}",
                why.join(" and ")
            ),
            hint: Some(format!(
                "In config.toml {}, then {again}.",
                fix.join(" and ")
            )),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicUsize};

    use orlum_core::{ErrorCode, Paths};
    use orlum_proto::RequestHandler;
    use orlum_proto::types::{
        ClientInfo, ClientKind, HueBridgesResult, HueDiscoverParams, HueForgetParams,
        HueListParams, HuePairParams, Request, Response,
    };

    use super::*;
    use crate::engine::EngineOptions;
    use crate::events::lock;

    const PAIRED: &str = "001788fffe000001";
    const NEW: &str = "001788fffe000002";
    const OTHER: &str = "001788fffe000003";
    const AT: &str = "192.168.1.2";
    const BT: &str = "192.168.1.3";
    const CT: &str = "192.168.1.4";
    /// `[hue]` on and the experimental driver allowed: a paired bridge is driven.
    const DRIVEN: &str = "[hue]\nenabled = true\n[drivers]\nenable = [\"hue\"]\n";

    fn info(id: &str, host: &str, paired: bool) -> BridgeInfo {
        BridgeInfo {
            bridge_id: id.to_owned(),
            host: host.to_owned(),
            name: Some(format!("Bridge at {host}")),
            model: Some("BSB002".to_owned()),
            paired,
        }
    }

    fn wire_of(bridges: &[BridgeInfo]) -> Vec<HueBridge> {
        wire(bridges.to_vec())
    }

    /// A fake key store and network. No test touches a real bridge.
    #[derive(Default)]
    struct Fake {
        /// What discovery answers.
        found: Mutex<Vec<BridgeInfo>>,
        /// What the key store holds.
        store: Mutex<Vec<BridgeInfo>>,
        /// The error the next `pair` call answers with.
        refusal: Mutex<Option<Error>>,
        /// Hosts `pair` was asked for, in order.
        pair_hosts: Mutex<Vec<String>>,
        /// The timeout of every discovery, in order.
        discovers: Mutex<Vec<Duration>>,
        /// Ids `forget` was asked for, in order.
        forgotten: Mutex<Vec<String>>,
        /// Whether `forget` reports that a key was removed.
        removes: AtomicBool,
    }

    impl Fake {
        fn new(found: &[(&str, &str, bool)], store: &[(&str, &str)]) -> Arc<Self> {
            Arc::new(Self {
                found: Mutex::new(
                    found
                        .iter()
                        .map(|(id, host, paired)| info(id, host, *paired))
                        .collect(),
                ),
                store: Mutex::new(
                    store
                        .iter()
                        .map(|(id, host)| info(id, host, true))
                        .collect(),
                ),
                removes: AtomicBool::new(true),
                ..Self::default()
            })
        }

        fn refuse(&self, e: Error) {
            *lock(&self.refusal) = Some(e);
        }

        fn pair_hosts(&self) -> Vec<String> {
            lock(&self.pair_hosts).clone()
        }

        fn discovers(&self) -> Vec<Duration> {
            lock(&self.discovers).clone()
        }

        fn forgotten(&self) -> Vec<String> {
            lock(&self.forgotten).clone()
        }
    }

    impl HueBackend for Fake {
        fn discover(&self, timeout: Duration) -> Result<Vec<BridgeInfo>> {
            lock(&self.discovers).push(timeout);
            let mut bridges = lock(&self.store).clone();
            bridges.extend(lock(&self.found).clone());
            Ok(bridges)
        }

        fn pair(&self, host: &str) -> Result<BridgeInfo> {
            lock(&self.pair_hosts).push(host.to_owned());
            if let Some(e) = lock(&self.refusal).take() {
                return Err(e);
            }
            // The bridge the test put at that address, paired and stored from now on.
            let paired = {
                let mut found = lock(&self.found);
                let bridge = found
                    .iter_mut()
                    .find(|b| b.host == host)
                    .expect("the test puts a bridge at that address");
                bridge.paired = true;
                bridge.clone()
            };
            let mut store = lock(&self.store);
            if !store.iter().any(|b| b.bridge_id == paired.bridge_id) {
                store.push(paired.clone());
            }
            Ok(paired)
        }

        fn list(&self) -> Result<Vec<BridgeInfo>> {
            Ok(lock(&self.store).clone())
        }

        fn forget(&self, bridge_id: &str) -> Result<bool> {
            lock(&self.forgotten).push(bridge_id.to_owned());
            if !self.removes.load(std::sync::atomic::Ordering::SeqCst) {
                return Ok(false);
            }
            lock(&self.store).retain(|b| b.bridge_id != bridge_id);
            Ok(true)
        }
    }

    /// An engine over a named test instance, which sees virtual buses only: nothing is
    /// scanned, opened or written.
    fn test_engine(mode: HostMode, config: &str, backend: Arc<Fake>) -> Arc<Engine> {
        let (config, warnings) = crate::config::load_str(config);
        assert!(warnings.is_empty(), "{warnings:?}");
        Engine::new(EngineOptions {
            mode,
            paths: Paths::from_root("hue-test"),
            instance: Some("hue-test".to_owned()),
            virtual_override: false,
            daemon_version: "test".to_owned(),
            config,
            config_warnings: Vec::new(),
            effect_provider: None,
            persistence: None,
            hue_backend: Some(backend),
        })
    }

    fn handle(engine: &Engine, request: Request) -> Result<Response> {
        engine.handle(
            &ClientInfo {
                name: "test".to_owned(),
                kind: ClientKind::Cli,
                connection: 0,
            },
            request,
        )
    }

    fn pair(host: Option<&str>, bridge_id: Option<&str>) -> Request {
        Request::HuePair(HuePairParams {
            host: host.map(str::to_owned),
            bridge_id: bridge_id.map(str::to_owned),
        })
    }

    fn paired(response: Result<Response>) -> HuePairResult {
        match response.expect("the call succeeds") {
            Response::HuePair(result) => result,
            other => panic!("unexpected response: {other:?}"),
        }
    }

    fn bridges(response: Result<Response>) -> HueBridgesResult {
        match response.expect("the call succeeds") {
            Response::HueBridges(result) => result,
            other => panic!("unexpected response: {other:?}"),
        }
    }

    fn codes(result: &HuePairResult) -> Vec<&str> {
        result.warnings.iter().map(|w| w.code.as_str()).collect()
    }

    /// The error of a refused call as `(code, reason, message, hint)`.
    fn shape(e: &Error) -> (ErrorCode, Option<&str>, &str, Option<&str>) {
        (e.code(), e.reason(), e.message(), e.hint())
    }

    #[test]
    fn pair_without_a_target_pairs_the_only_unpaired_bridge() {
        let fake = Fake::new(&[(PAIRED, AT, true), (NEW, BT, false)], &[(PAIRED, AT)]);
        let engine = test_engine(HostMode::Standalone, "", Arc::clone(&fake));
        assert!(engine.capabilities().iter().any(|c| c == "hue"));

        let result = paired(handle(&engine, pair(None, None)));
        assert_eq!(result.bridge, wire_of(&[info(NEW, BT, true)])[0]);
        assert_eq!(fake.pair_hosts(), [BT]);
        assert_eq!(fake.discovers(), [DISCOVER_DEFAULT]);
        // `[hue]` is off and the driver is gated: say what is missing before the lights are driven.
        let warning = &result.warnings;
        assert_eq!(codes(&result), ["hue_disabled"]);
        assert_eq!(warning.len(), 1);
        let hint = warning[0].hint.as_deref().expect("a hint");
        assert!(hint.contains("`enabled = true` in `[hue]`"), "{hint}");
        assert!(
            hint.contains("\"hue\"` to `enable` under `[drivers]`"),
            "{hint}"
        );
        assert!(hint.ends_with("run the command again."), "{hint}");

        // The bridge is paired now, so the same call has nothing left to pair.
        let err = handle(&engine, pair(None, None)).expect_err("already paired");
        assert_eq!(shape(&err).0, ErrorCode::NotFound);
        assert_eq!(shape(&err).1, Some(orlum_core::reason::NO_BRIDGE));
        assert_eq!(fake.pair_hosts(), [BT]);
    }

    #[test]
    fn pair_without_a_target_finds_no_bridge() {
        // Nothing on the network, and a network where every bridge is paired already.
        let cases: [&[(&str, &str, bool)]; 2] = [&[], &[(PAIRED, AT, true)]];
        for found in cases {
            let fake = Fake::new(found, &[(PAIRED, AT)]);
            let engine = test_engine(HostMode::Standalone, "", Arc::clone(&fake));
            let err = handle(&engine, pair(None, None)).expect_err("nothing to pair");
            assert_eq!(shape(&err).0, ErrorCode::NotFound);
            assert_eq!(shape(&err).1, Some(orlum_core::reason::NO_BRIDGE));
            assert!(err.hint().is_some());
            // No bridge was chosen, so no pairing was attempted.
            assert!(fake.pair_hosts().is_empty());
            assert_eq!(fake.discovers(), [DISCOVER_DEFAULT]);
        }
    }

    #[test]
    fn pair_without_a_target_refuses_to_guess_between_bridges() {
        let fake = Fake::new(
            &[(PAIRED, AT, true), (NEW, BT, false), (OTHER, CT, false)],
            &[],
        );
        let engine = test_engine(HostMode::Standalone, "", Arc::clone(&fake));
        let err = handle(&engine, pair(None, None)).expect_err("ambiguous");
        let (code, reason, message, hint) = shape(&err);
        assert_eq!(code, ErrorCode::InvalidParams);
        assert_eq!(reason, Some(orlum_core::reason::AMBIGUOUS_BRIDGE));
        assert!(message.contains('2'), "{message}");
        // The hint lists the hosts to choose from, and only the unpaired ones.
        let hint = hint.expect("a hint");
        assert!(hint.contains(BT) && hint.contains(CT), "{hint}");
        assert!(!hint.contains(AT), "{hint}");
        assert!(fake.pair_hosts().is_empty());
    }

    #[test]
    fn pair_passes_the_link_button_refusal_through_unchanged() {
        let fake = Fake::new(&[(NEW, BT, false)], &[]);
        let engine = test_engine(HostMode::Standalone, DRIVEN, Arc::clone(&fake));
        let refusal = || {
            Error::permission_denied("the link button was not pressed")
                .with_reason(orlum_core::reason::LINK_BUTTON_NOT_PRESSED)
                .with_hint("Press the link button on the bridge.")
        };
        let probe = refusal();
        let want = shape(&probe);
        fake.refuse(refusal());

        // With an address no discovery runs: the call is exactly one attempt.
        let err = handle(&engine, pair(Some(BT), None)).expect_err("refused");
        assert_eq!(shape(&err), want);
        assert_eq!(fake.pair_hosts(), [BT]);
        assert!(fake.discovers().is_empty());

        // One call is one attempt: the engine never retries on its own. The next call is a
        // new request, which now succeeds.
        let result = paired(handle(&engine, pair(Some(BT), None)));
        assert!(result.bridge.paired);
        assert_eq!(fake.pair_hosts(), [BT, BT]);
        assert!(
            result.warnings.is_empty(),
            "the bridge is driven: nothing to warn about"
        );

        // Any other driver error passes through the same way, with no reason added.
        let not_built = Error::unsupported("the Hue driver is not built yet");
        let want = shape(&not_built);
        fake.refuse(Error::unsupported("the Hue driver is not built yet"));
        let err = handle(&engine, pair(Some(BT), None)).expect_err("not built");
        assert_eq!(shape(&err), want);
    }

    #[test]
    fn pair_by_bridge_id_uses_the_address_the_bridge_has_now() {
        let fake = Fake::new(&[(NEW, CT, false)], &[(PAIRED, AT)]);
        let engine = test_engine(HostMode::Standalone, DRIVEN, Arc::clone(&fake));

        // Ids match whatever case the caller copied them in.
        let result = paired(handle(&engine, pair(None, Some(&NEW.to_uppercase()))));
        assert_eq!(result.bridge, wire_of(&[info(NEW, CT, true)])[0]);
        assert_eq!(fake.pair_hosts(), [CT]);
        assert_eq!(fake.discovers(), [DISCOVER_DEFAULT]);
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);

        let err = handle(&engine, pair(None, Some("ffffffffffffffff"))).expect_err("unknown");
        assert_eq!(shape(&err).0, ErrorCode::NotFound);
        assert_eq!(shape(&err).1, Some(orlum_core::reason::NO_BRIDGE));
        assert_eq!(fake.pair_hosts(), [CT]);

        // A blank value is a bad parameter, not "no bridge named".
        for request in [
            pair(Some("  "), None),
            pair(None, Some("")),
            pair(None, Some("\t")),
        ] {
            let err = handle(&engine, request).expect_err("blank");
            assert_eq!(shape(&err).0, ErrorCode::InvalidParams);
        }
        assert_eq!(fake.pair_hosts(), [CT]);
    }

    #[test]
    fn pair_checks_the_bridge_id_when_the_address_is_given() {
        let fake = Fake::new(&[(NEW, CT, false)], &[]);
        let engine = test_engine(HostMode::Standalone, DRIVEN, Arc::clone(&fake));

        // The bridge at that address is another one: it was paired, and the result says so.
        let result = paired(handle(&engine, pair(Some(CT), Some(OTHER))));
        assert_eq!(codes(&result), ["bridge_id_mismatch"]);
        assert!(result.warnings[0].message.contains(OTHER));
        assert_eq!(fake.pair_hosts(), [CT]);
        assert!(fake.discovers().is_empty(), "the address was given");

        // The same id in another case is no mismatch.
        let fake = Fake::new(&[(NEW, CT, false)], &[]);
        let engine = test_engine(HostMode::Standalone, DRIVEN, Arc::clone(&fake));
        let result = paired(handle(
            &engine,
            pair(Some(" 192.168.1.4 "), Some(&NEW.to_uppercase())),
        ));
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
        assert_eq!(fake.pair_hosts(), [CT]);
    }

    #[test]
    fn pair_warning_names_what_still_blocks_the_lights() {
        // `[hue]` on, but the experimental driver is still gated off.
        let fake = Fake::new(&[(NEW, CT, false)], &[]);
        let engine = test_engine(
            HostMode::Service,
            "[hue]\nenabled = true",
            Arc::clone(&fake),
        );
        let result = paired(handle(&engine, pair(None, Some(NEW))));
        assert_eq!(codes(&result), ["hue_disabled"]);
        let hint = result.warnings[0].hint.as_deref().expect("a hint");
        assert!(hint.contains("`enable` under `[drivers]`"), "{hint}");
        assert!(!hint.contains("`[hue]`"), "{hint}");
        assert!(hint.ends_with("restart Orlum."), "{hint}");

        // `disable` wins over `enable`.
        let fake = Fake::new(&[(NEW, CT, false)], &[]);
        let config = "[hue]\nenabled = true\n[drivers]\nenable = [\"hue\"]\ndisable = [\"hue\"]\n";
        let engine = test_engine(HostMode::Run, config, Arc::clone(&fake));
        let result = paired(handle(&engine, pair(None, Some(NEW))));
        assert_eq!(codes(&result), ["hue_disabled"]);
        let hint = result.warnings[0].hint.as_deref().expect("a hint");
        assert!(hint.contains("`disable` under `[drivers]`"), "{hint}");
        assert!(!hint.contains("`enable` under `[drivers]`"), "{hint}");

        // `experimental = true` allows every experimental driver; only `[hue]` is missing.
        let fake = Fake::new(&[(NEW, CT, false)], &[]);
        let engine = test_engine(
            HostMode::Run,
            "[drivers]\nexperimental = true\n",
            Arc::clone(&fake),
        );
        let result = paired(handle(&engine, pair(None, Some(NEW))));
        assert_eq!(codes(&result), ["hue_disabled"]);
        let hint = result.warnings[0].hint.as_deref().expect("a hint");
        assert!(hint.contains("`enabled = true` in `[hue]`"), "{hint}");
        assert!(!hint.contains("`[drivers]`"), "{hint}");
    }

    #[test]
    fn discover_list_and_forget() {
        let fake = Fake::new(&[(NEW, BT, false)], &[(PAIRED, AT)]);
        let engine = test_engine(HostMode::Standalone, DRIVEN, Arc::clone(&fake));

        // `timeout_ms` defaults to 3000 and is clamped to 500..=10000.
        for (given, wanted) in [
            (None, 3000),
            (Some(1), 500),
            (Some(500), 500),
            (Some(4321), 4321),
            (Some(10_000), 10_000),
            (Some(999_999), 10_000),
        ] {
            let result = bridges(handle(
                &engine,
                Request::HueDiscover(HueDiscoverParams { timeout_ms: given }),
            ));
            assert_eq!(
                result.bridges,
                wire_of(&[info(PAIRED, AT, true), info(NEW, BT, false)]),
                "timeout_ms {given:?}"
            );
            assert_eq!(
                fake.discovers().last(),
                Some(&Duration::from_millis(wanted))
            );
        }
        // An unknown `timeout_ms` type never reaches the engine: the params do not decode.
        let (_, err) = orlum_proto::rpc::decode_request(
            br#"{"jsonrpc":"2.0","id":1,"method":"hue.discover","params":{"timeout_ms":-5}}"#,
        )
        .expect_err("a negative timeout is not a u64");
        assert_eq!(err.code(), ErrorCode::InvalidParams);

        let result = bridges(handle(&engine, Request::HueList(HueListParams::default())));
        assert_eq!(result.bridges, wire_of(&[info(PAIRED, AT, true)]));

        let forget = |id: &str| {
            handle(
                &engine,
                Request::HueForget(HueForgetParams {
                    bridge_id: id.to_owned(),
                }),
            )
        };
        // An unknown id is `no_bridge`; nothing is removed.
        let err = forget(OTHER).expect_err("not paired");
        assert_eq!(shape(&err).0, ErrorCode::NotFound);
        assert_eq!(shape(&err).1, Some(orlum_core::reason::NO_BRIDGE));
        assert!(shape(&err).3.is_some_and(|h| h.contains("hue list")));
        let err = forget(" ").expect_err("blank");
        assert_eq!(shape(&err).0, ErrorCode::InvalidParams);
        assert!(fake.forgotten().is_empty());

        // A known id is removed under its stored (lowercase) spelling.
        let Response::HueForget(result) =
            forget(&format!(" {} ", PAIRED.to_uppercase())).expect("forgotten")
        else {
            panic!("unexpected response")
        };
        assert_eq!(
            result,
            HueForgetResult {
                bridge_id: PAIRED.to_owned(),
                removed: true
            }
        );
        assert_eq!(fake.forgotten(), [PAIRED]);
        let result = bridges(handle(&engine, Request::HueList(HueListParams::default())));
        assert!(result.bridges.is_empty());
    }

    #[test]
    fn only_a_real_change_is_followed_by_a_rescan() {
        use std::sync::atomic::Ordering::SeqCst;

        let fake = Fake::new(&[(NEW, BT, false)], &[(PAIRED, AT)]);
        let rescans = AtomicUsize::new(0);
        let after_pair = |_: &BridgeInfo| {
            rescans.fetch_add(1, SeqCst);
        };
        let after_forget = |_: &HueForgetResult| {
            rescans.fetch_add(1, SeqCst);
        };
        let count = || rescans.load(SeqCst);

        // A refused attempt changes nothing: no rescan.
        fake.refuse(
            Error::permission_denied("the link button was not pressed")
                .with_reason(orlum_core::reason::LINK_BUTTON_NOT_PRESSED),
        );
        assert!(pair_once(fake.as_ref(), Some(BT), None, after_pair).is_err());
        // A bridge that cannot be chosen changes nothing either.
        assert!(pair_once(fake.as_ref(), None, Some("ffffffffffffffff"), after_pair).is_err());
        assert_eq!(count(), 0);

        // A pairing does.
        let (_, info) = pair_once(fake.as_ref(), Some(BT), None, after_pair).expect("paired");
        assert_eq!(info.bridge_id, NEW);
        assert_eq!(count(), 1);

        // Forgetting an unknown bridge does not; a removed key does.
        assert!(forget_once(fake.as_ref(), OTHER, after_forget).is_err());
        assert_eq!(count(), 1);
        forget_once(fake.as_ref(), PAIRED, after_forget).expect("forgotten");
        assert_eq!(count(), 2);

        // A store that no longer holds the key between `list` and `forget` changes nothing.
        fake.removes.store(false, SeqCst);
        let result = forget_once(fake.as_ref(), NEW, after_forget).expect("answered");
        assert!(!result.removed);
        assert_eq!(count(), 2);
    }
}
