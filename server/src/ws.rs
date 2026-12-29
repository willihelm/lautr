//! Live connection of a web client: sends the mix and every change, takes fader moves.

use crate::api::can_edit;
use crate::app::{App, Client, Ev};
use crate::config::is_in_ear;
use crate::cue::CONFIRM;
use crate::db::Device;
use crate::desk::{Aux, Change, Desk, FORMAT_MONO, FORMAT_NX, FORMAT_STEREO, Key, METER_FLOOR, Send};
use crate::history::{Kind, To};
use crate::mix::{self, Grip};
use axum::extract::ws::{Message, WebSocket};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::broadcast::error::RecvError;

#[derive(Debug, Deserialize)]
struct Cmd {
    /// Our clock (ms) as last heard by the client. Tells how old its picture of the mix was, and
    /// so finds taps that were stuck in a bad Wi-Fi connection: those must not all arrive at once.
    s: Option<u64>,
    /// The state of the desk the client was looking at, see `Desk::epoch`.
    e: Option<u64>,
    #[serde(flatten)]
    m: In,
}
/// Older than this a command is not carried out any more.
const TOO_OLD: u64 = 1200;

#[derive(Debug, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
enum In {
    /// `guest`: the engineer looks into somebody's mix, nothing is stored for a person.
    /// `session`: the show file this aux number belongs to.
    /// `cue`: the engineer wants to hear it on the headphones of the desk.
    Bind { aux: Option<Key>, #[serde(default)] guest: bool, #[serde(default)] session: String, #[serde(default)] cue: bool },
    Set { c: BTreeMap<Key, SetSend> },
    Plus {
        srcs: Vec<Key>,
        /// Repeated by a finger that stays on the button.
        #[serde(default)]
        held: bool,
    },
    Minus { srcs: Vec<Key> },
    /// A group fader was touched …
    Grip { srcs: Vec<Key> },
    /// … and moved so that its loudest member sits at this level.
    Move { level: f64 },
    Group { srcs: Vec<Key>, on: bool },
    /// These to silence and to the middle.
    Reset { srcs: Vec<Key> },
    Master { gain: Option<f64>, mute: Option<bool> },
    Eq { band: i32, freq: Option<f64>, gain: Option<f64>, q: Option<f64>, on: Option<bool> },
    Undo,
    Redo,
    /// To the state right after this step, null = before all of them.
    Jump { after: Option<u64> },
    /// Everything else silent while the finger stays there. Repeated by the client, empty = over.
    Solo { srcs: Vec<Key> },
    /// Ask the desk for master and EQ.
    Probe,
    /// The engineer looks at all monitors at once, see `board`.
    Watch { on: bool },
}

#[derive(Debug, Deserialize)]
struct SetSend {
    level: Option<f64>,
    on: Option<bool>,
    pan: Option<f64>,
    width: Option<f64>,
}

fn row(s: &Send) -> Value {
    json!([s.level, s.on, s.pan, s.width])
}
fn master(d: &Desk, a: &Aux) -> Value {
    let solo = a.key.is_some_and(|k| d.is_soloed(k));
    json!({ "t": "master", "aux": a.key, "gain": a.gain, "mute": a.mute, "solo": solo, "eq": a.eq, "curve": a.eq_curve, "cut": a.cut_curve })
}

fn kind(a: &Aux) -> Option<&'static str> {
    match a.format {
        FORMAT_NX => Some("nx"),
        FORMAT_STEREO => Some("stereo"),
        FORMAT_MONO => Some("mono"),
        _ => None, // not read yet
    }
}

/// Everything about desk and session that is not a fader.
fn world(app: &App, dev: &Device) -> Value {
    let cfg = app.config();
    let clients = app.clients.lock().unwrap().clone();
    let d = app.desk();
    let auxes: Vec<_> = d
        .listed()
        .into_iter()
        .filter_map(|a| {
            let key = a.key?;
            let users: BTreeSet<_> = clients.values().filter(|c| c.aux == Some(key) && c.device != dev.id).filter_map(|c| c.person.clone()).collect();
            let hidden: Vec<_> = d.tracks.keys().filter(|k| d.hidden(key, **k)).collect();
            Some(json!({ "key": key, "name": a.name, "kind": kind(a), "mix": cfg.is_mix_aux(key), "in_ear": is_in_ear(&a.name), "users": users, "hidden": hidden }))
        })
        .collect();
    let tracks: BTreeMap<_, _> = d.tracks.iter().filter(|(k, _)| matches!(k.0, 0 | 1 | 2 | 8 | 12 | 25)).collect();
    json!({
        "t": "world",
        "desk": { "connected": d.connected, "host": d.host, "version": d.version, "session": d.session, "scene": d.scene, "locked": d.locked },
        "me": { "locked": dev.locked, "admin": dev.admin, "person": dev.person },
        "auxes": auxes,
        "tracks": tracks,
        "cfg": cfg,
        "demo": app.demo,
        "server": crate::update::VERSION,
    })
}

/// Master and signal of every aux: level, mute, dB.
fn board(app: &App) -> Value {
    let d = app.desk();
    let all: BTreeMap<_, _> = d.auxes.iter().filter_map(|a| Some((a.key?, json!([a.gain, a.mute, d.signal(a.key?)])))).collect();
    json!({ "t": "board", "a": all })
}

/// `reset`: the client shows something we did not carry out, it has to drop what it is doing.
fn table(app: &App, aux: Key, reset: bool) -> Vec<Value> {
    let d = app.desk();
    let (Some(a), Some(meant)) = (d.aux(aux).filter(|a| a.fresh), d.meant(aux)) else { return vec![] };
    let sends: BTreeMap<_, _> = meant.iter().map(|(k, s)| (k, row(s))).collect();
    vec![json!({ "t": "mix", "aux": aux, "e": d.epoch, "reset": reset, "sends": sends }), master(&d, a)]
}

/// What a client wants to see.
#[derive(Clone)]
struct Place {
    aux: Key,
    guest: bool,
    session: String,
    cue: bool,
}

struct Conn {
    app: Arc<App>,
    dev: Device,
    id: u64,
    aux: Option<Key>,
    /// Asked for, but the desk is not there yet.
    wanted: Option<Place>,
    /// The show file `aux` belongs to.
    session: String,
    guest: bool,
    grip: Option<(u64, Vec<Key>, Grip)>,
    watch: bool,
    /// What the client shows on its meters, to send only what is different.
    meters: BTreeMap<Key, i32>,
    started: Instant,
}

pub async fn serve(app: Arc<App>, dev: Device, mut ws: WebSocket) {
    let mut events = app.events.subscribe();
    let person = dev.person.as_ref().map(|p| p.name.clone());
    let id = app.join(Client { device: dev.id, person, aux: None });
    let mut c = Conn { app: app.clone(), dev, id, aux: None, wanted: None, session: String::new(), guest: false, grip: None, watch: false, meters: BTreeMap::new(), started: Instant::now() };
    let _ = app.db.seen(c.dev.id);

    let mut tick = tokio::time::interval(Duration::from_millis(40));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let (mut n, mut new_world, mut new_table, mut new_master, mut new_steps) = (0u32, true, false, false, false);
    let mut reset = false;
    let mut dirty: BTreeSet<Key> = BTreeSet::new();
    let mut alive = 0u32; // ticks since we last heard from the client

    loop {
        tokio::select! {
            m = ws.recv() => {
                alive = 0;
                match m {
                    Some(Ok(Message::Text(t))) => match serde_json::from_str::<Cmd>(&t) {
                        Ok(Cmd { m: In::Bind { aux, guest, session, cue }, .. }) => {
                            c.bind(aux.map(|aux| Place { aux, guest, session, cue }));
                            new_table = true;
                            dirty.clear();
                        }
                        Ok(Cmd { m: In::Watch { on }, .. }) => c.watch = on,
                        Ok(m) => if !c.handle(m) {
                            (new_table, reset) = (true, true);
                        }
                        Err(e) => tracing::debug!("message not understood: {e}"),
                    },
                    Some(Ok(Message::Close(_)) | Err(_)) | None => break,
                    Some(Ok(_)) => {}
                }
            }
            e = events.recv() => match e {
                Ok(Ev::World) => new_world = true,
                Ok(Ev::Table(a)) if c.aux == Some(a) => new_table = true,
                Ok(Ev::Send(a, s)) if c.aux == Some(a) => { dirty.insert(s); }
                Ok(Ev::Master(a)) if c.aux == Some(a) => new_master = true,
                Ok(Ev::Steps(a)) if c.aux == Some(a) => new_steps = true,
                Ok(Ev::Presets(p)) if c.dev.person.as_ref().is_some_and(|x| x.id == p) => {
                    if ws.send(text(&json!({ "t": "presets" }))).await.is_err() { break }
                }
                Ok(Ev::Recalled(a)) if c.aux == Some(a) => {
                    if ws.send(text(&json!({ "t": "recalled" }))).await.is_err() { break }
                }
                Ok(Ev::NoCue(by)) if by == id => {
                    if ws.send(text(&json!({ "t": "no_cue" }))).await.is_err() { break }
                }
                Ok(_) => {}
                Err(RecvError::Lagged(_)) => (new_world, new_table) = (true, true),
                Err(RecvError::Closed) => break,
            },
            _ = tick.tick() => {
                n = n.wrapping_add(1);
                alive += 1;
                let mut out = vec![];
                // The aux numbers of another show file mean something else.
                let session = app.desk().session.clone();
                if c.aux.is_some() && c.session != session {
                    c.bind(None);
                }
                if n % 6 == 0 {
                    out.push(json!({ "t": "tick", "s": c.now() }));
                    if c.watch && c.dev.admin {
                        out.push(board(&app));
                    }
                }
                if new_world && n % 5 == 1 {
                    new_world = false;
                    // Lock, admin and person may have changed meanwhile.
                    match app.db.device(&c.dev.token) {
                        Ok(Some(d)) => c.dev = d,
                        Ok(None) => break,
                        Err(e) => tracing::warn!("device lookup failed: {e}"),
                    }
                    if let Some(w) = c.wanted.take() {
                        c.bind(Some(w));
                        new_table = true;
                    }
                    out.push(world(&app, &c.dev));
                }
                if let Some(aux) = c.aux {
                    if new_table {
                        let t = table(&app, aux, reset);
                        if !t.is_empty() {
                            (new_table, new_master, new_steps, reset) = (false, false, true, false);
                            dirty.clear();
                        }
                        out.extend(t);
                    } else if !dirty.is_empty() {
                        let d = app.desk();
                        if let Some(sends) = d.meant(aux) {
                            let s: BTreeMap<_, _> = std::mem::take(&mut dirty).into_iter().filter_map(|k| Some((k, row(sends.get(&k)?)))).collect();
                            out.push(json!({ "t": "sends", "aux": aux, "s": s }));
                        }
                    }
                    if new_master {
                        new_master = false;
                        let d = app.desk();
                        out.extend(d.aux(aux).map(|a| master(&d, a)));
                    }
                    // A fader that moves changes its step all the time.
                    if new_steps && n % 5 == 0 {
                        new_steps = false;
                        let (undo, redo) = app.steps_around(aux);
                        out.push(json!({ "t": "steps", "aux": aux, "undo": undo, "redo": redo }));
                    }
                    if n % 3 == 0 {
                        out.extend(c.new_meters(aux));
                    }
                }
                let mut gone = false;
                for v in out {
                    gone |= send(&mut ws, text(&v)).await.is_err();
                }
                if n % 125 == 0 {
                    gone |= send(&mut ws, Message::Ping(Default::default())).await.is_err();
                }
                if gone || alive > 750 { break } // 30 s without a sign of life
            }
        }
    }
    app.end_solos(|_, by| by == id);
    app.lost_cue(id);
    let _ = app.db.seen(c.dev.id); // until when, not only since when
    app.leave(id);
}

async fn send(ws: &mut WebSocket, m: Message) -> Result<(), ()> {
    match tokio::time::timeout(Duration::from_secs(5), ws.send(m)).await {
        Ok(Ok(())) => Ok(()),
        _ => Err(()),
    }
}
fn text(v: &Value) -> Message {
    Message::Text(v.to_string().into())
}

impl Conn {
    fn now(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }

    fn bind(&mut self, to: Option<Place>) {
        let cfg = self.app.config();
        let before = self.aux.take();
        self.app.end_solos(|_, by| by == self.id);
        self.meters.clear();
        (self.grip, self.wanted, self.guest) = (None, None, false);
        let mut found = None;
        let cue = to.as_ref().is_some_and(|p| p.cue);
        if let Some(p) = to {
            let d = self.app.desk();
            let other_show = !p.session.is_empty() && !d.session.is_empty() && p.session != d.session;
            match d.aux(p.aux) {
                _ if other_show => {}
                Some(a) if self.dev.admin || cfg.is_mix_aux(p.aux) => {
                    found = Some((a.name.clone(), a.fresh));
                    (self.aux, self.guest, self.session) = (Some(p.aux), p.guest && self.dev.admin, d.session.clone());
                }
                // After a start of the server the phones are often back before the desk.
                None => self.wanted = Some(p),
                _ => {}
            }
        }
        match self.aux.filter(|_| cue && self.guest) {
            Some(aux) => {
                self.app.cue(aux, self.id);
                let app = self.app.clone();
                tokio::spawn(async move {
                    tokio::time::sleep(CONFIRM).await;
                    app.settle_cue(); // not a moment later than necessary
                });
            }
            None => self.app.end_cue(self.id),
        }
        if self.aux.is_none() && before.is_none() {
            return; // still waiting: nothing to tell anybody
        }
        if let (true, Some(p)) = (before.is_some() && before != self.aux, &self.dev.person) {
            self.app.autosave_of(p.id);
        }
        let person = if self.guest { None } else { self.dev.person.as_ref().map(|p| p.name.clone()) };
        self.app.update_client(self.id, |c| {
            c.aux = self.aux;
            c.person = person;
        });
        let (Some(key), Some((name, fresh))) = (self.aux, found) else { return };
        let _ = self.app.probe.try_send(key); // the engineer may have hidden channels since
        if !self.guest {
            let _ = self.app.db.set_device_aux(self.dev.id, &name);
        }
        if !fresh {
            let app = self.app.clone();
            tokio::spawn(async move { app.refresh(key).await.ok() });
        }
    }

    /// The meters that moved, none while there is no signal.
    fn new_meters(&mut self, aux: Key) -> Option<Value> {
        let mut now = self.app.desk().meters(aux);
        now.retain(|k, v| self.meters.get(k).copied().unwrap_or(METER_FLOOR) != *v);
        self.meters.extend(&now);
        (!now.is_empty()).then(|| json!({ "t": "meters", "aux": aux, "m": now }))
    }

    /// False if the command was not carried out because the client is behind.
    fn handle(&mut self, cmd: Cmd) -> bool {
        let Some(aux) = self.aux else { return false };
        let app = self.app.clone();
        if let In::Probe = cmd.m {
            let _ = app.probe.try_send(aux);
            return true;
        }
        // Letting go always counts, no matter how late it comes.
        if matches!(&cmd.m, In::Solo { srcs } if srcs.is_empty()) {
            app.end_solos(|_, by| by == self.id);
            return true;
        }
        let cfg = app.config();
        if !can_edit(&app, &cfg, &self.dev) {
            return false;
        }
        let Some(e) = cmd.e.filter(|e| *e == app.desk().epoch) else { return false };
        if cmd.s.is_none_or(|s| self.now().saturating_sub(s) > TOO_OLD) {
            return false;
        }
        let done = match cmd.m {
            In::Set { c } => {
                let srcs: Vec<Key> = c.keys().copied().collect();
                let kind = if c.values().all(|s| s.on.is_some()) { Kind::Switch } else { Kind::Drag };
                let c = c.into_iter().map(|(k, s)| {
                    let level = s.level.map(|l| l.min(cfg.max_level));
                    (k, Change { level, on: s.on, pan: s.pan, width: s.width })
                });
                app.modify(e, aux, kind, &srcs, |_| c.collect())
            }
            In::Plus { srcs, held } => {
                let plus = if held { mix::plus_held } else { mix::plus };
                app.modify(e, aux, Kind::Tap, &srcs, |s| plus(s, &srcs, cfg.step, cfg.plus_limit()))
            }
            In::Minus { srcs } => app.modify(e, aux, Kind::Tap, &srcs, |s| mix::minus(s, &srcs, cfg.step)),
            In::Grip { srcs } => {
                let d = app.desk();
                let sends = d.aux(aux).filter(|a| a.fresh).and_then(|_| d.meant(aux));
                self.grip = sends.map(|s| (e, srcs.clone(), Grip::take(&s, &srcs)));
                return self.grip.is_some();
            }
            In::Move { level } => match &self.grip {
                Some((at, srcs, g)) if *at == e => app.modify(e, aux, Kind::Group, srcs, |_| g.moved(level, cfg.max_level)),
                _ => false,
            },
            In::Group { srcs, on } => app.mute_group(e, aux, &srcs, on),
            In::Master { gain, mute } => {
                app.write_master(aux, gain, mute);
                return true;
            }
            In::Eq { band, freq, gain, q, on } => {
                app.write_eq(aux, band, freq, gain, q, on);
                return true;
            }
            In::Solo { srcs } => return app.solo(e, aux, &srcs, self.id),
            In::Reset { srcs } => {
                let person = self.dev.person.as_ref().filter(|_| !self.guest).map(|p| p.id);
                tokio::spawn(async move {
                    if app.reset(e, aux, &srcs).await
                        && let Some(p) = person
                    {
                        app.touched(p, aux);
                    }
                });
                return true;
            }
            In::Undo | In::Redo | In::Jump { .. } => {
                let to = match cmd.m {
                    In::Undo => To::Back,
                    In::Redo => To::Forward,
                    In::Jump { after } => To::After(after),
                    _ => return false,
                };
                let may_load = self.dev.admin || !cfg.recall_locked;
                let person = self.dev.person.as_ref().filter(|_| !self.guest).map(|p| p.id);
                tokio::spawn(async move {
                    if app.travel(e, aux, to, may_load).await
                        && let Some(p) = person
                    {
                        app.touched(p, aux);
                    }
                });
                return true;
            }
            In::Bind { .. } | In::Probe | In::Watch { .. } => true,
        };
        if let (true, Some(p), false) = (done, &self.dev.person, self.guest) {
            app.touched(p.id, aux);
        }
        done
    }
}
