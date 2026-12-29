//! SQLite store: people, their devices, stored mixes, settings.

use crate::recall::Mix;
use anyhow::{Context, Result, ensure};
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags, OptionalExtension, Row, params};
use serde::Serialize;
use serde_json::Value;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::Mutex;

pub struct Db(Mutex<Connection>);

#[derive(Debug, Clone, Serialize)]
pub struct Person {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Device {
    pub id: i64,
    #[serde(skip)]
    pub token: String,
    pub label: String,
    pub person: Option<Person>,
    pub last_aux: String,
    pub locked: bool,
    pub admin: bool,
    pub last_seen: i64,
}

/// "user": saved by a musician, "auto": last state of a person on one day, "backup": before a recall.
#[derive(Debug, Clone, Serialize)]
pub struct Preset {
    pub id: i64,
    pub person_id: Option<i64>,
    pub person: Option<String>,
    pub name: String,
    pub note: String,
    pub kind: String,
    pub aux: String,
    pub updated: i64,
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS people (
  id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE COLLATE NOCASE, prefs TEXT NOT NULL DEFAULT '{}');
CREATE TABLE IF NOT EXISTS devices (
  id INTEGER PRIMARY KEY, token TEXT NOT NULL UNIQUE, label TEXT NOT NULL DEFAULT '',
  person_id INTEGER REFERENCES people(id) ON DELETE SET NULL,
  last_aux TEXT NOT NULL DEFAULT '', locked INTEGER NOT NULL DEFAULT 0,
  admin INTEGER NOT NULL DEFAULT 0, last_seen INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS presets (
  id INTEGER PRIMARY KEY, person_id INTEGER REFERENCES people(id) ON DELETE CASCADE,
  name TEXT NOT NULL, note TEXT NOT NULL DEFAULT '', kind TEXT NOT NULL DEFAULT 'user',
  aux TEXT NOT NULL, aux_key TEXT NOT NULL, session TEXT NOT NULL DEFAULT '',
  mix TEXT NOT NULL, updated INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS presets_person ON presets(person_id, kind);
PRAGMA user_version = 1;
";

const PRESET: &str = "SELECT p.id, p.person_id, q.name, p.name, p.note, p.kind, p.aux, p.updated FROM presets p LEFT JOIN people q ON q.id = p.person_id";
const DEVICE: &str = "SELECT d.id, d.token, d.label, p.id, p.name, d.last_aux, d.locked, d.admin, d.last_seen FROM devices d LEFT JOIN people p ON p.id = d.person_id";

fn preset(r: &Row) -> rusqlite::Result<Preset> {
    Ok(Preset {
        id: r.get(0)?,
        person_id: r.get(1)?,
        person: r.get(2)?,
        name: r.get(3)?,
        note: r.get(4)?,
        kind: r.get(5)?,
        aux: r.get(6)?,
        updated: r.get(7)?,
    })
}
fn device(r: &Row) -> rusqlite::Result<Device> {
    let person = match (r.get::<_, Option<i64>>(3)?, r.get::<_, Option<String>>(4)?) {
        (Some(id), Some(name)) => Some(Person { id, name }),
        _ => None,
    };
    Ok(Device {
        id: r.get(0)?,
        token: r.get(1)?,
        label: r.get(2)?,
        person,
        last_aux: r.get(5)?,
        locked: r.get(6)?,
        admin: r.get(7)?,
        last_seen: r.get(8)?,
    })
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn text(p: &Path) -> Result<&str> {
    p.to_str().with_context(|| format!("unusual characters in {}", p.display()))
}

/// What a copy holds, as one number that changes with it.
fn print(c: &Connection) -> Result<u64> {
    let mut h = DefaultHasher::new();
    for sql in [
        "SELECT value FROM settings WHERE key = 'config'",
        "SELECT name, prefs FROM people ORDER BY name",
        "SELECT q.name, p.name, p.note, p.kind, p.aux, p.aux_key, p.session, p.mix, p.updated
            FROM presets p LEFT JOIN people q ON q.id = p.person_id WHERE p.kind != 'backup' ORDER BY p.id",
    ] {
        let mut q = c.prepare(sql)?;
        let n = q.column_count();
        let mut rows = q.query([])?;
        while let Some(r) = rows.next()? {
            for i in 0..n {
                match r.get_ref(i)? {
                    ValueRef::Text(t) | ValueRef::Blob(t) => t.hash(&mut h),
                    ValueRef::Integer(n) => n.hash(&mut h),
                    ValueRef::Real(f) => f.to_bits().hash(&mut h),
                    ValueRef::Null => 0u8.hash(&mut h),
                }
            }
        }
        0xffu8.hash(&mut h);
    }
    Ok(h.finish())
}

/// Whether this file is a whole copy that we understand. The settings in it.
pub fn check_copy(path: &Path) -> Result<Option<String>> {
    let c = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let state: String = c.query_row("PRAGMA integrity_check(1)", [], |r| r.get(0))?;
    ensure!(state == "ok", "damaged: {state}");
    let version: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    ensure!(version == 1, "from another version: {version}");
    print(&c)?; // every column is there
    Ok(c.query_row("SELECT value FROM settings WHERE key = 'config'", [], |r| r.get(0)).optional()?)
}

pub struct NewPreset<'a> {
    pub person: Option<i64>,
    pub name: &'a str,
    pub note: &'a str,
    pub kind: &'a str,
    pub aux: &'a str,
    pub aux_key: &'a str,
    pub session: &'a str,
    pub mix: &'a Mix,
}

const KEEP_BACKUPS: i64 = 300;
/// So many days of every person.
const KEEP_DAYS: i64 = 10;
/// Of somebody's days only the last one.
const LAST_DAY: &str = "(p.kind = 'user' OR p.id = (SELECT id FROM presets WHERE kind = 'auto' AND person_id = p.person_id ORDER BY updated DESC, id DESC LIMIT 1))";

impl Db {
    pub fn open(path: Option<&Path>) -> Result<Self> {
        let c = match path {
            Some(p) => Connection::open(p)?,
            None => Connection::open_in_memory()?,
        };
        c.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 3000;")?;
        c.execute_batch(SCHEMA)?;
        Ok(Self(Mutex::new(c)))
    }
    fn c(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self.c().query_row("SELECT value FROM settings WHERE key = ?", [key], |r| r.get(0)).optional()?)
    }
    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.c().execute("INSERT INTO settings VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2", [key, value])?;
        Ok(())
    }

    // ─── Copies ─────────────────────────────────────────────────────────────

    pub fn today(&self) -> Result<String> {
        Ok(self.c().query_row("SELECT date('now', 'localtime')", [], |r| r.get(0))?)
    }
    pub fn print(&self) -> Result<u64> {
        print(&self.c())
    }
    /// People, mixes and settings in a new file, without what opens a door here. Returns its `print`.
    pub fn copy_to(&self, path: &Path) -> Result<u64> {
        self.c().execute("VACUUM INTO ?", [text(path)?])?;
        let c = Connection::open(path)?;
        // Deleted rows stay readable in the file until it is packed again.
        c.execute_batch("DELETE FROM devices; DELETE FROM settings WHERE key != 'config'; DELETE FROM presets WHERE kind = 'backup'; VACUUM;")?;
        print(&c)
    }
    /// Takes people and mixes from a copy (see `check_copy`). The numbers in the copy may mean somebody else here, and
    /// phones still have ours on their screens: people keep theirs by name, mixes get new ones.
    pub fn take_over(&self, copy: &Path) -> Result<()> {
        let mut c = self.c();
        c.execute("ATTACH ? AS copy", [text(copy)?])?;
        let r = (|| {
            let t = c.transaction()?;
            let last: i64 = t.query_row("SELECT ifnull(max(id), 0) FROM main.presets", [], |r| r.get(0))?;
            t.execute_batch(
                "INSERT OR IGNORE INTO main.people (name, prefs) SELECT name, prefs FROM copy.people ORDER BY id;
                UPDATE main.people SET (name, prefs) = (SELECT o.name, o.prefs FROM copy.people o WHERE o.name = people.name COLLATE NOCASE)
                    WHERE EXISTS (SELECT 1 FROM copy.people o WHERE o.name = people.name COLLATE NOCASE);
                INSERT INTO main.presets (person_id, name, note, kind, aux, aux_key, session, mix, updated)
                    SELECT p.id, s.name, s.note, s.kind, s.aux, s.aux_key, s.session, s.mix, s.updated FROM copy.presets s
                    JOIN copy.people o ON o.id = s.person_id JOIN main.people p ON p.name = o.name COLLATE NOCASE ORDER BY s.id;",
            )?;
            // What was there before a mix was loaded stays, for the undo.
            t.execute("DELETE FROM main.presets WHERE id <= ? AND kind != 'backup'", [last])?;
            t.execute("DELETE FROM main.people WHERE NOT EXISTS (SELECT 1 FROM copy.people o WHERE o.name = people.name COLLATE NOCASE)", [])?;
            t.commit()
        })();
        let detached = c.execute_batch("DETACH copy");
        Ok(r.and(detached)?)
    }

    // ─── People ─────────────────────────────────────────────────────────────

    pub fn people(&self) -> Result<Vec<Person>> {
        let c = self.c();
        let mut q = c.prepare("SELECT id, name FROM people ORDER BY name COLLATE NOCASE")?;
        let v = q.query_map([], |r| Ok(Person { id: r.get(0)?, name: r.get(1)? }))?.collect::<Result<_, _>>()?;
        Ok(v)
    }
    /// Existing person with this name or a new one.
    pub fn person_by_name(&self, name: &str) -> Result<Person> {
        let c = self.c();
        c.execute("INSERT INTO people (name) VALUES (?) ON CONFLICT DO NOTHING", [name])?;
        Ok(c.query_row("SELECT id, name FROM people WHERE name = ? COLLATE NOCASE", [name], |r| Ok(Person { id: r.get(0)?, name: r.get(1)? }))?)
    }
    /// False if another person already has this name.
    pub fn rename_person(&self, id: i64, name: &str) -> Result<bool> {
        Ok(self.c().execute("UPDATE OR IGNORE people SET name = ?2 WHERE id = ?1", params![id, name])? > 0)
    }
    pub fn delete_person(&self, id: i64) -> Result<()> {
        self.c().execute("DELETE FROM people WHERE id = ?", [id])?;
        Ok(())
    }
    pub fn prefs(&self, person: i64) -> Result<Value> {
        let s: Option<String> = self.c().query_row("SELECT prefs FROM people WHERE id = ?", [person], |r| r.get(0)).optional()?;
        Ok(s.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_else(|| serde_json::json!({})))
    }
    pub fn set_prefs(&self, person: i64, prefs: &Value) -> Result<()> {
        self.c().execute("UPDATE people SET prefs = ?2 WHERE id = ?1", params![person, prefs.to_string()])?;
        Ok(())
    }

    // ─── Devices ────────────────────────────────────────────────────────────

    pub fn device(&self, token: &str) -> Result<Option<Device>> {
        Ok(self.c().query_row(&format!("{DEVICE} WHERE d.token = ?"), [token], device).optional()?)
    }
    pub fn add_device(&self, token: &str, label: &str) -> Result<Device> {
        self.c().execute("INSERT INTO devices (token, label, last_seen) VALUES (?, ?, ?)", params![token, label, now()])?;
        self.device(token)?.ok_or_else(|| anyhow::anyhow!("device was not stored"))
    }
    /// Known devices: those that ever chose a person.
    pub fn devices(&self) -> Result<Vec<Device>> {
        let c = self.c();
        let mut q = c.prepare(&format!("{DEVICE} WHERE d.person_id IS NOT NULL OR d.admin ORDER BY d.last_seen DESC"))?;
        let v = q.query_map([], device)?.collect::<Result<_, _>>()?;
        Ok(v)
    }
    pub fn seen(&self, id: i64) -> Result<()> {
        self.c().execute("UPDATE devices SET last_seen = ?2 WHERE id = ?1", params![id, now()])?;
        Ok(())
    }
    pub fn set_device_person(&self, id: i64, person: Option<i64>) -> Result<()> {
        // A lock follows the person to another browser, otherwise a private tab would open it.
        let sql = "UPDATE devices SET person_id = ?2, locked = locked OR EXISTS (SELECT 1 FROM devices o WHERE o.person_id = ?2 AND o.locked) WHERE id = ?1";
        self.c().execute(sql, params![id, person])?;
        Ok(())
    }
    pub fn set_device_aux(&self, id: i64, aux: &str) -> Result<()> {
        self.c().execute("UPDATE devices SET last_aux = ?2 WHERE id = ?1", params![id, aux])?;
        Ok(())
    }
    /// Locks this device and the others of the same person.
    pub fn set_device_locked(&self, id: i64, locked: bool) -> Result<()> {
        let sql = "UPDATE devices SET locked = ?2 WHERE id = ?1 OR person_id = (SELECT person_id FROM devices WHERE id = ?1)";
        self.c().execute(sql, params![id, locked])?;
        Ok(())
    }
    pub fn set_device_admin(&self, id: i64, admin: bool) -> Result<()> {
        self.c().execute("UPDATE devices SET admin = ?2 WHERE id = ?1", params![id, admin])?;
        Ok(())
    }
    pub fn delete_device(&self, id: i64) -> Result<()> {
        self.c().execute("DELETE FROM devices WHERE id = ?", [id])?;
        Ok(())
    }
    /// Browsers that looked at the page once and never chose a person.
    pub fn forget_unused_devices(&self) -> Result<()> {
        self.c().execute("DELETE FROM devices WHERE person_id IS NULL AND NOT admin AND last_seen < ?", [now() - 30 * 86400])?;
        Ok(())
    }
    pub fn revoke_admins(&self) -> Result<()> {
        self.c().execute("UPDATE devices SET admin = 0", [])?;
        Ok(())
    }

    // ─── Presets ────────────────────────────────────────────────────────────

    pub fn add_preset(&self, p: &NewPreset) -> Result<i64> {
        let c = self.c();
        c.execute(
            "INSERT INTO presets (person_id, name, note, kind, aux, aux_key, session, mix, updated) VALUES (?,?,?,?,?,?,?,?,?)",
            params![p.person, p.name, p.note, p.kind, p.aux, p.aux_key, p.session, serde_json::to_string(p.mix)?, now()],
        )?;
        let id = c.last_insert_rowid();
        if p.kind == "backup" {
            c.execute("DELETE FROM presets WHERE kind = 'backup' AND id NOT IN (SELECT id FROM presets WHERE kind = 'backup' ORDER BY id DESC LIMIT ?)", [KEEP_BACKUPS])?;
        }
        Ok(id)
    }
    pub fn overwrite_preset(&self, id: i64, p: &NewPreset) -> Result<()> {
        self.c().execute(
            "UPDATE presets SET aux = ?2, aux_key = ?3, session = ?4, mix = ?5, updated = ?6 WHERE id = ?1",
            params![id, p.aux, p.aux_key, p.session, serde_json::to_string(p.mix)?, now()],
        )?;
        Ok(())
    }
    /// One for each day, and for each show file: another band may use the same desk later that day.
    pub fn save_auto(&self, p: &NewPreset) -> Result<()> {
        let today = "SELECT id FROM presets WHERE kind = 'auto' AND person_id = ? AND session = ?
            AND date(updated, 'unixepoch', 'localtime') = date('now', 'localtime')";
        let id: Option<i64> = self.c().query_row(today, params![p.person, p.session], |r| r.get(0)).optional()?;
        if let Some(id) = id {
            return self.overwrite_preset(id, p);
        }
        self.add_preset(p)?;
        let old = "DELETE FROM presets WHERE kind = 'auto' AND person_id = ?1
            AND id NOT IN (SELECT id FROM presets WHERE kind = 'auto' AND person_id = ?1 ORDER BY updated DESC, id DESC LIMIT ?2)";
        self.c().execute(old, params![p.person, KEEP_DAYS])?;
        Ok(())
    }
    /// A day that gets a name is there to stay.
    pub fn edit_preset(&self, id: i64, name: &str, note: &str) -> Result<()> {
        self.c().execute("UPDATE presets SET name = ?2, note = ?3, kind = CASE kind WHEN 'auto' THEN 'user' ELSE kind END WHERE id = ?1", params![id, name, note])?;
        Ok(())
    }
    pub fn delete_preset(&self, id: i64) -> Result<()> {
        self.c().execute("DELETE FROM presets WHERE id = ?", [id])?;
        Ok(())
    }
    pub fn preset(&self, id: i64) -> Result<Option<(Preset, Mix)>> {
        let c = self.c();
        let p = c.query_row(&format!("{PRESET} WHERE p.id = ?"), [id], preset).optional()?;
        let Some(p) = p else { return Ok(None) };
        let mix: String = c.query_row("SELECT mix FROM presets WHERE id = ?", [id], |r| r.get(0))?;
        Ok(Some((p, serde_json::from_str(&mix)?)))
    }
    /// The newest first, stored by hand or by itself: the app suggests that one.
    pub fn presets(&self, person: i64) -> Result<Vec<Preset>> {
        let c = self.c();
        let mut q = c.prepare(&format!("{PRESET} WHERE p.person_id = ? AND p.kind IN ('user', 'auto') ORDER BY p.updated DESC, p.kind DESC, p.id DESC"))?;
        let v = q.query_map([person], preset)?.collect::<Result<_, _>>()?;
        Ok(v)
    }
    pub fn all_presets(&self) -> Result<Vec<Preset>> {
        let c = self.c();
        let mut q = c.prepare(&format!("{PRESET} WHERE {LAST_DAY} ORDER BY q.name COLLATE NOCASE, p.kind DESC, p.updated DESC"))?;
        let v = q.query_map([], preset)?.collect::<Result<_, _>>()?;
        Ok(v)
    }
    /// What a musician can copy from the others.
    pub fn presets_of_others(&self, person: i64) -> Result<Vec<Preset>> {
        let c = self.c();
        let mut q = c.prepare(&format!("{PRESET} WHERE p.person_id != ? AND {LAST_DAY} ORDER BY q.name COLLATE NOCASE, p.kind DESC, p.updated DESC"))?;
        let v = q.query_map([person], preset)?.collect::<Result<_, _>>()?;
        Ok(v)
    }
    pub fn last_backup(&self, aux_key: &str, session: &str) -> Result<Option<Preset>> {
        let sql = format!("{PRESET} WHERE p.kind = 'backup' AND p.aux_key = ? AND p.session = ? ORDER BY p.id DESC LIMIT 1");
        Ok(self.c().query_row(&sql, [aux_key, session], preset).optional()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn people_devices_and_presets() {
        let db = Db::open(None).unwrap();
        let anna = db.person_by_name("Anna").unwrap();
        assert_eq!(db.person_by_name("anna").unwrap().id, anna.id);
        let bea = db.person_by_name("Bea").unwrap();
        assert!(!db.rename_person(bea.id, "ANNA").unwrap());

        let d = db.add_device("t", "iPhone").unwrap();
        db.set_device_person(d.id, Some(anna.id)).unwrap();
        assert_eq!(db.device("t").unwrap().unwrap().person.unwrap().name, "Anna");

        let mix = Mix { format: 103, slot: None, sources: vec![] };
        let new = |kind: &'static str| NewPreset {
            person: Some(anna.id),
            name: "IEM",
            note: "",
            kind,
            aux: "Anna IE",
            aux_key: "25.7",
            session: "s",
            mix: Box::leak(Box::new(mix.clone())),
        };
        let id = db.add_preset(&new("user")).unwrap();
        db.save_auto(&new("auto")).unwrap();
        db.save_auto(&new("auto")).unwrap();
        db.add_preset(&new("backup")).unwrap();
        let newest = |kind: &str| {
            db.c().execute("UPDATE presets SET updated = CASE kind WHEN ? THEN 2 ELSE 1 END", [kind]).unwrap();
            db.presets(anna.id).unwrap().into_iter().map(|p| p.kind).collect::<Vec<_>>()
        };
        assert_eq!(newest("user"), ["user", "auto"]);
        assert_eq!(newest("auto"), ["auto", "user"]);
        assert_eq!(db.preset(id).unwrap().unwrap().1, mix);
        assert_eq!(db.presets_of_others(bea.id).unwrap().len(), 2, "without the backup");
        assert!(db.presets_of_others(anna.id).unwrap().is_empty());
        assert!(db.last_backup("25.7", "s").unwrap().is_some());
        assert!(db.last_backup("25.7", "other session").unwrap().is_none());

        // Another day, another show file: its own state. The oldest days go.
        let days = || db.presets(anna.id).unwrap().iter().filter(|p| p.kind == "auto").count() as i64;
        db.save_auto(&NewPreset { session: "other", ..new("auto") }).unwrap();
        assert_eq!(days(), 2);
        for _ in 0..KEEP_DAYS {
            db.c().execute("UPDATE presets SET updated = updated - 86400 WHERE kind = 'auto'", []).unwrap();
            db.save_auto(&new("auto")).unwrap();
        }
        assert_eq!(days(), KEEP_DAYS);
        assert_eq!(db.presets_of_others(bea.id).unwrap().len(), 2, "only the last day");
        let last = db.presets(anna.id).unwrap().into_iter().find(|p| p.kind == "auto").unwrap().id;
        db.edit_preset(last, "Christmas", "").unwrap();
        assert_eq!((days(), db.preset(last).unwrap().unwrap().0.kind.as_str()), (KEEP_DAYS - 1, "user"));

        db.delete_person(anna.id).unwrap();
        assert!(db.device("t").unwrap().unwrap().person.is_none());
        assert!(db.preset(id).unwrap().is_none());
    }
}
