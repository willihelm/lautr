//! Shared state and everything that touches desk and database together.

use crate::autostart::Autostart;
use crate::backup::Backups;
use crate::config::{Config, Slot};
use crate::cue::{Cue, Next, STAY};
use crate::db::{Db, NewPreset, Person};
use crate::desk::{Change, Desk, Event, Key};
use crate::history::{self, History, Kind, Rows, To};
use crate::mix::Sends;
use crate::osc::{Arg, Msg};
use crate::recall::{self, Load, Mix, Plan};
use crate::solo::Solos;
use crate::update::Updates;
use anyhow::Result;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use std::time::{Duration, Instant};
use tokio::sync::{Notify, broadcast, mpsc};

/// What the web clients have to be told.
#[derive(Debug, Clone)]
pub enum Ev {
    World,
    Table(Key),
    Send(Key, Key),
    Master(Key),
    /// There is another step to go back or forward to.
    Steps(Key),
    /// Stored mixes of this person changed.
    Presets(i64),
    /// A recall on this aux is through.
    Recalled(Key),
    /// The desk would not play this mix on the headphones, for the connection that asked.
    NoCue(u64),
}

#[derive(Debug, Clone)]
pub struct Client {
    pub device: i64,
    pub person: Option<String>,
    pub aux: Option<Key>,
}

pub struct App {
    desk: Mutex<Desk>,
    pub db: Db,
    cfg: RwLock<Config>,
    pub events: broadcast::Sender<Ev>,
    to_desk: mpsc::UnboundedSender<Vec<Msg>>,
    /// Requests for master, EQ and hidden channels of an aux, answered by a second, MyMon-style connection.
    pub probe: mpsc::Sender<Key>,
    table_done: Notify,
    pub clients: Mutex<HashMap<u64, Client>>,
    next_client: AtomicU64,
    /// Mixes a person changed that are not in their "last state" yet, as they were at that moment.
    unsaved: Mutex<HashMap<i64, Unsaved>>,
    recalling: tokio::sync::Mutex<()>,
    /// The aux a mix is being loaded on, and what others moved there meanwhile (true: from a phone).
    moved: Mutex<Option<(Key, HashMap<Key, bool>)>>,
    config_edit: Mutex<()>,
    pub logins: Mutex<(u32, Option<Instant>)>,
    /// Addresses for the phones. They change with the network.
    pub join_urls: RwLock<Vec<String>>,
    /// None: not possible here, or a pretend desk.
    pub autostart: Option<Autostart>,
    pub demo: bool,
    /// Opens the engineer view without the PIN, only known to the window of this program (desktop.rs). Whoever sits
    /// there can set a new PIN anyway.
    pub window_key: String,
    pub updates: Updates,
    pub backups: Backups,
    /// There is a new version of this program in its place.
    pub restart: Notify,
    /// Set when a scene was recalled: the sends are read again once the desk has settled.
    scene_at: Mutex<Option<Instant>>,
    /// Sources a group mute switched off, so that unmuting brings back exactly those.
    /// Only valid within the same epoch of the desk.
    group_muted: Mutex<(u64, HashSet<(Key, Key)>)>,
    /// What was changed on each aux. Locked after the desk, never before.
    history: Mutex<HashMap<Key, History>>,
    travelling: tokio::sync::Mutex<()>,
    /// The solos as they are in the database. Locked after the desk, never before.
    solos_noted: Mutex<String>,
    /// The mix on the headphones of the desk. Locked after the desk, never before.
    cue: Mutex<Option<Cue>>,
    stopping: AtomicBool,
}

const SOLOS: &str = "solos";
/// So many sources are written at once, more of them in portions.
const MANY: usize = 16;

struct Unsaved {
    at: Instant,
    aux: Key,
    aux_name: String,
    session: String,
    mix: Mix,
}

#[derive(Debug, Serialize)]
pub struct Recalled {
    pub changed: usize,
    /// Sources where the desk still shows something else after a second try.
    pub failed: Vec<Key>,
}

#[derive(Debug)]
pub enum Fail {
    Offline,
    NoAux,
    /// Another scene or show file was loaded meanwhile.
    Scene,
    Other(anyhow::Error),
}
impl<E: Into<anyhow::Error>> From<E> for Fail {
    fn from(e: E) -> Self {
        Fail::Other(e.into())
    }
}

impl App {
    pub fn new(db: Db, to_desk: mpsc::UnboundedSender<Vec<Msg>>, probe: mpsc::Sender<Key>, autostart: Option<Autostart>, dir: &Path, demo: bool) -> Result<Arc<Self>> {
        let cfg = match db.setting("config")? {
            Some(s) => serde_json::from_str::<Config>(&s)?.sane(),
            None => Config::default(),
        };
        let mut desk = Desk::default();
        desk.epoch = crate::db::now().unsigned_abs() * 1000; // not from zero: phones must notice a restart
        // Somebody was listening to a single channel when the server stopped.
        let solos = db.setting(SOLOS)?.unwrap_or_default();
        desk.solos = serde_json::from_str::<Solos>(&solos).unwrap_or_default();
        let backups = Backups::new(&db, dir, demo)?;
        Ok(Arc::new(Self {
            desk: Mutex::new(desk),
            db,
            cfg: RwLock::new(cfg),
            events: broadcast::channel(4096).0,
            to_desk,
            probe,
            table_done: Notify::new(),
            clients: Mutex::default(),
            next_client: AtomicU64::new(1),
            unsaved: Mutex::default(),
            recalling: tokio::sync::Mutex::default(),
            moved: Mutex::default(),
            config_edit: Mutex::default(),
            logins: Mutex::default(),
            join_urls: RwLock::default(),
            autostart,
            demo,
            window_key: crate::api::new_token(),
            updates: Updates::new(),
            backups,
            restart: Notify::new(),
            scene_at: Mutex::default(),
            group_muted: Mutex::default(),
            history: Mutex::default(),
            travelling: tokio::sync::Mutex::default(),
            solos_noted: Mutex::new(solos),
            cue: Mutex::default(),
            stopping: AtomicBool::new(false),
        }))
    }

    pub fn desk(&self) -> MutexGuard<'_, Desk> {
        self.desk.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn config(&self) -> Config {
        self.cfg.read().unwrap_or_else(|e| e.into_inner()).clone()
    }
    pub fn set_config(&self, c: Config) -> Result<()> {
        let c = c.sane();
        self.db.set_setting("config", &serde_json::to_string(&c)?)?;
        *self.cfg.write().unwrap_or_else(|e| e.into_inner()) = c;
        self.emit(Ev::World);
        Ok(())
    }
    /// Changes only the fields in `patch`, so that two edits at the same time do not undo each other.
    pub fn patch_config(&self, patch: serde_json::Map<String, serde_json::Value>) -> Result<()> {
        let _one_at_a_time = self.config_edit.lock().unwrap();
        let mut all = serde_json::to_value(self.config())?;
        let slots = patch.contains_key("slots");
        all.as_object_mut().unwrap().extend(patch);
        let mut c: Config = serde_json::from_value(all)?;
        if slots {
            let d = self.desk();
            if !d.tracks.is_empty() {
                c.slots = c.slots.iter().map(|s| Slot::new(&d, s.aux, s.vocal, s.me)).collect();
            }
        }
        self.set_config(c)
    }
    /// People, mixes and settings from a copy of the database (backup.rs). The desk is left alone.
    pub async fn take_over(&self, copy: &Path, config: Config) -> Result<()> {
        let _nobody_loads = self.recalling.lock().await;
        let _one_at_a_time = self.config_edit.lock().unwrap();
        self.db.take_over(copy)?;
        let people: HashSet<i64> = self.db.people()?.into_iter().map(|p| p.id).collect();
        self.unsaved.lock().unwrap().retain(|p, _| people.contains(p));
        self.set_config(config)?;
        self.request_tables(); // auxes that were hidden may be open now
        people.into_iter().for_each(|p| self.emit(Ev::Presets(p)));
        Ok(())
    }
    pub fn emit(&self, e: Ev) {
        let _ = self.events.send(e); // nobody listening is fine
    }
    pub fn send(&self, msgs: Vec<Msg>) {
        if !msgs.is_empty() {
            let _ = self.to_desk.send(msgs);
        }
    }

    // ─── From the desk ──────────────────────────────────────────────────────

    pub fn on_desk(&self, m: &Msg) {
        let ev = self.desk().apply(m);
        match ev {
            Some(Event::World) => self.emit(Ev::World),
            Some(Event::Scene) => {
                self.emit(Ev::World);
                *self.scene_at.lock().unwrap() = Some(Instant::now());
            }
            Some(Event::AuxList) => {
                self.emit(Ev::World);
                self.request_tables();
            }
            Some(Event::Table(a)) => {
                self.table_done.notify_waiters();
                self.emit(Ev::Table(a));
            }
            Some(Event::Send(a, s)) => {
                self.note_move(a, s, false);
                self.emit(Ev::Send(a, s));
            }
            Some(Event::Master(a)) => self.emit(Ev::Master(a)),
            None => {}
        }
    }

    /// Called a few times per second: reads everything again after a scene change.
    pub fn settle_scene(&self) {
        let mut at = self.scene_at.lock().unwrap();
        if at.is_some_and(|t| t.elapsed() > Duration::from_millis(700)) {
            *at = None;
            drop(at);
            {
                let mut d = self.desk();
                d.settling = false;
                let keys: Vec<Key> = d.auxes.iter().filter_map(|a| a.key).collect();
                keys.into_iter().for_each(|k| d.begin_table(k));
            }
            self.request_tables();
            self.reread_open();
            self.probe_open();
            self.name_slots();
        }
    }

    /// Slots stored without names (older version) get them as soon as the desk is there.
    fn name_slots(&self) {
        let missing = |c: &Config| c.slots.iter().any(|s| s.vocal_name.is_empty());
        if missing(&self.config())
            && let Ok(slots) = serde_json::to_value(self.config().slots)
            && let Err(e) = self.patch_config([("slots".to_string(), slots)].into_iter().collect())
        {
            tracing::warn!("could not store the settings: {e}");
        }
    }

    /// Reads the sends of every aux we care about. Only asks, changes nothing.
    pub fn request_tables(&self) {
        let cfg = self.config();
        let desk = self.desk();
        // Also where we still have to bring levels back.
        let wanted = desk.auxes.iter().enumerate().filter(|(_, a)| a.key.is_some_and(|k| cfg.is_mix_aux(k) || desk.solos.contains_key(&k)));
        let msgs: Vec<_> = wanted.map(|(i, _)| Msg::new("/Get/Sends", vec![Arg::I(i as i32)])).collect();
        drop(desk);
        for m in msgs {
            self.send(vec![m]);
        }
    }

    fn open_auxes(&self) -> HashSet<Key> {
        self.clients.lock().unwrap().values().filter_map(|c| c.aux).collect()
    }

    /// Master and EQ of the auxes somebody has open: every phone shows them in its header. Which channels are hidden
    /// for MyMon comes with the answer for any aux, so there is always one to ask.
    fn probe_open(&self) {
        let mut ask = self.open_auxes();
        if ask.is_empty() {
            let cfg = self.config();
            ask.extend(self.desk().auxes.iter().find_map(|a| a.key.filter(|k| cfg.is_mix_aux(*k))));
        }
        for aux in ask {
            let _ = self.probe.try_send(aux);
        }
    }

    /// Reads the auxes somebody has open.
    pub fn reread_open(&self) {
        let index: Vec<i32> = self.open_auxes().iter().filter_map(|k| self.desk().aux_index(*k)).collect();
        for i in index {
            self.send(vec![Msg::new("/Get/Sends", vec![Arg::I(i)])]);
        }
    }

    /// Reads one aux again and waits until the whole table is here.
    pub async fn refresh(&self, aux: Key) -> Result<(), Fail> {
        {
            let mut d = self.desk();
            if !d.connected {
                return Err(Fail::Offline);
            }
            let i = d.aux_index(aux).ok_or(Fail::NoAux)?;
            d.begin_table(aux);
            self.send(vec![Msg::new("/Get/Sends", vec![Arg::I(i)])]);
        }
        let until = tokio::time::Instant::now() + Duration::from_secs(3);
        loop {
            let done = self.table_done.notified();
            tokio::pin!(done);
            done.as_mut().enable();
            if self.desk().aux(aux).is_some_and(|a| a.loaded() && a.fresh) {
                return Ok(());
            }
            if tokio::time::timeout_at(until, done).await.is_err() {
                return Err(Fail::Offline);
            }
        }
    }

    // ─── Changes ────────────────────────────────────────────────────────────

    /// Computes changes from the current sends and writes them, without anything in between.
    /// Refuses (false) if the levels are not those of `epoch` or not known at the moment.
    /// `srcs` is what the musician has the finger on, for the list of steps.
    pub fn modify(&self, epoch: u64, aux: Key, kind: Kind, srcs: &[Key], f: impl FnOnce(&Sends) -> Vec<(Key, Change)>) -> bool {
        let Some((written, rows)) = self.apply(epoch, aux, f) else { return false };
        written.iter().for_each(|k| self.note_move(aux, *k, true));
        self.record(epoch, aux, kind, srcs, rows);
        true
    }

    /// Returns the sources it wrote to, and what is different now.
    fn apply(&self, epoch: u64, aux: Key, f: impl FnOnce(&Sends) -> Vec<(Key, Change)>) -> Option<(Vec<Key>, Rows)> {
        let mut desk = self.desk();
        if !desk.connected || desk.epoch != epoch || !desk.aux(aux)?.fresh {
            return None;
        }
        let before = desk.meant(aux)?;
        let changes = f(&before);
        let mut msgs = vec![];
        for (src, c) in &changes {
            msgs.extend(desk.change_send(aux, *src, *c));
        }
        self.send(msgs); // under the lock, so that writes reach the desk in the order of our model
        let after = desk.meant(aux)?;
        drop(desk);
        let mut rows = Rows::new();
        let srcs: Vec<Key> = changes.into_iter().map(|(src, _)| src).filter(|k| before.contains_key(k)).collect();
        for src in &srcs {
            rows.extend(history::difference(*src, &before[src], &after[src]));
            self.emit(Ev::Send(aux, *src));
        }
        Some((srcs, rows))
    }

    // ─── Going back ─────────────────────────────────────────────────────────

    fn history(&self) -> MutexGuard<'_, HashMap<Key, History>> {
        self.history.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn record(&self, epoch: u64, aux: Key, kind: Kind, srcs: &[Key], rows: Rows) {
        self.history().entry(aux).or_default().record(epoch, kind, srcs, rows, Instant::now());
        self.emit(Ev::Steps(aux));
    }
    /// The step before and the one after, for the two buttons.
    pub fn steps_around(&self, aux: Key) -> (Option<serde_json::Value>, Option<serde_json::Value>) {
        let epoch = self.desk().epoch;
        self.history().get(&aux).map(|h| h.around(epoch)).unwrap_or_default()
    }
    pub fn steps(&self, aux: Key) -> serde_json::Value {
        let epoch = self.desk().epoch;
        self.history().entry(aux).or_default().list(epoch)
    }

    /// Takes steps back or does them again. False if that is not possible.
    pub async fn travel(&self, epoch: u64, aux: Key, to: To, may_load: bool) -> bool {
        let _one_at_a_time = self.travelling.lock().await;
        if self.loading(aux) {
            return false;
        }
        let changes = {
            let d = self.desk();
            let ready = d.connected && d.epoch == epoch && d.aux(aux).is_some_and(|a| a.fresh);
            let Some(sends) = d.meant(aux).filter(|_| ready) else { return false };
            self.history().entry(aux).or_default().travel(epoch, to, &sends, may_load)
        };
        let Some(changes) = changes else { return false };
        self.emit(Ev::Steps(aux));
        let done = self.write_many(epoch, aux, &changes, &mut Rows::new()).await;
        if done && changes.len() > MANY {
            self.look_again(aux).await;
        }
        done
    }

    /// In portions the desk can follow. `rows` is what is different now, also if it stopped half way.
    async fn write_many(&self, epoch: u64, aux: Key, changes: &[(Key, Change)], rows: &mut Rows) -> bool {
        for part in changes.chunks(MANY) {
            let Some((written, new)) = self.apply(epoch, aux, |_| part.to_vec()) else { return false };
            history::absorb(rows, new);
            written.iter().for_each(|k| self.note_move(aux, *k, true));
            if changes.len() > MANY {
                tokio::time::sleep(Duration::from_millis(15)).await;
            }
        }
        true
    }
    /// So much at once: look whether all of it has arrived.
    async fn look_again(&self, aux: Key) {
        tokio::time::sleep(Duration::from_millis(350)).await;
        self.forget_pending(aux);
        let _ = self.refresh(aux).await;
    }

    /// These sources to silence and to the middle, as one step that can be taken back.
    pub async fn reset(&self, epoch: u64, aux: Key, srcs: &[Key]) -> bool {
        let _one_at_a_time = self.travelling.lock().await;
        if self.loading(aux) {
            return false;
        }
        self.end_solos(|a, _| a == aux);
        let changes = {
            let d = self.desk();
            let ready = d.connected && d.epoch == epoch && d.aux(aux).is_some_and(|a| a.fresh);
            let Some(sends) = d.meant(aux).filter(|_| ready) else { return false };
            crate::mix::reset(&sends, srcs)
        };
        let mut rows = Rows::new();
        let done = self.write_many(epoch, aux, &changes, &mut rows).await;
        if self.desk().epoch == epoch {
            self.record(epoch, aux, Kind::Reset, srcs, rows);
        }
        if done && changes.len() > MANY {
            self.look_again(aux).await;
        }
        done
    }

    // ─── Listening to a single channel ──────────────────────────────────────

    fn loading(&self, aux: Key) -> bool {
        self.moved.lock().unwrap().as_ref().is_some_and(|(a, _)| *a == aux)
    }
    /// As long as `by` says so again and again.
    pub fn solo(&self, epoch: u64, aux: Key, srcs: &[Key], by: u64) -> bool {
        let mut d = self.desk();
        if !d.connected || d.epoch != epoch || self.loading(aux) || self.stopping.load(Ordering::Relaxed) {
            return false;
        }
        let Some(msgs) = d.start_solo(aux, srcs, by, |all| self.note_solos(all)) else { return false };
        self.send(msgs);
        true
    }
    pub fn end_solos(&self, which: impl Fn(Key, u64) -> bool) {
        self.desk().let_go(which);
        self.settle_solos();
    }
    /// Called a few times per second: a phone may be gone without a word.
    pub fn settle_solos(&self) {
        let mut d = self.desk();
        let msgs = d.settle_solos();
        self.send(msgs);
        self.note_solos(&d.solos);
    }
    /// Only call it with the desk locked, so that the newest state is stored last. False if it could not be stored.
    fn note_solos(&self, solos: &Solos) -> bool {
        let Ok(now) = serde_json::to_string(solos) else { return false };
        let mut noted = self.solos_noted.lock().unwrap_or_else(|e| e.into_inner());
        if *noted != now {
            if let Err(e) = self.db.set_setting(SOLOS, &now) {
                tracing::warn!("could not note the levels of those who listen to a single channel: {e}");
                return false;
            }
            *noted = now;
        }
        true
    }
    /// Waits for a mix that is just being loaded, and keeps others from starting until the server has stopped.
    pub async fn no_more_loading(&self) -> Option<tokio::sync::MutexGuard<'_, ()>> {
        tokio::time::timeout(Duration::from_secs(5), self.recalling.lock()).await.ok()
    }
    /// The server is about to stop: nobody may be left with a mix that is pulled down.
    pub async fn stop_solos(&self) {
        self.stopping.store(true, Ordering::Relaxed);
        self.end_solos(|_, _| true);
        let until = Instant::now() + Duration::from_secs(2);
        while !self.desk().solos.is_empty() && Instant::now() < until {
            tokio::time::sleep(Duration::from_millis(50)).await;
            self.settle_solos();
        }
    }

    // ─── The headphones of the desk ─────────────────────────────────────────

    /// The engineer looks into this mix and wants to hear it. Whoever comes last has the headphones.
    pub fn cue(&self, aux: Key, by: u64) {
        if self.stopping.load(Ordering::Relaxed) {
            return;
        }
        let mut d = self.desk();
        let mut cue = self.cue.lock().unwrap();
        let (new, msgs) = Cue::take(cue.take(), &mut d, aux, by);
        *cue = Some(new);
        self.send(msgs);
    }
    /// The engineer is through with this mix.
    pub fn end_cue(&self, by: u64) {
        self.let_go_cue(by, Duration::ZERO);
        self.settle_cue();
    }
    /// The connection is gone. It ends a moment later, unless the engineer comes back.
    pub fn lost_cue(&self, by: u64) {
        self.let_go_cue(by, STAY);
    }
    fn let_go_cue(&self, by: u64, stay: Duration) {
        self.cue.lock().unwrap().iter_mut().filter(|c| c.by == by).for_each(|c| c.let_go(stay));
    }
    /// Called a few times per second.
    pub fn settle_cue(&self) {
        let mut d = self.desk();
        let mut cue = self.cue.lock().unwrap();
        let Some(c) = cue.as_mut() else { return };
        let (msgs, next) = c.settle(&mut d);
        self.send(msgs);
        if next == Next::Refused {
            tracing::warn!("the desk did not put the mix on its cue bus, is it set to solo in place?");
            self.emit(Ev::NoCue(c.by));
        }
        if next != Next::On {
            *cue = None;
        }
    }
    /// The server is about to stop: the desk would keep the solo.
    pub async fn stop_cue(&self) {
        self.stopping.store(true, Ordering::Relaxed);
        let msgs = {
            let mut d = self.desk();
            self.cue.lock().unwrap().take().map(|c| c.end(&mut d)).unwrap_or_default()
        };
        if !msgs.is_empty() {
            self.send(msgs);
            tokio::time::sleep(Duration::from_millis(100)).await; // until it is on its way
        }
    }

    fn note_move(&self, aux: Key, src: Key, phone: bool) {
        if let Some((a, moved)) = self.moved.lock().unwrap().as_mut()
            && *a == aux
        {
            *moved.entry(src).or_default() |= phone;
        }
    }

    pub fn mute_group(&self, epoch: u64, aux: Key, srcs: &[Key], on: bool) -> bool {
        let mut guard = self.group_muted.lock().unwrap();
        if guard.0 != epoch {
            *guard = (epoch, HashSet::new());
        }
        let memory = &mut guard.1;
        let set = |k: &Key| (*k, Change { on: Some(on), ..Default::default() });
        self.modify(epoch, aux, Kind::Switch, srcs, |sends| {
            let known = |k: &&Key| sends.contains_key(k);
            if !on {
                let hit: Vec<_> = srcs.iter().filter(known).filter(|k| sends[k].on).collect();
                if hit.is_empty() {
                    return vec![]; // a second tap must not forget what the first one switched off
                }
                srcs.iter().for_each(|k| {
                    memory.remove(&(aux, *k));
                });
                memory.extend(hit.iter().map(|k| (aux, **k)));
                return hit.into_iter().map(set).collect();
            }
            let mut back: Vec<_> = srcs.iter().filter(known).filter(|k| memory.remove(&(aux, **k))).collect();
            if back.is_empty() {
                back = srcs.iter().filter(known).filter(|k| sends[k].level > crate::mix::FLOOR).collect();
            }
            back.into_iter().map(set).collect()
        })
    }

    pub fn write_master(&self, aux: Key, gain: Option<f64>, mute: Option<bool>) {
        let gain = gain.map(|g| g.min(self.config().max_master));
        let mut d = self.desk();
        if d.connected {
            let m = d.write_master(aux, gain, mute);
            self.send(m);
        }
        drop(d);
        self.emit(Ev::Master(aux));
    }
    pub fn write_eq(&self, aux: Key, band: i32, freq: Option<f64>, gain: Option<f64>, q: Option<f64>, on: Option<bool>) {
        let mut d = self.desk();
        if d.connected {
            let m = d.write_eq(aux, band, freq, gain, q, on);
            self.send(m);
        }
        drop(d);
        self.emit(Ev::Master(aux));
    }

    // ─── Stored mixes ───────────────────────────────────────────────────────

    /// The current mix with names, ready to store.
    pub fn capture(&self, aux: Key) -> Option<(Mix, String, String)> {
        let cfg = self.config();
        let d = self.desk();
        let a = d.aux(aux).filter(|a| a.fresh)?;
        Some((recall::capture(&d, &cfg, aux)?, a.name.clone(), d.session.clone()))
    }

    pub async fn save(&self, aux: Key, person: i64, name: &str, note: &str, over: Option<i64>) -> Result<i64, Fail> {
        self.refresh(aux).await?;
        let (mix, aux_name, session) = self.capture(aux).ok_or(Fail::NoAux)?;
        let key = aux.to_string();
        let p = NewPreset { person: Some(person), name, note, kind: "user", aux: &aux_name, aux_key: &key, session: &session, mix: &mix };
        let id = match over {
            Some(id) => self.db.overwrite_preset(id, &p).map(|_| id)?,
            None => self.db.add_preset(&p)?,
        };
        // What was changed before is in this one: it stays the newest, no last state on top of it.
        self.unsaved.lock().unwrap().retain(|p, u| *p != person || u.aux != aux);
        self.emit(Ev::Presets(person));
        Ok(id)
    }

    pub async fn preview(&self, aux: Key, mix: &Mix, load: Load<'_>) -> Result<Plan, Fail> {
        self.refresh(aux).await?;
        let cfg = self.config();
        let d = self.desk();
        load.plan(&d, &cfg, aux, mix).ok_or(Fail::NoAux)
    }

    /// Brings a stored mix onto an aux: backup, write, read back, repeat once what did not stick.
    pub async fn recall(&self, aux: Key, person: Option<i64>, mix: &Mix, load: Load<'_>) -> Result<Recalled, Fail> {
        let _one_at_a_time = self.recalling.lock().await;
        *self.moved.lock().unwrap() = Some((aux, HashMap::new()));
        self.end_solos(|a, _| a == aux);
        let epoch = self.desk().epoch;
        let mut rows = Rows::new();
        let r = self.recall_inner(aux, person, mix, load, &mut rows).await;
        // Also if it stopped half way.
        let kind = if matches!(load, Load::Undo) { Kind::Unload } else { Kind::Load };
        if self.desk().epoch == epoch {
            self.record(epoch, aux, kind, &[], rows);
        }
        *self.moved.lock().unwrap() = None;
        self.emit(Ev::Table(aux));
        if r.is_ok() {
            self.emit(Ev::Recalled(aux));
        }
        r
    }

    async fn recall_inner(&self, aux: Key, person: Option<i64>, mix: &Mix, load: Load<'_>, rows: &mut Rows) -> Result<Recalled, Fail> {
        self.refresh(aux).await?;
        let (now, aux_name, session) = self.capture(aux).ok_or(Fail::NoAux)?;
        let (plan, first, epoch) = {
            let cfg = self.config();
            let d = self.desk();
            let plan = load.plan(&d, &cfg, aux, mix).ok_or(Fail::NoAux)?;
            let first = recall::changes(&d, aux, &plan);
            (plan, first, d.epoch)
        };
        if !matches!(load, Load::Undo) {
            let key = aux.to_string();
            self.db.add_preset(&NewPreset { person, name: "", note: "", kind: "backup", aux: &aux_name, aux_key: &key, session: &session, mix: &now })?;
        }
        let moved = |k: &Key| self.moved.lock().unwrap().as_ref().and_then(|(_, m)| m.get(k).copied());
        let mut left = first.clone();
        for _ in 0..2 {
            for part in left.chunks(16) {
                // Whoever moves a fader while the mix is loading means it: that fader is theirs.
                let part: Vec<_> = part.iter().filter(|(k, _)| moved(k) != Some(true)).copied().collect();
                let (_, written) = self.apply(epoch, aux, |_| part).ok_or(Fail::Scene)?;
                history::absorb(rows, written);
                tokio::time::sleep(Duration::from_millis(15)).await;
            }
            tokio::time::sleep(Duration::from_millis(350)).await;
            self.forget_pending(aux);
            self.refresh(aux).await?;
            let d = self.desk();
            if d.epoch != epoch {
                return Err(Fail::Scene);
            }
            left = recall::changes(&d, aux, &plan).into_iter().filter(|(k, _)| moved(k) != Some(true)).collect();
            if left.iter().all(|(k, _)| moved(k).is_some()) {
                break; // everything arrived, or was changed at the desk since
            }
        }
        if !left.is_empty() {
            tracing::warn!("recall: {} sends differ: {left:?}", left.len());
        }
        Ok(Recalled { changed: first.len(), failed: left.into_iter().map(|(k, _)| k).collect() })
    }

    /// The next table is the truth, even for values we just wrote.
    fn forget_pending(&self, aux: Key) {
        self.desk().forget_pending(aux);
    }

    /// Remembers what a musician changed, so that it is stored as their last state. The mix is kept
    /// as it is now: a moment later there may be another scene or no desk at all.
    pub fn touched(&self, person: i64, aux: Key) {
        if let Some((mix, aux_name, session)) = self.capture(aux) {
            self.unsaved.lock().unwrap().insert(person, Unsaved { at: Instant::now(), aux, aux_name, session, mix });
        }
    }

    /// A mix was loaded: that is what the musician on this aux hears now.
    pub fn heard(&self, person: &Person, aux: Key) {
        let here = self.clients.lock().unwrap().values().any(|c| c.aux == Some(aux) && c.person.as_ref() == Some(&person.name));
        if here {
            self.touched(person.id, aux);
        }
    }

    /// Stores the last state of everybody who has not moved anything for `idle`.
    pub fn autosave(&self, idle: Duration) {
        self.store(|_, u| u.at.elapsed() >= idle);
    }
    /// Somebody leaves a mix: its last state is offered on the next aux, so it cannot wait.
    pub fn autosave_of(&self, person: i64) {
        self.store(|p, _| p == person);
    }
    fn store(&self, due: impl Fn(i64, &Unsaved) -> bool) {
        let mut saved = vec![];
        self.unsaved.lock().unwrap().retain(|person, u| {
            if !due(*person, u) {
                return true;
            }
            let key = u.aux.to_string();
            let p = NewPreset { person: Some(*person), name: "", note: "", kind: "auto", aux: &u.aux_name, aux_key: &key, session: &u.session, mix: &u.mix };
            match self.db.save_auto(&p) {
                Ok(()) => saved.push(*person),
                Err(e) => tracing::warn!("could not store the last state: {e}"),
            }
            !saved.contains(person)
        });
        saved.into_iter().for_each(|p| self.emit(Ev::Presets(p)));
    }

    // ─── Who is here ────────────────────────────────────────────────────────

    pub fn join(&self, c: Client) -> u64 {
        let id = self.next_client.fetch_add(1, Ordering::Relaxed);
        self.clients.lock().unwrap().insert(id, c);
        self.emit(Ev::World);
        id
    }
    pub fn leave(&self, id: u64) {
        self.clients.lock().unwrap().remove(&id);
        self.emit(Ev::World);
    }
    pub fn update_client(&self, id: u64, f: impl FnOnce(&mut Client)) {
        if let Some(c) = self.clients.lock().unwrap().get_mut(&id) {
            f(c);
        }
        self.emit(Ev::World);
    }
}
