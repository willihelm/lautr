//! Updates from the GitHub releases of this project, as in our other apps: look for one now and then, show the
//! engineer what is new, install it when they say so.
//!
//! The release workflow (`.github/workflows/release.yml`) puts a `latest.json` next to the programs. It names the
//! version and, for each platform, the program and its signature. Nothing is installed that was not signed with our
//! key, and the signature also covers the file name: so an old version or the one for another system does not pass
//! as the new one.
//!
//! The program replaces its own file and starts again with the same options. The one before stays beside it.

use crate::autostart;
use anyhow::{Context, Result, bail, ensure};
use base64::Engine;
use minisign_verify::{PublicKey, Signature};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::Duration;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const LATEST: &str = "https://github.com/willihelm/lautr/releases/latest/download/latest.json";
/// Another place to look, to try it out. It also has to be signed with our key. The only way for a debug build.
const ELSEWHERE: &str = "LAUTR_UPDATES";
/// The public half. The private one is the secret TAURI_SIGNING_PRIVATE_KEY of the repository.
const KEY: &str = match option_env!("LAUTR_TEST_KEY") {
    Some(k) => k, // tools/try-update.ts
    None => OUR_KEY,
};
const OUR_KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDkxOEE4MjA4MzBFQjlBMzUKUldRMW11c3dDSUtLa2MvSVA5M0xFNUorRjBDY3ViVTJrK2xVLytOQ05aL3dJV2dheU10M2o2WTkK";
const TOO_LARGE: u64 = 200 * 1024 * 1024;

/// None: there are no releases for this system.
fn platform() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => Some("macos-arm64"),
        ("windows", "x86_64") => Some("windows-x64"),
        _ => None,
    }
}
/// As the release workflow names the programs.
fn file_name(version: &str, platform: &str) -> String {
    let end = if platform.starts_with("windows") { ".exe" } else { "" };
    format!("lautr_{version}_{platform}{end}")
}

#[derive(Debug, Clone, Deserialize)]
struct Latest {
    version: String,
    #[serde(default)]
    notes: String,
    /// All versions up to this one. Missing in releases up to 0.4.0.
    #[serde(default)]
    changelog: Vec<Change>,
    platforms: HashMap<String, Download>,
}
#[derive(Debug, Clone, Deserialize)]
struct Download {
    url: String,
    signature: String,
}

/// What is new in one version.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Change {
    version: String,
    /// Like 2026-12-30, may be empty.
    #[serde(default)]
    date: String,
    /// The release notes, in Markdown.
    #[serde(default)]
    notes: String,
}

/// A newer version than the one that is running.
#[derive(Debug, Clone, Serialize)]
pub struct Update {
    pub version: String,
    /// Everything since the running version, also of versions that were skipped. Newest first.
    pub changes: Vec<Change>,
    #[serde(skip)]
    url: String,
    #[serde(skip)]
    signature: String,
}

pub struct Updates {
    /// None: this program is not updated.
    from: Option<String>,
    program: Option<PathBuf>,
    found: Mutex<Option<Update>>,
    installing: tokio::sync::Mutex<()>,
}

impl Updates {
    pub fn new() -> Self {
        let elsewhere = std::env::var(ELSEWHERE).ok();
        // A debug build is a file of cargo and always older than its code.
        let from = elsewhere.or_else(|| (!cfg!(debug_assertions)).then(|| LATEST.into())).filter(|_| platform().is_some());
        Self { from, program: std::env::current_exe().ok(), found: Mutex::default(), installing: tokio::sync::Mutex::default() }
    }
    pub fn possible(&self) -> bool {
        self.from.is_some()
    }
    pub fn found(&self) -> Option<Update> {
        self.found.lock().unwrap().clone()
    }

    pub async fn check(&self) -> Result<Option<Update>> {
        let from = self.from.clone().context("this program is not updated")?;
        let text = tokio::task::spawn_blocking(move || fetch(&from, Duration::from_secs(20))).await??;
        let update = newer(serde_json::from_slice(&text).context("latest.json")?, VERSION, platform())?;
        let mut found = self.found.lock().unwrap();
        if let Some(u) = &update
            && found.as_ref().is_none_or(|f| f.version != u.version)
        {
            tracing::info!("version {} is available, see the engineer view", u.version);
        }
        found.clone_from(&update);
        Ok(update)
    }

    /// Asks again and again. Without internet that is nothing to talk about.
    pub async fn keep_looking(&self) {
        while self.possible() {
            let ok = self.check().await.inspect_err(|e| tracing::debug!("could not look for an update: {e:#}")).is_ok();
            tokio::time::sleep(Duration::from_secs(if ok { 6 * 3600 } else { 600 })).await;
        }
    }

    /// Puts the version the engineer has seen in place of this program. It runs after a restart.
    pub async fn install(&self, version: &str) -> Result<()> {
        let _one_at_a_time = self.installing.try_lock().context("an update is being installed already")?;
        let u = self.found().filter(|u| u.version == version).context("this version is not on offer any more")?;
        let program = self.program.clone().context("where is this program?")?;
        tracing::info!("loading version {version}");
        tokio::task::spawn_blocking(move || {
            let new = fetch(&u.url, Duration::from_secs(600))?;
            check_signature(&new, &u.signature, KEY, &file_name(&u.version, platform().context("unknown system")?))?;
            replace(&program, &new, |p| says_version(p, &u.version))?;
            #[cfg(target_os = "macos")]
            sign_app(&program);
            Ok::<_, anyhow::Error>(())
        })
        .await??;
        tracing::info!("version {version} is installed, starting again");
        Ok(())
    }
}

pub fn fetch(url: &str, time: Duration) -> Result<Vec<u8>> {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(time)).user_agent("lautr").build().into();
    let mut r = agent.get(url).call().with_context(|| url.to_string())?;
    Ok(r.body_mut().with_config().limit(TOO_LARGE).read_to_vec()?)
}

/// Only plain versions like 1.2.3: what is tried out before (1.2.3-beta.1) is not for everybody.
fn parts(v: &str) -> Option<[u32; 3]> {
    let v: Vec<u32> = v.split('.').map(|n| n.parse().ok()).collect::<Option<_>>()?;
    v.try_into().ok()
}

fn newer(l: Latest, current: &str, platform: Option<&str>) -> Result<Option<Update>> {
    let new = parts(&l.version).with_context(|| format!("not a version: {}", l.version))?;
    let current = parts(current);
    if current.is_some_and(|c| new <= c) {
        return Ok(None);
    }
    let Some(d) = platform.and_then(|p| l.platforms.get(p)).cloned() else { return Ok(None) };
    let mut changes = l.changelog;
    changes.retain(|c| parts(&c.version).is_some_and(|v| v <= new && current.is_none_or(|now| v > now)));
    if changes.is_empty() {
        changes.push(Change { version: l.version.clone(), date: String::new(), notes: l.notes });
    }
    Ok(Some(Update { version: l.version, changes, url: d.url, signature: d.signature }))
}

/// Key and signature are base64 around the files of minisign, as the signer of Tauri writes them.
fn check_signature(data: &[u8], signature: &str, key: &str, file: &str) -> Result<()> {
    let text = |s: &str| -> Result<String> { Ok(String::from_utf8(base64::engine::general_purpose::STANDARD.decode(s.trim())?)?) };
    let key = PublicKey::decode(&text(key)?).context("the key")?;
    let signature = Signature::decode(&text(signature)?).context("the signature")?;
    key.verify(data, &signature, false).context("the signature does not fit")?;
    // Signed as well, so it can be trusted from here on.
    let signed = signature.trusted_comment().split('\t').find_map(|p| p.strip_prefix("file:")).unwrap_or_default();
    ensure!(signed == file, "signed as {signed}, expected {file}");
    Ok(())
}

/// The signature of an app on a Mac covers all of its files. With another program inside it counts as damaged and could not
/// be opened again, so it gets a new one ("ad hoc", like the one from tools/mac-app.ts). The mark of a download goes as
/// well: the user has allowed this app, and we have checked where the new program comes from.
/// The version before goes to the resources, among the programs it would have to fit the signature, too.
#[cfg(target_os = "macos")]
fn sign_app(program: &Path) {
    let Some(app) = program.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")) else { return };
    if let Some(name) = program.file_name() {
        let old = beside(Path::new(name), ".old");
        let _ = std::fs::rename(program.with_file_name(&old), app.join("Contents/Resources").join(&old));
    }
    let run = |cmd: &str, args: &[&str]| Command::new(cmd).args(args).arg(app).output();
    match run("/usr/bin/codesign", &["--force", "--sign", "-"]) {
        Ok(o) if o.status.success() => {}
        Ok(o) => tracing::warn!("could not sign the app: {}", String::from_utf8_lossy(&o.stderr).trim()),
        Err(e) => tracing::warn!("could not sign the app: {e}"),
    }
    let _ = run("/usr/bin/xattr", &["-dr", "com.apple.quarantine"]);
}

/// Does it start on this computer at all?
fn says_version(program: &Path, version: &str) -> Result<()> {
    let out = Command::new(program).arg("--version").output().context("the new version does not start")?;
    let text = String::from_utf8_lossy(&out.stdout);
    ensure!(out.status.success() && text.trim().ends_with(&format!(" {version}")), "the new version does not start: {}, {}", out.status, text.trim());
    Ok(())
}

fn beside(program: &Path, end: &str) -> PathBuf {
    let mut p = OsString::from(program);
    p.push(end);
    p.into()
}

/// Renames instead of overwriting: Windows does not allow that for a running program, and macOS would kill it.
fn replace(program: &Path, new: &[u8], works: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    // Behind a link the program itself is meant. Windows would only make the path harder to use.
    let program = if cfg!(unix) { std::fs::canonicalize(program)? } else { program.to_path_buf() };
    let fresh = beside(&program, if cfg!(windows) { ".new.exe" } else { ".new" });
    let put = || -> Result<()> {
        let mut f = std::fs::File::create(&fresh).with_context(|| format!("cannot write {}", fresh.display()))?;
        f.write_all(new)?;
        #[cfg(unix)]
        f.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
        f.sync_all()?;
        drop(f); // it cannot be started while it is open
        works(&fresh)
    };
    let old = put().and_then(|()| free_name(&program)).and_then(|old| {
        std::fs::rename(&program, &old).context("cannot move the old version aside")?;
        Ok(old)
    });
    let old = old.inspect_err(|_| drop(std::fs::remove_file(&fresh)))?;
    if let Err(e) = std::fs::rename(&fresh, &program) {
        std::fs::rename(&old, &program).context("the program is gone, its old version is beside it")?;
        let _ = std::fs::remove_file(&fresh);
        bail!("cannot put the new version in its place: {e}");
    }
    Ok(())
}

/// Only the last version is kept. On Windows one that has been updated still waits for its successor (see `restart`),
/// and its file cannot go yet.
fn free_name(program: &Path) -> Result<PathBuf> {
    let names = (1..100).map(|n| beside(program, &if n == 1 { ".old".into() } else { format!(".old{n}") }));
    let mut free = None;
    for p in names {
        let gone = !p.exists() || std::fs::remove_file(&p).is_ok();
        if gone && free.is_none() {
            free = Some(p);
        }
    }
    free.context("too many old versions beside the program")
}

/// The same program with the same options, now the new version. Everything of the old one has ended before.
/// Without the PIN: it would be set once more and throw all engineers out.
pub fn restart(demo: bool) -> Result<()> {
    let mut next = Command::new(std::env::current_exe()?);
    next.args(autostart::options(std::env::args_os().skip(1)));
    if demo {
        next.arg("--demo");
    }
    // The same process: the terminal, or whatever has started us, does not notice.
    #[cfg(unix)]
    return Err(std::os::unix::process::CommandExt::exec(&mut next).into());
    // There is no such thing on Windows, and the window closes with the program it was opened for. So this one waits.
    #[cfg(not(unix))]
    std::process::exit(next.status()?.code().unwrap_or(1));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn latest(version: &str) -> Latest {
        let d = Download { url: "https://x/y".into(), signature: "s".into() };
        Latest { version: version.into(), notes: "### New".into(), changelog: vec![], platforms: [("macos-arm64".to_string(), d)].into() }
    }

    #[test]
    fn only_a_newer_version_for_this_system() {
        let get = |v: &str, now: &str, p| newer(latest(v), now, p).unwrap().map(|u| u.version);
        let mac = Some("macos-arm64");
        assert_eq!(get("0.10.0", "0.9.9", mac).as_deref(), Some("0.10.0"), "numbers, not letters");
        assert_eq!(get("0.2.0", "0.2.0", mac), None);
        assert_eq!(get("0.1.9", "0.2.0", mac), None);
        assert_eq!(get("0.3.0", "0.2.0", Some("windows-x64")), None, "no program for it in this release");
        assert_eq!(get("0.3.0", "0.2.0", None), None);
        assert!(newer(latest("0.3.0-beta.1"), "0.2.0", mac).is_err());
    }

    #[test]
    fn what_is_new_since_the_running_version() {
        let all = ["0.10.0", "0.9.0", "0.8.0", "0.7.0"];
        let changelog = |v: &[&str]| v.iter().map(|v| Change { version: v.to_string(), date: String::new(), notes: String::new() }).collect();
        let get = |v: &[&str], now: &str| {
            let u = newer(Latest { changelog: changelog(v), ..latest("0.10.0") }, now, Some("macos-arm64")).unwrap().unwrap();
            u.changes.into_iter().map(|c| c.version).collect::<Vec<_>>()
        };
        assert_eq!(get(&all, "0.9.0"), ["0.10.0"]);
        assert_eq!(get(&all, "0.7.0"), ["0.10.0", "0.9.0", "0.8.0"], "skipped ones as well");
        assert_eq!(get(&[], "0.7.0"), ["0.10.0"], "a release without the list still has its notes");
    }

    // Signed with a key that was made for this test and thrown away.
    const TEST_KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDQxQjg3NEIyMERDMzhEQjEKUldTeGpjTU5zblM0UWV2QzM1Uy9sdG9uRlhJSEdXS1REM2h5VEhrT0kwektjOTd0MVBWejhhbUMK";
    const TEST_SIGNATURE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVTeGpjTU5zblM0UWJrYnpxVlpZU01sY09CRVZLb0Q1MWVCbERiS1hRSDkzMThNQ1pxdW5qeTZkS3dWckw3V2VYTTdNbUNvL2Z2TzJPRkdvenNQNDVPZDNWSEdtbXhyOVE4PQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4NTc5NjY2CWZpbGU6bHYxLW1vbi1yZWNhbGxfMC4yLjBfbWFjb3MtYXJtNjQKbmNYd1pTbUwwdEFPRTB2cm9SWXJHSEtkOFNqekVDYlFqeHVuS3FDVm96RVRsMnpoVWxFbWhmT2pISlRMYlcrTFFkZUdhSUxWQjgybjJNd0ZpWWZ5Q2c9PQo=";
    const TEST_FILE: &str = "lv1-mon-recall_0.2.0_macos-arm64";

    #[test]
    fn only_what_we_have_signed() {
        let data = b"a new version\n";
        check_signature(data, TEST_SIGNATURE, TEST_KEY, TEST_FILE).unwrap();
        assert!(check_signature(b"another version\n", TEST_SIGNATURE, TEST_KEY, TEST_FILE).is_err());
        assert!(check_signature(data, TEST_SIGNATURE, KEY, TEST_FILE).is_err(), "somebody else's key");
        assert!(check_signature(data, TEST_SIGNATURE, TEST_KEY, "lv1-mon-recall_0.3.0_macos-arm64").is_err(), "an old one as the new one");
        assert!(check_signature(data, "", TEST_KEY, TEST_FILE).is_err());
    }

    #[test]
    fn our_key_can_be_read() {
        let text = base64::engine::general_purpose::STANDARD.decode(OUR_KEY).unwrap();
        PublicKey::decode(&String::from_utf8(text).unwrap()).unwrap();
    }

    #[test]
    fn the_file_is_replaced_only_if_the_new_one_works() {
        let dir = std::env::temp_dir().join(format!("lautr-{:x}", rand::random::<u64>()));
        std::fs::create_dir(&dir).unwrap();
        let program = dir.join("lautr");
        let read = |end: &str| std::fs::read_to_string(beside(&program, end)).unwrap_or_default();
        std::fs::write(&program, "one").unwrap();

        assert!(replace(&program, b"broken", |_| bail!("no")).is_err());
        assert_eq!((read("").as_str(), read(".old").as_str()), ("one", ""));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "nothing left behind");

        replace(&program, b"two", |_| Ok(())).unwrap();
        assert_eq!((read("").as_str(), read(".old").as_str()), ("two", "one"));
        replace(&program, b"three", |_| Ok(())).unwrap();
        assert_eq!((read("").as_str(), read(".old").as_str()), ("three", "two"));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
