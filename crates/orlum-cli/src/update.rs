// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `orlum update [--check]` (openspec change windows-installer): newer versions from the
//! project's GitHub releases. The app runs this command too, so there is one implementation.
//! No daemon, no device access.
//!
//! The installer is downloaded over HTTPS, compared with the SHA-256 GitHub publishes for it,
//! and handed to Windows Installer, which asks for permission before it changes anything.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use clap::Args;
use orlum_core::version::PKG_VERSION;
use orlum_core::{Error, Result};
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::output::Output;

/// `https://github.com/<owner>/<name>`, from `Cargo.toml`.
const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
/// Larger downloads are refused. The installer is about 75 MB.
const MAX_INSTALLER_BYTES: u64 = 500 * 1024 * 1024;

#[derive(Debug, Args)]
pub(crate) struct UpdateArgs {
    /// Only say whether there is a newer version; download and install nothing.
    #[arg(long)]
    pub check: bool,
}

/// The parts of a GitHub release this command uses.
#[derive(Debug, Clone, Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Debug, Clone, Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
    /// `sha256:<64 hex digits>`, computed by GitHub at upload.
    #[serde(default)]
    digest: Option<String>,
}

/// A release newer than the running version, with its installer.
#[derive(Debug, PartialEq, Eq)]
struct Update {
    version: Version,
    page: String,
    file_name: String,
    url: String,
    size: u64,
    sha256: Option<String>,
}

#[derive(Debug, Serialize)]
struct Report<'a> {
    current: &'a str,
    /// The newer version, or `null` when this one is the latest.
    latest: Option<String>,
    /// Release notes of the newer version.
    url: Option<&'a str>,
    /// Windows Installer was started; it replaces Orlum once the person agrees.
    installer_started: bool,
}

pub(crate) fn run(args: &UpdateArgs, out: Output) -> Result<()> {
    let current = Version::parse(PKG_VERSION)
        .map_err(|e| Error::internal("the version of this build is not valid").with_source(e))?;
    let update = newest(&fetch_releases(&api_url())?, &current);
    let Some(update) = update else {
        let report = Report {
            current: PKG_VERSION,
            latest: None,
            url: None,
            installer_started: false,
        };
        out.emit(&report, &[], || {
            println!("Orlum {PKG_VERSION} is the latest version.");
        });
        return Ok(());
    };

    if !args.check {
        out.note(&format!(
            "Downloading Orlum {} ({} MB)...",
            update.version,
            update.size / 1_000_000
        ));
        let installer = download(&update, &std::env::temp_dir().join("orlum-update"))?;
        start_installer(&installer)?;
    }
    let report = Report {
        current: PKG_VERSION,
        latest: Some(update.version.to_string()),
        url: Some(&update.page),
        installer_started: !args.check,
    };
    out.emit(&report, &[], || {
        if args.check {
            println!(
                "Orlum {} is available (you have {PKG_VERSION}).",
                update.version
            );
            println!("What is new: {}", update.page);
            println!("Install it with `orlum update`.");
        } else {
            println!(
                "Windows is installing Orlum {}. Agree when it asks for permission.",
                update.version
            );
        }
    });
    Ok(())
}

/// The release list of the project. Debug builds can point it at a test server.
fn api_url() -> String {
    #[cfg(debug_assertions)]
    if let Ok(url) = std::env::var("ORLUM_UPDATE_API") {
        return url;
    }
    let slug = REPOSITORY.trim_start_matches("https://github.com/");
    format!("https://api.github.com/repos/{slug}/releases?per_page=30")
}

/// The newest release above `current` that has an installer. Test versions (`0.2.0-alpha.1`)
/// are offered only to people who already run one.
fn newest(releases: &[Release], current: &Version) -> Option<Update> {
    releases
        .iter()
        .filter(|r| !r.draft)
        .filter_map(|r| {
            let version = Version::parse(r.tag_name.strip_prefix('v')?).ok()?;
            let test_version = r.prerelease || !version.pre.is_empty();
            if version <= *current || (test_version && current.pre.is_empty()) {
                return None;
            }
            let file_name = format!("Orlum-{version}-x64.msi");
            let asset = r.assets.iter().find(|a| a.name == file_name)?;
            Some(Update {
                version,
                page: r.html_url.clone(),
                file_name,
                url: asset.browser_download_url.clone(),
                size: asset.size,
                sha256: asset
                    .digest
                    .as_deref()
                    .and_then(|d| d.strip_prefix("sha256:"))
                    .map(str::to_ascii_lowercase),
            })
        })
        .max_by(|a, b| a.version.cmp(&b.version))
}

fn agent(url: &str, timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        // GitHub wants a name; nothing about the PC or the version is sent.
        .user_agent("orlum")
        // Plain HTTP only for the test server on this PC.
        .https_only(!(cfg!(debug_assertions) && url.starts_with("http://127.0.0.1:")))
        .build()
        .into()
}

fn fetch_releases(url: &str) -> Result<Vec<Release>> {
    agent(url, Duration::from_secs(20))
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| network_error("cannot ask GitHub for the latest version", e))?
        .body_mut()
        .read_json()
        .map_err(|e| network_error("cannot read GitHub's answer", e))
}

fn network_error(what: &str, err: ureq::Error) -> Error {
    match err {
        ureq::Error::StatusCode(403 | 429) => {
            Error::rate_limited("GitHub gets too many requests from this network")
                .with_hint("Try again in an hour.")
        }
        e => Error::internal(what).with_source(e).with_hint(format!(
            "Check the internet connection, or download it from {REPOSITORY}/releases."
        )),
    }
}

/// Download the installer into `dir` and return its path, once its SHA-256 is right.
fn download(update: &Update, dir: &Path) -> Result<PathBuf> {
    let Some(expected) = update.sha256.as_deref() else {
        return Err(Error::internal(
            "GitHub gives no checksum for this installer, so it is not used",
        )
        .with_hint(format!("Download it yourself from {}.", update.page)));
    };
    // Leftovers of an earlier update. One that is still in use stays.
    drop(std::fs::remove_dir_all(dir));
    let file_error =
        |e| Error::internal(format!("cannot write to {}", dir.display())).with_source(e);
    std::fs::create_dir_all(dir).map_err(file_error)?;
    let path = dir.join(&update.file_name);

    let mut response = agent(&update.url, Duration::from_mins(15))
        .get(&update.url)
        .call()
        .map_err(|e| network_error("cannot download the installer", e))?;
    let mut body = response
        .body_mut()
        .with_config()
        .limit(MAX_INSTALLER_BYTES)
        .reader();
    let mut file = std::fs::File::create(&path).map_err(file_error)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0_u8; 64 * 1024];
    loop {
        let n = body
            .read(&mut buf)
            .map_err(|e| Error::internal("the download stopped halfway").with_source(e))?;
        let Some(chunk) = buf.get(..n).filter(|c| !c.is_empty()) else {
            break;
        };
        hasher.update(chunk);
        file.write_all(chunk).map_err(file_error)?;
    }
    file.flush().map_err(file_error)?;
    drop(file);

    let actual: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if actual != expected {
        drop(std::fs::remove_file(&path));
        return Err(Error::internal(
            "the downloaded installer does not match its checksum, so it was deleted",
        )
        .with_hint("Try again. If it keeps happening, please report it."));
    }
    Ok(path)
}

/// Hand the installer to Windows Installer and return at once: it has to replace this program.
fn start_installer(installer: &Path) -> Result<()> {
    let system = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    std::process::Command::new(Path::new(&system).join(r"System32\msiexec.exe"))
        .arg("/i")
        .arg(installer)
        .args(["/passive", "/norestart"])
        .spawn()
        .map(|_| ())
        .map_err(|e| {
            Error::internal("cannot start Windows Installer")
                .with_source(e)
                .with_hint(format!("Open {} yourself.", installer.display()))
        })
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;

    use super::*;

    fn release(tag: &str, prerelease: bool) -> Release {
        let version = tag.trim_start_matches('v');
        Release {
            tag_name: tag.into(),
            html_url: format!("https://example.test/{tag}"),
            draft: false,
            prerelease,
            assets: vec![Asset {
                name: format!("Orlum-{version}-x64.msi"),
                browser_download_url: format!("https://example.test/{tag}.msi"),
                size: 5,
                digest: Some("sha256:ABCD".into()),
            }],
        }
    }

    fn newest_tag(releases: &[Release], current: &str) -> Option<String> {
        newest(releases, &Version::parse(current).unwrap()).map(|u| u.version.to_string())
    }

    #[test]
    fn picks_the_highest_version_not_the_first() {
        let r = [
            release("v0.2.0", false),
            release("v0.10.0", false),
            release("v0.9.1", false),
        ];
        assert_eq!(newest_tag(&r, "0.1.0").as_deref(), Some("0.10.0"));
        assert_eq!(newest_tag(&r, "0.10.0"), None);
        assert_eq!(newest_tag(&r, "1.0.0"), None);
    }

    #[test]
    fn test_versions_go_only_to_people_who_run_one() {
        let r = [release("v0.2.0-alpha.2", true), release("v0.1.0", false)];
        assert_eq!(newest_tag(&r, "0.1.0"), None);
        assert_eq!(
            newest_tag(&r, "0.1.0-alpha.1").as_deref(),
            Some("0.2.0-alpha.2")
        );
        // The finished version follows its test versions.
        assert_eq!(
            newest_tag(&[release("v0.1.0", false)], "0.1.0-alpha.1").as_deref(),
            Some("0.1.0")
        );
        // Marked as a test version on GitHub, although its number does not say so.
        assert_eq!(newest_tag(&[release("v0.3.0", true)], "0.1.0"), None);
    }

    #[test]
    fn skips_drafts_other_tags_and_releases_without_an_installer() {
        let mut draft = release("v0.5.0", false);
        draft.draft = true;
        let mut bare = release("v0.4.0", false);
        bare.assets.clear();
        let r = [
            draft,
            bare,
            release("nightly", false),
            release("v0.3.0", false),
        ];
        assert_eq!(newest_tag(&r, "0.1.0").as_deref(), Some("0.3.0"));
    }

    /// A server that answers every request with `body`, and its address. Other programs may
    /// look at a new local port too, so one connection is not enough.
    fn serve(body: &'static [u8]) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for mut s in listener.incoming().flatten() {
                std::thread::spawn(move || {
                    let mut request = Vec::new();
                    let mut byte = [0_u8; 1];
                    while !request.ends_with(b"\r\n\r\n") && matches!(s.read(&mut byte), Ok(1)) {
                        request.push(byte[0]);
                    }
                    let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len());
                    drop(s.write_all(&[head.as_bytes(), body].concat()));
                    // Let the client close first: Windows may reset a connection closed early.
                    drop(s.read_to_end(&mut request));
                });
            }
        });
        url
    }

    fn update(url: String, sha256: Option<&str>) -> Update {
        Update {
            version: Version::new(0, 2, 0),
            page: String::new(),
            file_name: "Orlum-0.2.0-x64.msi".into(),
            url,
            size: 5,
            sha256: sha256.map(Into::into),
        }
    }

    #[test]
    fn keeps_a_download_only_when_its_checksum_is_right() {
        const HELLO: &str = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
        let dir = std::env::temp_dir().join(format!("orlum-update-test-{}", std::process::id()));

        let path = download(&update(serve(b"hello"), Some(HELLO)), &dir).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"hello");

        let err = download(&update(serve(b"hallo"), Some(HELLO)), &dir).unwrap_err();
        assert!(err.message().contains("checksum"), "{err}");
        assert!(!path.exists());

        // Without a checksum nothing is even downloaded.
        let err = download(&update("http://127.0.0.1:1/".into(), None), &dir).unwrap_err();
        assert!(err.message().contains("no checksum"), "{err}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reads_githubs_answer() {
        let url = serve(
            br#"[{"tag_name":"v9.0.0","html_url":"https://example.test/r","draft":false,"prerelease":false,"name":"x",
                "assets":[{"name":"Orlum-9.0.0-x64.msi","browser_download_url":"https://example.test/m","size":7,"digest":"sha256:AB"}]}]"#,
        );
        let found = newest(&fetch_releases(&url).unwrap(), &Version::new(0, 1, 0)).unwrap();
        assert_eq!(found.version, Version::new(9, 0, 0));
        assert_eq!(found.sha256.as_deref(), Some("ab"));
        assert_eq!(found.size, 7);
    }

    #[test]
    fn asks_the_projects_own_releases() {
        assert_eq!(
            api_url(),
            "https://api.github.com/repos/spa5k/orlum/releases?per_page=30"
        );
    }
}
