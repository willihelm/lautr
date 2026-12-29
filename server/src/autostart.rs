//! Starts this program when its user logs in to the computer, with the options it is running with now.
//! macOS: a launch agent. Windows: an entry in the "Run" key of the registry. Both belong to the user, no
//! administrator is needed. Switching it on or off does not touch the server that is running.

use anyhow::Result;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

pub struct Autostart {
    /// The program and its options.
    command: Vec<String>,
    /// There is no window that would show the messages on a Mac.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    log: PathBuf,
}

impl Autostart {
    /// None where we do not know how.
    /// `window`: this program has a window, which stays out of the way then.
    pub fn new(data_dir: &Path, window: bool) -> Option<Self> {
        if !cfg!(any(target_os = "macos", windows)) {
            return None;
        }
        let exe = std::env::current_exe().ok()?.to_string_lossy().into_owned();
        let mut command: Vec<String> = [exe].into_iter().chain(options(std::env::args_os().skip(1))).collect();
        if window {
            command.push(BACKGROUND.into());
        }
        Some(Self { command, log: std::path::absolute(data_dir).ok()?.join("server.log") })
    }
    /// Only if exactly this program is started with exactly these options: switching on again renews an old entry.
    pub fn is_on(&self) -> bool {
        system::is_on(self)
    }
    pub fn set(&self, on: bool) -> Result<()> {
        if on { system::on(self) } else { system::off() }
    }
    /// The program had another name before. Its entry would start the old version as well, and only one of the two gets
    /// the port. So this one takes its place, and the old entry goes only when the new one is there.
    pub fn replace_old_name(&self) {
        // A build to try something out must not become the program that starts with the computer.
        if cfg!(debug_assertions) {
            return;
        }
        match system::replace_old_name(self) {
            Ok(true) => tracing::info!("starts with the computer under its new name now"),
            Ok(false) => {}
            Err(e) => tracing::warn!("the old version still starts with the computer: {e:#}"),
        }
    }
}

const BACKGROUND: &str = "--background";

/// Without the PIN: it would be readable, and set again with every start. Without what only counts for this one start:
/// the pretend desk can be switched in the window, and `--background` is for the login. The folder has to be complete,
/// because the program is started from somewhere else then.
pub fn options(args: impl Iterator<Item = OsString>) -> Vec<String> {
    let full = |p: &str| std::path::absolute(p).map_or(p.to_string(), |p| p.to_string_lossy().into_owned());
    let mut args = args.map(|a| a.to_string_lossy().into_owned());
    let mut v = vec![];
    while let Some(a) = args.next() {
        if a == "--admin-pin" {
            args.next();
        } else if a == "--data-dir" {
            v.push(a);
            v.extend(args.next().map(|p| full(&p)));
        } else if let Some(p) = a.strip_prefix("--data-dir=") {
            v.push(format!("--data-dir={}", full(p)));
        } else if a != "--demo" && a != BACKGROUND && !a.starts_with("--admin-pin=") {
            v.push(a);
        }
    }
    v
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn plist(a: &Autostart) -> String {
    let xml = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let command: String = a.command.iter().map(|c| format!("\t\t<string>{}</string>\n", xml(c))).collect();
    let log = xml(&a.log.to_string_lossy());
    // "Interactive": macOS slows down everything else in the background.
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key>
	<string>lautr</string>
	<key>ProgramArguments</key>
	<array>
{command}	</array>
	<key>RunAtLoad</key>
	<true/>
	<key>ProcessType</key>
	<string>Interactive</string>
	<key>StandardOutPath</key>
	<string>{log}</string>
	<key>StandardErrorPath</key>
	<string>{log}</string>
</dict>
</plist>
"#
    )
}

/// One command line, as Windows programs take it apart again.
#[cfg_attr(not(windows), allow(dead_code))]
fn command_line(command: &[String]) -> String {
    let quoted = command.iter().map(|c| {
        let mut s = String::from('"');
        let mut slashes = 0;
        for ch in c.chars() {
            if ch == '"' {
                s.push_str(&"\\".repeat(slashes + 1)); // backslashes count double in front of a quote
            }
            slashes = if ch == '\\' { slashes + 1 } else { 0 };
            s.push(ch);
        }
        s + &"\\".repeat(slashes) + "\""
    });
    quoted.collect::<Vec<_>>().join(" ")
}

#[cfg(target_os = "macos")]
mod system {
    use super::*;
    use anyhow::Context;

    pub const FILE: &str = "lautr.plist";
    pub const OLD_FILE: &str = "monrecall.plist";

    fn folder() -> Option<PathBuf> {
        Some(directories::BaseDirs::new()?.home_dir().join("Library/LaunchAgents"))
    }
    fn file() -> Option<PathBuf> {
        Some(folder()?.join(FILE))
    }
    pub fn replace_old_name(a: &Autostart) -> Result<bool> {
        replace_in(&folder().context("no home folder")?, a)
    }
    pub fn replace_in(folder: &Path, a: &Autostart) -> Result<bool> {
        let (old, new) = (folder.join(OLD_FILE), folder.join(FILE));
        if !old.exists() {
            return Ok(false);
        }
        if !new.exists() {
            std::fs::write(new, plist(a))?;
        }
        std::fs::remove_file(old)?;
        Ok(true)
    }
    pub fn is_on(a: &Autostart) -> bool {
        file().and_then(|f| std::fs::read_to_string(f).ok()).is_some_and(|s| s == plist(a))
    }
    pub fn on(a: &Autostart) -> Result<()> {
        let f = file().context("no home folder")?;
        std::fs::create_dir_all(f.parent().context("no folder")?)?;
        Ok(std::fs::write(f, plist(a))?)
    }
    pub fn off() -> Result<()> {
        match std::fs::remove_file(file().context("no home folder")?) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }
}

#[cfg(windows)]
mod system {
    use super::*;
    use winreg::{RegKey, enums::HKEY_CURRENT_USER};

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const NAME: &str = "lautr";
    const OLD_NAME: &str = "MonRecall";

    pub fn replace_old_name(a: &Autostart) -> Result<bool> {
        let (run, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(RUN)?;
        if run.get_raw_value(OLD_NAME).is_err() {
            return Ok(false);
        }
        if run.get_raw_value(NAME).is_err() {
            on(a)?;
        }
        run.delete_value(OLD_NAME)?;
        Ok(true)
    }

    pub fn is_on(a: &Autostart) -> bool {
        let run = RegKey::predef(HKEY_CURRENT_USER).open_subkey(RUN);
        run.and_then(|k| k.get_value::<String, _>(NAME)).is_ok_and(|s| s == command_line(&a.command))
    }
    pub fn on(a: &Autostart) -> Result<()> {
        let line = command_line(&a.command);
        anyhow::ensure!(line.encode_utf16().count() <= 260, "Windows only starts commands of up to 260 characters: move the program to a shorter path");
        let (run, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(RUN)?;
        Ok(run.set_value(NAME, &line)?)
    }
    pub fn off() -> Result<()> {
        let (run, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(RUN)?;
        match run.delete_value(NAME) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod system {
    use super::*;

    pub fn is_on(_: &Autostart) -> bool {
        false
    }
    pub fn replace_old_name(_: &Autostart) -> Result<bool> {
        Ok(false)
    }
    pub fn on(_: &Autostart) -> Result<()> {
        anyhow::bail!("not available on this system")
    }
    pub fn off() -> Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts(a: &[&str]) -> Vec<String> {
        options(a.iter().map(OsString::from))
    }

    #[test]
    fn the_pin_is_never_stored() {
        assert_eq!(opts(&["--port", "80", "--admin-pin", "1234", "--no-mdns"]), ["--port", "80", "--no-mdns"]);
        assert_eq!(opts(&["--admin-pin=1234", "--name=mix"]), ["--name=mix"]);
    }

    #[test]
    fn what_counts_for_one_start_only() {
        assert_eq!(opts(&["--demo", "--window", "--background"]), ["--window"]);
    }

    #[test]
    fn the_folder_is_complete() {
        let full = std::env::current_dir().unwrap().join("data").to_string_lossy().into_owned();
        assert_eq!(opts(&["--data-dir", "data"]), ["--data-dir".to_string(), full.clone()]);
        assert_eq!(opts(&["--data-dir=data"]), [format!("--data-dir={full}")]);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn takes_the_place_of_the_old_name() {
        let dir = std::env::temp_dir().join(format!("lautr-{:x}", rand::random::<u64>()));
        std::fs::create_dir(&dir).unwrap();
        let (old, new) = (dir.join(system::OLD_FILE), dir.join(system::FILE));
        let a = Autostart { command: vec!["/lautr".into()], log: "/log".into() };
        assert!(!system::replace_in(&dir, &a).unwrap());
        assert!(!new.exists(), "it was off and stays off");
        std::fs::write(&old, "old").unwrap();
        assert!(system::replace_in(&dir, &a).unwrap());
        assert!(!old.exists() && std::fs::read_to_string(&new).unwrap() == plist(&a));
        // Both: the new one is as somebody has set it.
        std::fs::write(&old, "old").unwrap();
        std::fs::write(&new, "mine").unwrap();
        assert!(system::replace_in(&dir, &a).unwrap());
        assert!(!old.exists() && std::fs::read_to_string(&new).unwrap() == "mine");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn special_characters_survive() {
        let a = Autostart { command: vec!["/Band & Co/<mon>".into()], log: "/a&b.log".into() };
        let p = plist(&a);
        assert!(p.contains("<string>/Band &amp; Co/&lt;mon&gt;</string>") && p.contains("<string>/a&amp;b.log</string>"));
        let line = |c: &[&str]| command_line(&c.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(line(&[r"C:\lautr\m.exe", "--data-dir", r"D:\my data\"]), r#""C:\lautr\m.exe" "--data-dir" "D:\my data\\""#);
        assert_eq!(line(&[r#"a\"b"#]), r#""a\\\"b""#);
    }
}
