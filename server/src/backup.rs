//! Copies of the database in a folder the engineer chose, usually one that Google Drive, iCloud or Dropbox uploads.
//!
//! The database itself must not live there: its newest changes are in a second file (WAL), and a sync program would
//! upload the two independently. So there is one finished file for each day, written beside it and then renamed.
//! It holds people, mixes and settings, but nothing that opens a door: no devices, no PIN.
//!
//! Only a file this server wrote itself is ever written again. Otherwise a new computer with an empty database would
//! replace the copy of the one that broke this morning.
//!
//! Such a folder can hang for minutes (no internet, stick pulled out), so everything there happens in a thread
//! nobody has to wait for.

use crate::app::App;
use crate::config::Config;
use crate::db::{self, Db};
use anyhow::{Context, anyhow};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const SETTING: &str = "backup";
/// Not more often than this, in seconds.
const PAUSE: i64 = 3600;
const KEEP_DAYS: usize = 30;
const PATIENCE: Duration = Duration::from_secs(45);
const OUR_FOLDER: &str = "Mon Mix Backup";

/// Something went wrong, with the name of a text in the web app.
#[derive(Debug)]
pub struct Trouble(pub &'static str, pub anyhow::Error);
type R<T> = Result<T, Trouble>;
impl<E: Into<anyhow::Error>> From<E> for Trouble {
    fn from(e: E) -> Self {
        Trouble("backup", e.into())
    }
}
fn no_folder(p: &Path) -> Trouble {
    Trouble("backup_folder", anyhow!("no such folder: {}", p.display()))
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct State {
    /// None: no backups.
    folder: Option<PathBuf>,
    /// The last file, the only one that may be written again.
    file: Option<String>,
    at: i64,
    /// What was in it, see `Db::print`.
    print: u64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum When {
    /// If something has changed and the last one is old enough.
    Due,
    /// If something has changed.
    Changed,
    Now,
    /// Now, and in a file of its own.
    Apart,
}

#[derive(Debug, Serialize)]
pub struct Info {
    folder: Option<PathBuf>,
    /// 0: never.
    at: i64,
    error: Option<&'static str>,
}
#[derive(Debug, Serialize)]
pub struct Copy {
    pub file: String,
    pub at: i64,
}

pub struct Backups {
    /// On this computer, for unfinished files.
    dir: PathBuf,
    /// The pretend desk has a database of its own, and copies of its own.
    kind: &'static str,
    state: Mutex<State>,
    error: Mutex<Option<&'static str>>,
    /// One backup or restore at a time.
    work: tokio::sync::Mutex<()>,
    /// Held by the thread that is busy in the folder, even when nobody waits for it any more.
    busy: Arc<tokio::sync::Mutex<()>>,
}

/// Deleted when it is not needed any more.
struct Tmp(PathBuf);
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

impl Backups {
    pub fn new(db: &Db, dir: &Path, demo: bool) -> anyhow::Result<Self> {
        let state = db.setting(SETTING)?.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        Ok(Self { dir: dir.into(), kind: if demo { "demo" } else { "mixes" }, state: Mutex::new(state), error: Mutex::default(), work: Default::default(), busy: Default::default() })
    }
    fn state(&self) -> State {
        self.state.lock().unwrap().clone()
    }
    fn set_state(&self, db: &Db, s: State) -> anyhow::Result<()> {
        db.set_setting(SETTING, &serde_json::to_string(&s)?)?;
        *self.state.lock().unwrap() = s;
        Ok(())
    }
    pub fn info(&self) -> Info {
        let s = self.state();
        Info { folder: s.folder, at: s.at, error: *self.error.lock().unwrap() }
    }
    fn tmp(&self) -> Tmp {
        Tmp(self.dir.join(format!("{}-{}.tmp", self.kind, crate::api::new_token())))
    }

    async fn aside<T: Send + 'static>(&self, f: impl FnOnce() -> R<T> + Send + 'static) -> R<T> {
        let busy = self.busy.clone();
        let work = async move {
            let mine = busy.lock_owned().await;
            let (tx, rx) = tokio::sync::oneshot::channel();
            // Not spawn_blocking: the runtime would wait for it when the server stops.
            std::thread::spawn(move || {
                let r = f();
                drop(mine);
                let _ = tx.send(r);
            });
            rx.await
        };
        match tokio::time::timeout(PATIENCE, work).await {
            Ok(r) => r?,
            Err(_) => Err(Trouble("backup_slow", anyhow!("the backup folder does not answer"))),
        }
    }

    /// "mixes-2026-12-29.db" and "mixes-2026-12-29-2.db" are from this day. None: not one of our names.
    fn day<'a>(&self, file: &'a str) -> Option<&'a str> {
        let s = file.strip_prefix(self.kind)?.strip_prefix('-')?.strip_suffix(".db")?;
        let (day, more) = s.split_at_checked(10)?;
        let date = day.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() });
        let number = more.is_empty() || more.strip_prefix('-').is_some_and(|n| n.parse::<u32>().is_ok());
        (date && number).then_some(day)
    }
    /// The newest first. Also those a sync program has renamed, like "mixes-2026-12-29 (1).db".
    fn copies(&self, folder: &Path) -> R<Vec<Copy>> {
        let mut v = vec![];
        for e in std::fs::read_dir(folder).map_err(|_| no_folder(folder))? {
            let e = e?;
            let Ok(file) = e.file_name().into_string() else { continue };
            if file.strip_prefix(self.kind).is_some_and(|f| f.starts_with('-')) && file.ends_with(".db") {
                let at = e.metadata()?.modified()?.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
                v.push(Copy { file, at });
            }
        }
        v.sort_by(|a, b| (b.at, &b.file).cmp(&(a.at, &a.file)));
        Ok(v)
    }

    /// None: nothing has changed.
    fn write(&self, db: &Db, s: &State, when: When) -> R<Option<State>> {
        let folder = s.folder.as_deref().context("no backup folder")?;
        // Never created here: without the stick or the drive it would become an ordinary folder that nobody uploads.
        if !folder.is_dir() {
            return Err(no_folder(folder));
        }
        let there = s.file.as_ref().is_some_and(|f| folder.join(f).exists());
        if matches!(when, When::Due | When::Changed) && there && db.print()? == s.print {
            return Ok(None);
        }
        let tmp = self.tmp();
        let print = db.copy_to(&tmp.0)?;
        let today = db.today()?;
        let file = match &s.file {
            Some(f) if when != When::Apart && self.day(f) == Some(&today) => f.clone(),
            _ => {
                let names = (1..).map(|n| if n == 1 { format!("{}-{today}.db", self.kind) } else { format!("{}-{today}-{n}.db", self.kind) });
                names.into_iter().find(|n| !folder.join(n).exists()).unwrap()
            }
        };
        let unfinished = Tmp(folder.join(format!(".{file}.tmp")));
        std::fs::copy(&tmp.0, &unfinished.0)?;
        std::fs::OpenOptions::new().write(true).open(&unfinished.0)?.sync_all()?;
        std::fs::rename(&unfinished.0, folder.join(&file))?;
        if let Err(Trouble(_, e)) = self.forget_old(folder) {
            tracing::warn!("could not delete old backups: {e:#}");
        }
        Ok(Some(State { folder: s.folder.clone(), file: Some(file), at: db::now(), print }))
    }
    fn forget_old(&self, folder: &Path) -> R<()> {
        let all = self.copies(folder)?;
        let days: BTreeSet<&str> = all.iter().filter_map(|c| self.day(&c.file)).collect();
        let Some(oldest) = days.iter().rev().nth(KEEP_DAYS - 1) else { return Ok(()) };
        for c in all.iter().filter(|c| self.day(&c.file).is_some_and(|d| d < *oldest)) {
            std::fs::remove_file(folder.join(&c.file))?;
        }
        Ok(())
    }
}

impl App {
    /// Writes a copy, if it is time for one.
    pub async fn back_up(self: &Arc<Self>, when: When) -> R<()> {
        let _one_at_a_time = self.backups.work.lock().await;
        self.write_backup(self.backups.state(), when).await
    }
    async fn write_backup(self: &Arc<Self>, s: State, when: When) -> R<()> {
        let b = &self.backups;
        if s.folder.is_none() || when == When::Due && (0..PAUSE).contains(&(db::now() - s.at)) {
            return Ok(());
        }
        let app = self.clone();
        let r = b.aside(move || app.backups.write(&app.db, &s, when)).await;
        let r = r.and_then(|new| Ok(new.map_or(Ok(()), |s| b.set_state(&self.db, s))?));
        let error = r.as_ref().err().map(|t| t.0);
        let before = std::mem::replace(&mut *b.error.lock().unwrap(), error);
        if let Err(Trouble(_, e)) = &r
            && before != error
        {
            tracing::warn!("no backup: {e:#}");
        }
        r
    }
    pub async fn keep_backing_up(self: Arc<Self>) {
        loop {
            tokio::time::sleep(Duration::from_secs(60)).await;
            let _ = self.back_up(When::Due).await; // the engineer view shows what is wrong
        }
    }

    /// Only taken if a first copy arrives there. Empty: no more backups, the files stay.
    pub async fn set_backup_folder(self: &Arc<Self>, wanted: &str) -> R<()> {
        let _one_at_a_time = self.backups.work.lock().await;
        let Some(folder) = path(wanted) else {
            self.backups.set_state(&self.db, State::default())?;
            *self.backups.error.lock().unwrap() = None;
            return Ok(());
        };
        let f = folder.clone();
        let made = self.backups.aside(move || {
            // Only the last part may be new, anything else is a typing mistake.
            if !f.is_absolute() || !f.is_dir() && std::fs::create_dir(&f).is_err() { Err(no_folder(&f)) } else { Ok(()) }
        });
        made.await?;
        let error = *self.backups.error.lock().unwrap();
        let r = self.write_backup(State { folder: Some(folder), ..State::default() }, When::Now).await;
        if r.is_err() {
            *self.backups.error.lock().unwrap() = error; // the folder from before is still in use
        }
        r
    }

    /// The copies in the folder, and folders on this computer that end up online.
    pub async fn backup_choices(self: &Arc<Self>) -> R<(Vec<Copy>, Vec<PathBuf>)> {
        let app = self.clone();
        let look = move || {
            let folder = app.backups.state().folder;
            Ok((folder.map_or(Ok(vec![]), |f| app.backups.copies(&f)), online_folders()))
        };
        let (copies, folders) = self.backups.aside(look).await?;
        // Without the old folder a new one can still be chosen.
        Ok((copies.unwrap_or_default(), folders))
    }

    /// People, mixes and settings as they are in this copy. What is there now gets a copy of its own before.
    pub async fn restore_backup(self: &Arc<Self>, file: String) -> R<()> {
        let _one_at_a_time = self.backups.work.lock().await;
        let app = self.clone();
        let fetch = move || {
            let folder = app.backups.state().folder.context("no backup folder")?;
            if !app.backups.copies(&folder)?.iter().any(|c| c.file == file) {
                return Err(Trouble("not_found", anyhow!("no backup {file}")));
            }
            let tmp = app.backups.tmp();
            std::fs::copy(folder.join(&file), &tmp.0)?;
            let bad = |e| Trouble("backup_bad", e);
            let config = match db::check_copy(&tmp.0).map_err(bad)? {
                Some(c) => serde_json::from_str(&c).map_err(|e| bad(e.into()))?,
                None => Config::default(),
            };
            Ok((tmp, config))
        };
        let (tmp, config) = self.backups.aside(fetch).await?;
        self.autosave(Duration::ZERO);
        self.write_backup(self.backups.state(), When::Apart).await?;
        self.take_over(&tmp.0, config).await?;
        // The copy just made is the way back, so it is not written again.
        self.backups.set_state(&self.db, State { file: None, ..self.backups.state() })?;
        Ok(())
    }
}

/// As typed or pasted: Windows puts quotes around a copied path.
fn path(s: &str) -> Option<PathBuf> {
    let s = s.trim().trim_matches('"').trim();
    let home = s.strip_prefix("~/").and_then(|rest| Some(directories::BaseDirs::new()?.home_dir().join(rest)));
    (!s.is_empty()).then(|| home.unwrap_or_else(|| s.into()))
}

fn online_folders() -> Vec<PathBuf> {
    const MY_DRIVE: [&str; 2] = ["My Drive", "Meine Ablage"];
    let mut v: Vec<PathBuf> = vec![];
    if let Some(b) = directories::BaseDirs::new() {
        let home = b.home_dir();
        let list = |p: PathBuf| std::fs::read_dir(p).into_iter().flatten().filter_map(io::Result::ok).map(|e| e.path());
        for cloud in list(home.join("Library/CloudStorage")) {
            let google = cloud.file_name().is_some_and(|n| n.to_string_lossy().starts_with("GoogleDrive"));
            if google { v.extend(MY_DRIVE.map(|m| cloud.join(m))) } else { v.push(cloud) }
        }
        v.extend(["Library/Mobile Documents/com~apple~CloudDocs", "My Drive", "Meine Ablage", "Google Drive", "Dropbox", "OneDrive"].map(|p| home.join(p)));
    }
    if cfg!(windows) {
        // Google Drive appears as a drive of its own.
        v.extend(('D'..='Z').flat_map(|d| MY_DRIVE.map(|m| PathBuf::from(format!("{d}:\\{m}")))));
    }
    v.into_iter().filter(|p| p.is_dir()).map(|p| p.join(OUR_FOLDER)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::NewPreset;
    use crate::recall::Mix;
    use tokio::sync::mpsc;

    struct Dir(PathBuf);
    impl Dir {
        fn new() -> Self {
            let d = std::env::temp_dir().join(format!("monrecall-{}", crate::api::new_token()));
            std::fs::create_dir(&d).unwrap();
            Self(d)
        }
        fn files(&self) -> Vec<String> {
            let mut v: Vec<_> = std::fs::read_dir(self.0.join("b")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
            v.sort();
            v
        }
        async fn app(&self) -> Arc<App> {
            let app = App::new(Db::open(None).unwrap(), mpsc::unbounded_channel().0, mpsc::channel(1).0, None, &self.0, false).unwrap();
            app.set_backup_folder(self.0.join("b").to_str().unwrap()).await.unwrap();
            app
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn save(app: &App, who: &str, name: &str) -> (i64, i64) {
        let person = app.db.person_by_name(who).unwrap().id;
        let mix = Mix { format: 103, slot: None, sources: vec![] };
        (person, app.db.add_preset(&NewPreset { person: Some(person), name, note: "", kind: "user", aux: "IE", aux_key: "25.7", session: "s", mix: &mix }).unwrap())
    }
    fn names(app: &App) -> Vec<(String, String)> {
        app.db.all_presets().unwrap().into_iter().map(|p| (p.person.unwrap(), p.name)).collect()
    }
    fn pair(a: &str, b: &str) -> (String, String) {
        (a.into(), b.into())
    }

    #[tokio::test]
    async fn written_once_a_day_and_only_after_changes() {
        let dir = Dir::new();
        let app = dir.app().await;
        let first = format!("mixes-{}.db", app.db.today().unwrap());
        assert_eq!(dir.files(), [first.clone()]);
        let print = || app.backups.state().print;
        let before = print();
        app.db.add_device("t", "iPhone").unwrap();
        app.back_up(When::Changed).await.unwrap();
        assert_eq!(print(), before, "a phone that looks in is no change");
        save(&app, "Anna", "Sunday");
        app.back_up(When::Due).await.unwrap();
        assert_eq!(print(), before, "too early");
        app.back_up(When::Changed).await.unwrap();
        assert_ne!(print(), before);
        assert_eq!(dir.files(), [first.clone()]);

        std::fs::remove_file(dir.0.join("b").join(&first)).unwrap();
        app.back_up(When::Changed).await.unwrap();
        assert_eq!(dir.files(), [first], "it was gone");
        let left = std::fs::read_dir(&dir.0).unwrap().count();
        assert_eq!(left, 1, "no unfinished files");
    }

    #[tokio::test]
    async fn no_secrets_in_the_copy() {
        let dir = Dir::new();
        let app = dir.app().await;
        app.db.add_device("0123456789abcdef-token", "iPhone").unwrap();
        app.db.set_setting("pin", "secret-hash-of-the-pin").unwrap();
        save(&app, "Anna", "Sunday");
        app.back_up(When::Now).await.unwrap();
        let raw = std::fs::read(dir.0.join("b").join(&dir.files()[0])).unwrap();
        let has = |s: &str| raw.windows(s.len()).any(|w| w == s.as_bytes());
        assert!(has("Sunday"));
        assert!(!has("0123456789abcdef-token") && !has("secret-hash"));
    }

    #[tokio::test]
    async fn another_computer_does_not_overwrite_and_can_restore() {
        let dir = Dir::new();
        let old = dir.app().await;
        save(&old, "Anna", "Sunday");
        save(&old, "Bea", "Loud");
        old.set_config(Config { step: 2.0, ..Config::default() }).unwrap();
        old.back_up(When::Now).await.unwrap();
        let copy = dir.files()[0].clone();

        let new = dir.app().await;
        assert_eq!(dir.files().len(), 2, "the empty one has a file of its own");
        // Ids that mean somebody else in the copy.
        let (carl, _) = save(&new, "Carl", "Mine");
        let (bea, stale) = save(&new, "BEA", "Other");
        let phone = new.db.add_device("t", "iPhone").unwrap();
        new.db.set_device_person(phone.id, Some(bea)).unwrap();
        new.db.set_setting("pin", "p").unwrap();

        new.restore_backup(copy).await.unwrap();
        assert_eq!(names(&new), [pair("Anna", "Sunday"), pair("Bea", "Loud")]);
        assert_eq!(new.config().step, 2.0);
        assert_eq!(new.db.device("t").unwrap().unwrap().person.unwrap().id, bea, "the phone still knows who it is");
        assert!(new.db.people().unwrap().iter().all(|p| p.id != carl));
        assert!(new.db.preset(stale).unwrap().is_none(), "an open list must not load another mix");
        assert_eq!(new.db.setting("pin").unwrap().as_deref(), Some("p"));
        assert!(new.backups.info().folder.is_some());

        // And back again: what was there before got a copy, which stays as it is.
        assert_eq!(dir.files().len(), 3);
        new.back_up(When::Now).await.unwrap();
        assert_eq!(dir.files().len(), 4);
        let before = dir.files().into_iter().find(|f| f.ends_with("-3.db")).unwrap();
        new.restore_backup(before).await.unwrap();
        assert_eq!(names(&new), [pair("BEA", "Other"), pair("Carl", "Mine")]);
    }

    #[tokio::test]
    async fn bad_folders_and_files() {
        let dir = Dir::new();
        let app = dir.app().await;
        save(&app, "Anna", "Sunday");
        let code = |r: R<()>| r.unwrap_err().0;
        assert_eq!(code(app.set_backup_folder("relative").await), "backup_folder");
        assert_eq!(code(app.set_backup_folder(dir.0.join("no/such").to_str().unwrap()).await), "backup_folder");
        assert_eq!(app.backups.info().folder, Some(dir.0.join("b")), "the good one stays");
        assert_eq!(app.backups.info().error, None);

        std::fs::write(dir.0.join("b/mixes-broken.db"), "not a database").unwrap();
        std::fs::write(dir.0.join("mixes-outside.db"), "x").unwrap();
        assert_eq!(code(app.restore_backup("mixes-broken.db".into()).await), "backup_bad");
        assert_eq!(code(app.restore_backup("../mixes-outside.db".into()).await), "not_found");
        assert_eq!(names(&app), [pair("Anna", "Sunday")]);

        std::fs::remove_dir_all(dir.0.join("b")).unwrap();
        assert_eq!(code(app.back_up(When::Changed).await), "backup_folder");
        assert_eq!(app.backups.info().error, Some("backup_folder"));
        assert!(!dir.0.join("b").exists());
        app.set_backup_folder("").await.unwrap();
        assert!(app.backups.info().folder.is_none() && app.backups.info().error.is_none());
    }

    #[tokio::test]
    async fn old_days_go() {
        let dir = Dir::new();
        let app = dir.app().await;
        for d in 1..=31 {
            std::fs::write(dir.0.join(format!("b/mixes-2020-01-{d:02}.db")), "").unwrap();
        }
        for f in ["mixes-2020-01-01-2.db", "mixes-mine.db", "holiday.jpg"] {
            std::fs::write(dir.0.join("b").join(f), "").unwrap();
        }
        app.back_up(When::Now).await.unwrap();
        let f = dir.files();
        assert_eq!(f.iter().filter(|f| app.backups.day(f).is_some()).count(), KEEP_DAYS);
        assert!(!f.iter().any(|f| f.starts_with("mixes-2020-01-01") || f == "mixes-2020-01-02.db"));
        assert!(f.contains(&"mixes-mine.db".into()) && f.contains(&"holiday.jpg".into()));
    }
}
