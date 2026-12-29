//! What we know about the desk: tracks, aux buses and every send, kept live from its messages.

use crate::osc::{Arg, Msg};
use crate::solo::Solos;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::fmt;
use std::str::FromStr;
use std::time::{Duration, Instant};

pub const MINUS_INF: f64 = -144.0;
/// One leg: level and on, the desk sends no pan and no width at all.
pub const FORMAT_MONO: i32 = 100;
pub const FORMAT_STEREO: i32 = 101;
pub const FORMAT_NX: i32 = 103;
/// Group of the FX buses.
const FX: i32 = 2;
/// What goes to the headphones, as the target of an assignment.
const CUE: i32 = 7;

/// Track address on the desk: (group, index), both 0-based. Written as "0.17" in JSON.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Key(pub i32, pub i32);

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.0, self.1)
    }
}
impl FromStr for Key {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        let bad = || format!("bad track key {s:?}");
        let (g, i) = s.split_once('.').ok_or_else(bad)?;
        Ok(Key(g.parse().map_err(|_| bad())?, i.parse().map_err(|_| bad())?))
    }
}
impl Serialize for Key {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}
impl<'de> Deserialize<'de> for Key {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        String::deserialize(d)?.parse().map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Track {
    pub name: String,
    /// "#rrggbb" as shown on the desk.
    pub color: String,
    /// Number of the color in the LV1 palette.
    pub color_id: i32,
    pub stereo: bool,
    /// Link DCAs this track belongs to (bit n = track 12.n).
    pub links: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Send {
    pub level: f64,
    pub on: bool,
    pub pan: f64,
    pub width: f64,
}

impl Default for Send {
    fn default() -> Self {
        Self { level: MINUS_INF, on: false, pan: 0.0, width: 1.0 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct EqBand {
    pub freq: f64,
    pub gain: f64,
    /// As written on the screen of LV1, 0.05 to 6.5. The desk reports it in another unit, see `q_from_desk`.
    pub q: f64,
    pub on: bool,
}

/// The desk takes the real Q but reports 0 to 1000 on a log scale.
fn q_from_desk(v: f64) -> f64 {
    (5.0 * 130f64.powf(v / 1000.0)).round() / 100.0
}

#[derive(Debug, Clone, Default)]
pub struct Aux {
    pub key: Option<Key>,
    pub name: String,
    pub format: i32,
    pub sends: BTreeMap<Key, Send>,
    /// Parts of the send table that arrived since the last request.
    pub seen: u8,
    /// The levels are what the desk has now. Not so after a scene, a new show file or a lost
    /// connection until the table was read again: nobody may move a fader from an old value.
    pub fresh: bool,
    /// Aux master fader. None until the desk has told us.
    pub gain: Option<f64>,
    pub mute: Option<bool>,
    pub eq: BTreeMap<i32, EqBand>,
    /// What the EQ and the low / high cut do, as drawn by the desk (so with Q and filter types): dB at
    /// evenly spaced points from 16 Hz to 21357 Hz on a log scale. Empty = flat.
    pub eq_curve: Vec<f64>,
    pub cut_curve: Vec<f64>,
}

const SEEN_LEVEL: u8 = 1;
const SEEN_ON: u8 = 2;
const SEEN_PAN: u8 = 4;
const SEEN_WIDTH: u8 = 8;

impl Aux {
    pub fn loaded(&self) -> bool {
        let need = SEEN_LEVEL | SEEN_ON | if self.mono() { 0 } else { SEEN_PAN | SEEN_WIDTH };
        self.seen & need == need
    }
    pub fn mono(&self) -> bool {
        self.format == FORMAT_MONO
    }
    pub fn nx(&self) -> bool {
        self.format == FORMAT_NX
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Field {
    Level,
    On,
    Pan,
    Width,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Change {
    pub level: Option<f64>,
    pub on: Option<bool>,
    pub pan: Option<f64>,
    pub width: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// Names, colors, aux list, connection.
    World,
    /// The list of auxes changed: all send tables have to be read again.
    AuxList,
    Scene,
    Table(Key),
    Send(Key, Key),
    Master(Key),
}

#[derive(Debug, Default)]
pub struct Desk {
    /// Changes whenever all levels may have changed at once. Commands and plans made before are void.
    pub epoch: u64,
    /// A scene is being loaded: tables that arrive now may still show the old one.
    pub settling: bool,
    pub connected: bool,
    pub host: String,
    pub version: String,
    pub session: String,
    pub scene: String,
    pub locked: bool,
    pub tracks: BTreeMap<Key, Track>,
    /// In the order the send messages use (FX buses first, then monitors).
    pub auxes: Vec<Aux>,
    /// Channels hidden for MyMon in eMotion, as the desk sends it: rows of 128 bits, see `hidden`.
    mymon_hidden: Vec<u8>,
    /// Signal of every track in dB, the louder side of stereo ones, and when the desk last told us.
    meters: HashMap<Key, f64>,
    meters_at: Option<Instant>,
    /// Values we wrote and the desk has not echoed yet, so that a late echo does not
    /// overwrite a newer value (important while someone taps + quickly).
    inflight: HashMap<(Key, Key, Field), VecDeque<(Instant, f64)>>,
    /// Per aux: a musician listens to a single channel right now, see solo.rs.
    pub solos: Solos,
    /// Tracks with the solo button of the desk on. None until it has told us.
    soloed: Option<BTreeSet<Key>>,
    /// What the desk has put on its cue bus since we are connected.
    cued: BTreeSet<Key>,
}

/// Bytes per row in `/CP/UpdateHiddenChannels`, and how many inputs a row starts with.
const ROW: usize = 16;
const INPUTS: i32 = 80;

/// So long the desk may take to confirm what we wrote.
pub const ECHO_TIME: Duration = Duration::from_millis(1000);

/// Quieter than this a meter shows nothing.
pub const METER_FLOOR: i32 = -60;
/// How fast a meter falls, in dB per second. The phones only get a value now and then, so peaks have to stay a moment.
const METER_FALL: f64 = 24.0;
/// Without news for this long a meter would show something old.
const METER_TIME: Duration = Duration::from_secs(2);

pub fn round1(v: f64) -> f64 {
    let r = (v * 10.0).round() / 10.0;
    if r == 0.0 { 0.0 } else { r }
}

/// An angle in the desk's range: above -180, up to 180.
pub fn wrap(deg: f64) -> f64 {
    let d = round1((deg + 180.0).rem_euclid(360.0) - 180.0);
    if d <= -180.0 { 180.0 } else { d }
}

impl Desk {
    pub fn aux(&self, key: Key) -> Option<&Aux> {
        self.auxes.iter().find(|a| a.key == Some(key))
    }
    fn aux_mut(&mut self, key: Key) -> Option<&mut Aux> {
        self.auxes.iter_mut().find(|a| a.key == Some(key))
    }
    pub fn aux_index(&self, key: Key) -> Option<i32> {
        self.auxes.iter().position(|a| a.key == Some(key)).map(|i| i as i32)
    }
    /// The auxes in the order for people, as in MyMon: the FX buses, first in the numbers of the desk, come last.
    pub fn listed(&self) -> Vec<&Aux> {
        let mut v: Vec<&Aux> = self.auxes.iter().collect();
        v.sort_by_key(|a| a.key.is_some_and(|k| k.0 == FX));
        v
    }
    pub fn track_name(&self, key: Key) -> &str {
        self.tracks.get(&key).map(|t| t.name.as_str()).unwrap_or("")
    }

    /// Did the engineer hide this input for MyMon on this aux? The first row counts for every aux,
    /// a bit in the row of the aux turns it around for that aux.
    pub fn hidden(&self, aux: Key, src: Key) -> bool {
        // Where groups and FX buses are in a row is not known yet.
        if src.0 != 0 || !(0..INPUTS).contains(&src.1) {
            return false;
        }
        let bit = |row: usize| self.mymon_hidden.get(row * ROW + src.1 as usize / 8).is_some_and(|b| b >> (src.1 % 8) & 1 == 1);
        bit(0) != self.aux_index(aux).is_some_and(|n| bit(n as usize + 1))
    }

    pub fn soloed(&self) -> Option<&BTreeSet<Key>> {
        self.soloed.as_ref()
    }
    pub fn is_soloed(&self, key: Key) -> bool {
        self.soloed.as_ref().is_some_and(|s| s.contains(&key))
    }
    pub fn on_cue(&self, key: Key) -> bool {
        self.cued.contains(&key)
    }
    fn set_soloed(&mut self, key: Key, on: bool) {
        let s = self.soloed.get_or_insert_default();
        if on { s.insert(key) } else { s.remove(&key) };
    }
    /// The solo button of the desk, for the headphones of the engineer.
    pub fn write_solo(&mut self, key: Key, on: bool) -> Msg {
        self.set_soloed(key, on);
        Msg::new("/Set/Solo", vec![Arg::I(key.0), Arg::I(key.1), Arg::I(on as i32)])
    }

    /// Signal of the channels of this aux and of the aux itself, in whole dB from `METER_FLOOR`.
    pub fn meters(&self, aux: Key) -> BTreeMap<Key, i32> {
        let Some(a) = self.aux(aux) else { return BTreeMap::new() };
        a.sends.keys().filter(|k| !self.hidden(aux, **k)).chain([&aux]).map(|k| (*k, self.signal(*k))).collect()
    }
    /// Signal of one track in whole dB, `METER_FLOOR` if there is none.
    pub fn signal(&self, key: Key) -> i32 {
        let live = self.meters_at.is_some_and(|t| t.elapsed() < METER_TIME);
        self.meters.get(&key).filter(|_| live).map_or(METER_FLOOR, |v| v.clamp(METER_FLOOR as f64, 20.0).round() as i32)
    }

    /// Count, then per track and side: group, index, side (0 or 1), dB.
    fn apply_meters(&mut self, m: &Msg) {
        let fall = self.meters_at.map_or(f64::INFINITY, |t| t.elapsed().as_secs_f64() * METER_FALL);
        let mut now: HashMap<Key, f64> = HashMap::new();
        for r in m.args.get(1..).unwrap_or_default().chunks_exact(4) {
            let [Arg::I(group), Arg::I(index), Arg::I(_), Arg::F(db)] = r else { continue };
            if db.is_finite() {
                let v = now.entry(Key(*group, *index)).or_insert(MINUS_INF);
                *v = v.max(*db as f64);
            }
        }
        for (k, v) in now {
            let old = self.meters.entry(k).or_insert(MINUS_INF);
            *old = v.max(*old - fall);
        }
        self.meters_at = Some(Instant::now());
    }

    /// Nothing we know about the sends is reliable any more.
    pub fn invalidate(&mut self) {
        self.epoch += 1;
        self.inflight.clear();
        for a in &mut self.auxes {
            (a.seen, a.fresh) = (0, false);
        }
    }

    pub fn begin_table(&mut self, key: Key) {
        if let Some(a) = self.aux_mut(key) {
            a.seen = 0;
        }
    }

    pub fn disconnected(&mut self) {
        (self.connected, self.settling) = (false, false);
        self.meters_at = None;
        self.soloed = None;
        self.cued.clear();
        self.invalidate();
    }

    /// True if this notification is only the echo of our own write.
    fn is_echo(&mut self, id: (Key, Key, Field), v: f64) -> bool {
        let Some(q) = self.inflight.get_mut(&id) else { return false };
        q.retain(|(t, _)| t.elapsed() < ECHO_TIME);
        let hit = q.iter().position(|(_, w)| (w - v).abs() < 0.051);
        match hit {
            Some(p) => {
                q.drain(..=p);
            }
            None => q.clear(), // somebody else moved it: their value wins
        }
        if q.is_empty() {
            self.inflight.remove(&id);
        }
        hit.is_some()
    }

    pub fn forget_pending(&mut self, aux: Key) {
        self.inflight.retain(|(a, _, _), _| *a != aux);
    }

    /// We wrote a level and the desk has not said yet that it is there.
    pub fn unconfirmed(&self, aux: Key, src: Key) -> bool {
        self.inflight.contains_key(&(aux, src, Field::Level))
    }
    /// The next table is the truth, even for values we just wrote.
    pub fn ask_again(&mut self, aux: Key) -> Vec<Msg> {
        self.forget_pending(aux);
        self.begin_table(aux);
        self.aux_index(aux).map(|n| Msg::new("/Get/Sends", vec![Arg::I(n)])).into_iter().collect()
    }

    fn pending(&self, id: (Key, Key, Field)) -> bool {
        self.inflight.get(&id).is_some_and(|q| q.iter().any(|(t, _)| t.elapsed() < ECHO_TIME))
    }

    /// Applies a change to our model and returns the messages for the desk.
    pub fn write_send(&mut self, aux: Key, src: Key, mut c: Change) -> Vec<Msg> {
        let Some(n) = self.aux_index(aux) else { return vec![] };
        let nx = self.auxes[n as usize].nx();
        if self.auxes[n as usize].mono() {
            (c.pan, c.width) = (None, None);
        }
        let Some(s) = self.auxes[n as usize].sends.get_mut(&src) else { return vec![] };
        let to = |addr: &str, v: Arg| Msg::new(addr, vec![Arg::I(src.0), Arg::I(src.1), Arg::I(n), v]);
        let mut out = vec![];
        let mut wrote = vec![];
        if let Some(v) = c.pan.filter(|v| v.is_finite()) {
            s.pan = if nx { wrap(round1(v)) } else { round1(v.clamp(-45.0, 45.0)) };
            out.push(to(if nx { "/Set/Aux/Send/PanNX" } else { "/Set/Aux/Send/Pan" }, Arg::D(s.pan)));
            wrote.push((Field::Pan, s.pan));
        }
        if let Some(v) = c.width.filter(|v| v.is_finite()) {
            s.width = (v.clamp(-1.0, 1.0) * 100.0).round() / 100.0;
            out.push(to(if nx { "/Set/Aux/Send/WidthNX" } else { "/Set/Aux/Send/Width" }, Arg::D(s.width)));
            wrote.push((Field::Width, s.width));
        }
        // Off before the level goes up, on only after the level is right.
        let was_inf = s.level <= MINUS_INF;
        let on_msg = c.on.map(|on| {
            s.on = on;
            wrote.push((Field::On, on as i32 as f64));
            to("/Set/Aux/Send/On", if on { Arg::T } else { Arg::Fa })
        });
        if c.on == Some(false) {
            out.extend(on_msg.clone());
        }
        if let Some(v) = c.level.filter(|v| v.is_finite()) {
            s.level = round1(v.clamp(MINUS_INF, 10.0));
            out.push(to("/Set/Aux/Send/Gain", Arg::D(s.level)));
            wrote.push((Field::Level, s.level));
        }
        // The desk switches a send on by itself when its level leaves -inf.
        if c.on == Some(true) || (c.on == Some(false) && was_inf && c.level.is_some()) {
            out.extend(on_msg);
        }
        for (f, v) in wrote {
            let q = self.inflight.entry((aux, src, f)).or_default();
            q.push_back((Instant::now(), v));
        }
        out
    }

    pub fn write_master(&mut self, aux: Key, gain: Option<f64>, mute: Option<bool>) -> Vec<Msg> {
        let Some(a) = self.aux_mut(aux) else { return vec![] };
        let mut out = vec![];
        if let Some(g) = gain.filter(|g| g.is_finite()) {
            let g = round1(g.clamp(MINUS_INF, 10.0));
            a.gain = Some(g);
            out.push(Msg::new("/Set/Track/Out/Gain", vec![Arg::I(aux.0), Arg::I(aux.1), Arg::D(g)]));
        }
        if let Some(m) = mute {
            a.mute = Some(m);
            out.push(Msg::new("/Set/Track/Out/Mute", vec![Arg::I(aux.0), Arg::I(aux.1), if m { Arg::T } else { Arg::Fa }]));
        }
        out
    }

    /// Only bands the desk has reported can be changed: we never write an EQ blind.
    pub fn write_eq(&mut self, aux: Key, band: i32, freq: Option<f64>, gain: Option<f64>, q: Option<f64>, on: Option<bool>) -> Vec<Msg> {
        let Some(b) = self.aux_mut(aux).and_then(|a| a.eq.get_mut(&band)) else { return vec![] };
        let to = |addr: &str, v: f64| Msg::new(addr, vec![Arg::I(aux.0), Arg::I(aux.1), Arg::I(band), Arg::D(v)]);
        let mut out = vec![];
        if let Some(f) = freq.filter(|f| f.is_finite()) {
            b.freq = f.clamp(16.0, 21357.0).round();
            out.push(to("/Set/EQ/Band/Freq", b.freq));
        }
        if let Some(g) = gain.filter(|g| g.is_finite()) {
            b.gain = round1(g.clamp(-18.0, 18.0));
            out.push(to("/Set/EQ/Band/Gain", b.gain));
        }
        if let Some(q) = q.filter(|q| q.is_finite()) {
            b.q = (q.clamp(0.05, 6.5) * 100.0).round() / 100.0;
            out.push(to("/Set/EQ/Band/Q", b.q));
        }
        if let Some(on) = on {
            b.on = on;
            out.push(Msg::new("/Set/EQ/Band/On", vec![Arg::I(aux.0), Arg::I(aux.1), Arg::I(band), if on { Arg::T } else { Arg::Fa }]));
        }
        out
    }

    /// Takes over one message from the desk.
    pub fn apply(&mut self, m: &Msg) -> Option<Event> {
        match m.addr.as_str() {
            "/Notify/ServiceVersion" => {
                self.version = m.str(0)?.trim_start_matches("v.").into();
                Some(Event::World)
            }
            "/Notify/CurrentSessionID" => {
                let id = m.str(0)?;
                if self.session != id {
                    self.session = id.into();
                    self.tracks.clear();
                    self.auxes.clear();
                    self.mymon_hidden.clear();
                    self.soloed = None;
                    self.cued.clear();
                    self.meters.clear();
                    self.settling = false;
                    self.invalidate();
                }
                Some(Event::World)
            }
            "/Set/Locked" => {
                self.locked = m.int(0)? != 0;
                Some(Event::World)
            }
            "/Notify/Scene/Name" => {
                self.scene = m.str(0)?.into();
                self.scene_loaded()
            }
            "/Notify/CurSceneIndex" => self.scene_loaded(),
            "/Aux/Tracks" => {
                let mut old: HashMap<Key, Aux> = std::mem::take(&mut self.auxes).into_iter().filter_map(|a| Some((a.key?, a))).collect();
                for at in (1..m.args.len()).step_by(3) {
                    let (Some(i), Some(g), Some(name)) = (m.int(at), m.int(at + 1), m.str(at + 2)) else { break };
                    let key = Key(g, i);
                    let mut a = old.remove(&key).unwrap_or_default();
                    a.key = Some(key);
                    a.name = name.into();
                    self.auxes.push(a);
                }
                Some(Event::AuxList)
            }
            "/Channels" => {
                let count = m.int(0)?.clamp(0, 1024) as usize;
                let mut soloed = BTreeSet::new();
                for n in 0..count {
                    let at = 1 + n * 19;
                    let (Some(name), Some(g), Some(i)) = (m.str(at), m.int(at + 1), m.int(at + 2)) else { break };
                    let key = Key(g, i);
                    if m.int(at + 5).is_some_and(|v| v != 0) {
                        soloed.insert(key);
                    }
                    let t = self.tracks.entry(key).or_default();
                    t.name = name.into();
                    t.stereo = m.int(at + 16) == Some(2);
                    if let Some(Arg::H(bits)) = m.args.get(at + 17) {
                        t.links = (bits & 0xffff) as u16; // the bits above are mute groups
                    }
                    if let Some(a) = self.aux_mut(key) {
                        a.gain = m.num(at + 3).map(round1);
                        a.mute = m.int(at + 6).map(|v| v != 0);
                    }
                }
                self.soloed = Some(soloed);
                Some(Event::World)
            }
            "/Notify/Track/Name" | "/Notify/TrackName" => {
                let key = Key(m.int(0)?, m.int(1)?);
                let name = m.str(2)?;
                self.tracks.entry(key).or_default().name = name.into();
                if let Some(a) = self.aux_mut(key) {
                    a.name = name.into();
                }
                Some(Event::World)
            }
            "/Notify/TrackColor" => {
                let t = self.tracks.entry(Key(m.int(0)?, m.int(1)?)).or_default();
                let c = |i| m.num(i).map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
                t.color_id = m.int(2)?;
                t.color = format!("#{:02x}{:02x}{:02x}", c(3)?, c(4)?, c(5)?);
                Some(Event::World)
            }
            "/CP/UpdateHiddenChannels" => {
                let Some(Arg::B(rows)) = m.args.get(1) else { return None };
                if m.int(0)? != 0 || rows.len() < ROW || rows.len() % ROW != 0 || self.mymon_hidden == *rows {
                    return None;
                }
                self.mymon_hidden = rows.clone();
                Some(Event::World)
            }
            "/Notify/StemFormatForSource" => {
                let key = Key(m.int(0)?, m.int(1)?);
                let f = m.int(2)?;
                let a = self.aux_mut(key)?;
                (a.format != f).then(|| a.format = f)?;
                Some(Event::World)
            }
            "/Notify/Track/Out/Gain" => {
                let key = Key(m.int(0)?, m.int(1)?);
                self.aux_mut(key)?.gain = Some(round1(m.num(2)?));
                Some(Event::Master(key))
            }
            "/Notify/Track/Out/Mute" => {
                let key = Key(m.int(0)?, m.int(1)?);
                self.aux_mut(key)?.mute = Some(m.int(2)? != 0);
                Some(Event::Master(key))
            }
            "/Notify/Solo" => {
                let key = Key(m.int(0)?, m.int(1)?);
                self.set_soloed(key, m.int(2)? != 0);
                self.aux(key).map(|_| Event::Master(key))
            }
            // Source, target, on or off.
            "/Notify/InternalAssign" if m.int(2) == Some(CUE) => {
                let key = Key(m.int(0)?, m.int(1)?);
                if m.int(4)? != 0 { self.cued.insert(key) } else { self.cued.remove(&key) };
                None
            }
            // Many times a second and for everybody: the web clients fetch them at their own pace.
            "/Notify/Meters" => {
                self.apply_meters(m);
                None
            }
            "/Notify/EQ/Graphs" => self.apply_graphs(m),
            a if a.starts_with("/Notify/EQ/Band/") => self.apply_eq(m),
            a if a.starts_with("/Notify/Sends") => self.apply_table(m),
            a if a.starts_with("/Notify/Aux/Send/") => self.apply_send(m),
            _ => None,
        }
    }

    fn scene_loaded(&mut self) -> Option<Event> {
        self.invalidate();
        self.settling = true;
        Some(Event::Scene)
    }

    fn apply_eq(&mut self, m: &Msg) -> Option<Event> {
        let (key, band) = (Key(m.int(0)?, m.int(1)?), m.int(2)?);
        // The last flag says whether this bus has the EQ at all.
        let valid = m.bool(4).unwrap_or(false);
        let a = self.aux_mut(key)?;
        if !valid {
            return a.eq.remove(&band).map(|_| Event::Master(key));
        }
        let b = a.eq.entry(band).or_insert(EqBand { freq: 1000.0, gain: 0.0, q: 0.8, on: true });
        match m.addr.rsplit('/').next()? {
            "Freq" => b.freq = m.num(3)?,
            "Gain" => b.gain = round1(m.num(3)?),
            "Q" => b.q = q_from_desk(m.num(3)?),
            "On" => b.on = m.bool(3)?,
            _ => return None,
        }
        Some(Event::Master(key))
    }

    /// Count, then per curve: group, index, which one, points, points as (x, y) in 16 bit. 0 and 1 are the EQ
    /// (left, right), 2 and 3 the low and high cut. y goes from 0 to 1000 for -18 to +18 dB.
    fn apply_graphs(&mut self, m: &Msg) -> Option<Event> {
        let mut changed = None;
        for r in m.args.get(1..)?.chunks_exact(5) {
            let [Arg::I(group), Arg::I(index), Arg::I(which @ (0 | 2)), Arg::I(_), Arg::B(b)] = r else { continue };
            let key = Key(*group, *index);
            let Some(a) = self.aux_mut(key) else { continue };
            let db = |p: &[u8]| ((i16::from_le_bytes([p[2], p[3]]) as f64 - 500.0) * 3.6).round() / 100.0;
            // A flat curve comes as a single point.
            let curve: Vec<f64> = if b.len() < 8 { vec![] } else { b.chunks_exact(4).map(db).collect() };
            let old = if *which == 0 { &mut a.eq_curve } else { &mut a.cut_curve };
            if *old != curve {
                *old = curve;
                changed = Some(Event::Master(key));
            }
        }
        changed
    }

    fn apply_table(&mut self, m: &Msg) -> Option<Event> {
        let n = usize::try_from(m.int(0)?).ok()?;
        let count = m.int(1)?.clamp(0, 1024) as usize;
        let aux = self.auxes.get(n)?.key?;
        // Record size: (group, index, value), pan has a flag before the value.
        let (field, size, at) = match m.addr.as_str() {
            "/Notify/Sends" => (Field::Level, 3, 2),
            "/Notify/Sends/On" => (Field::On, 3, 2),
            "/Notify/Sends/Pan" | "/Notify/Sends/PanNX" => (Field::Pan, 4, 3),
            "/Notify/Sends/Width" | "/Notify/Sends/WidthNX" => (Field::Width, 3, 2),
            _ => return None,
        };
        let mut rows = BTreeMap::new();
        for r in 0..count {
            let b = 2 + r * size;
            let v = if field == Field::On { m.bool(b + at).map(|v| v as i32 as f64) } else { m.num(b + at) };
            let (Some(g), Some(i), Some(v)) = (m.int(b), m.int(b + 1), v) else { break };
            rows.insert(Key(g, i), v);
        }
        if field == Field::Level {
            let old = std::mem::take(&mut self.auxes[n].sends);
            self.auxes[n].sends = rows.keys().map(|k| (*k, old.get(k).copied().unwrap_or_default())).collect();
        }
        for (src, v) in rows {
            if self.pending((aux, src, field)) {
                continue;
            }
            if let Some(s) = self.auxes[n].sends.get_mut(&src) {
                set(s, field, v);
            }
        }
        let settling = self.settling;
        let a = &mut self.auxes[n];
        a.seen |= match field {
            Field::Level => SEEN_LEVEL,
            Field::On => SEEN_ON,
            Field::Pan => SEEN_PAN,
            Field::Width => SEEN_WIDTH,
        };
        a.fresh |= a.loaded() && !settling;
        a.loaded().then_some(Event::Table(aux))
    }

    fn apply_send(&mut self, m: &Msg) -> Option<Event> {
        let src = Key(m.int(0)?, m.int(1)?);
        let n = usize::try_from(m.int(2)?).ok()?;
        let a = self.auxes.get(n)?;
        let (aux, nx) = (a.key?, a.nx());
        let (field, v) = match m.addr.as_str() {
            "/Notify/Aux/Send/Gain" => (Field::Level, m.num(3)?),
            "/Notify/Aux/Send/On" => (Field::On, m.bool(3)? as i32 as f64),
            "/Notify/Aux/Send/PanNX" if nx => (Field::Pan, m.num(3)?),
            "/Notify/Aux/Send/Pan" if !nx => (Field::Pan, m.num(3)?),
            "/Notify/Aux/Send/WidthNX" if nx => (Field::Width, m.num(3)?),
            "/Notify/Aux/Send/Width" if !nx => (Field::Width, m.num(3)?),
            _ => return None,
        };
        if self.is_echo((aux, src, field), v) {
            return None;
        }
        set(self.auxes[n].sends.get_mut(&src)?, field, v);
        if let (Field::Level, Some(s)) = (field, self.solos.get_mut(&aux)) {
            s.moved(src, v);
        }
        Some(Event::Send(aux, src))
    }
}

fn set(s: &mut Send, f: Field, v: f64) {
    match f {
        Field::Level => s.level = round1(v),
        Field::On => s.on = v != 0.0,
        Field::Pan => s.pan = round1(v),
        Field::Width => s.width = (v * 100.0).round() / 100.0,
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn desk() -> Desk {
        let mut d = Desk::default();
        let s = |v: &str| Arg::S(v.into());
        d.apply(&Msg::new("/Aux/Tracks", vec![Arg::I(2), Arg::I(0), Arg::I(2), s("Verb"), Arg::I(4), Arg::I(25), s("Anna IE")]));
        d.apply(&Msg::new("/Notify/StemFormatForSource", vec![Arg::I(25), Arg::I(4), Arg::I(103), Arg::I(4)]));
        let row = |addr: &str, a: Arg, b: Arg, pan: bool| {
            let mut v = vec![Arg::I(1), Arg::I(2)];
            for (i, x) in [a, b].into_iter().enumerate() {
                v.extend([Arg::I(0), Arg::I(i as i32)]);
                if pan {
                    v.push(Arg::T);
                }
                v.push(x);
            }
            Msg::new(addr, v)
        };
        assert_eq!(d.apply(&row("/Notify/Sends", Arg::D(-2.5), Arg::D(-144.0), false)), None);
        d.apply(&row("/Notify/Sends/On", Arg::T, Arg::Fa, false));
        d.apply(&row("/Notify/Sends/PanNX", Arg::D(5.55e-17), Arg::D(-33.0), true));
        let done = d.apply(&row("/Notify/Sends/WidthNX", Arg::D(0.0), Arg::D(1.0), false));
        assert_eq!(done, Some(Event::Table(Key(25, 4))));
        d
    }

    const A: Key = Key(25, 4);

    #[test]
    fn reads_a_send_table() {
        let d = desk();
        let a = d.aux(A).unwrap();
        assert!(a.nx());
        assert_eq!(a.sends[&Key(0, 0)], Send { level: -2.5, on: true, pan: 0.0, width: 0.0 });
        assert_eq!(a.sends[&Key(0, 1)], Send { level: -144.0, on: false, pan: -33.0, width: 1.0 });
    }

    #[test]
    fn fx_buses_are_listed_last_and_keep_their_number() {
        let d = desk();
        assert_eq!(d.listed().iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Anna IE", "Verb"]);
        assert_eq!((d.aux_index(Key(2, 0)), d.aux_index(A)), (Some(0), Some(1)));
    }

    #[test]
    fn hidden_for_everyone_and_turned_around_for_one_aux() {
        let mut d = desk();
        let mut rows = vec![0u8; 33 * 16];
        rows[0] = 0b10; // input 2 for everyone
        rows[2 * 16] = 0b11; // Anna IE is the second aux: inputs 1 and 2 the other way round
        let m = Msg::new("/CP/UpdateHiddenChannels", vec![Arg::I(0), Arg::B(rows)]);
        assert_eq!(d.apply(&m), Some(Event::World));
        assert_eq!(d.apply(&m), None);
        let on = |aux| [0, 1, 2].map(|i| d.hidden(aux, Key(0, i)));
        assert_eq!(on(Key(2, 0)), [false, true, false]);
        assert_eq!(on(A), [true, false, false]);
        assert!(!d.hidden(A, Key(1, 0)) && !d.hidden(A, Key(0, 500)) && !d.hidden(A, Key(0, -1)));
        d.apply(&Msg::new("/CP/UpdateHiddenChannels", vec![Arg::I(0), Arg::B(vec![1; 5])]));
        assert!(d.hidden(A, Key(0, 0)), "a message we do not understand changes nothing");
        d.apply(&Msg::new("/Notify/CurrentSessionID", vec![Arg::S("other".into())]));
        assert!(!d.hidden(Key(2, 0), Key(0, 1)));
    }

    #[test]
    fn late_echo_does_not_undo_a_newer_write() {
        let mut d = desk();
        let gain = |v| Msg::new("/Notify/Aux/Send/Gain", vec![Arg::I(0), Arg::I(0), Arg::I(1), Arg::D(v), Arg::T]);
        for v in [-1.5, -0.5] {
            let out = d.write_send(A, Key(0, 0), Change { level: Some(v), ..Default::default() });
            assert_eq!(out[0], Msg::new("/Set/Aux/Send/Gain", vec![Arg::I(0), Arg::I(0), Arg::I(1), Arg::D(v)]));
        }
        assert_eq!(d.apply(&gain(-1.5)), None);
        assert_eq!(d.aux(A).unwrap().sends[&Key(0, 0)].level, -0.5);
        assert_eq!(d.apply(&gain(-0.5)), None);
        // From now on it is somebody at the desk.
        assert_eq!(d.apply(&gain(-1.5)), Some(Event::Send(A, Key(0, 0))));
        assert_eq!(d.aux(A).unwrap().sends[&Key(0, 0)].level, -1.5);
    }

    #[test]
    fn a_foreign_change_wins_over_our_pending_write() {
        let mut d = desk();
        d.write_send(A, Key(0, 0), Change { level: Some(-1.0), ..Default::default() });
        let m = Msg::new("/Notify/Aux/Send/Gain", vec![Arg::I(0), Arg::I(0), Arg::I(1), Arg::D(-20.0), Arg::T]);
        assert!(d.apply(&m).is_some());
        assert_eq!(d.aux(A).unwrap().sends[&Key(0, 0)].level, -20.0);
    }

    #[test]
    fn switches_on_after_the_level_is_set_and_clamps() {
        let mut d = desk();
        let out = d.write_send(A, Key(0, 1), Change { level: Some(99.0), on: Some(true), pan: Some(500.0), width: Some(f64::NAN) });
        let addrs: Vec<_> = out.iter().map(|m| m.addr.as_str()).collect();
        assert_eq!(addrs, ["/Set/Aux/Send/PanNX", "/Set/Aux/Send/Gain", "/Set/Aux/Send/On"]);
        assert_eq!(out[1].num(3), Some(10.0));
        assert_eq!(out[0].num(3), Some(140.0));
    }

    #[test]
    fn eq_is_never_written_blind() {
        let mut d = desk();
        assert!(d.write_eq(A, 2, None, Some(3.0), Some(1.0), Some(true)).is_empty());
        let n = |f: &str, v: f64, ok: Arg| Msg::new(&format!("/Notify/EQ/Band/{f}"), vec![Arg::I(25), Arg::I(4), Arg::I(2), Arg::D(v), ok]);
        assert_eq!(d.apply(&n("Freq", 471.0, Arg::T)), Some(Event::Master(A)));
        assert_eq!(d.write_eq(A, 2, None, Some(3.0), None, Some(false)).len(), 2);
        assert!(!d.aux(A).unwrap().eq[&2].on);
        d.apply(&n("Freq", 0.0, Arg::Fa));
        assert!(d.write_eq(A, 2, None, Some(3.0), None, None).is_empty());
    }

    #[test]
    fn q_is_read_in_another_unit_than_it_is_written() {
        let mut d = desk();
        for (v, q) in [(0.0, 0.05), (569.6, 0.8), (1000.0, 6.5)] {
            d.apply(&Msg::new("/Notify/EQ/Band/Q", vec![Arg::I(25), Arg::I(4), Arg::I(2), Arg::D(v), Arg::T]));
            assert_eq!(d.aux(A).unwrap().eq[&2].q, q);
        }
        let mut write = |q| d.write_eq(A, 2, None, None, Some(q), None).first().and_then(|m| m.num(3));
        assert_eq!([write(0.8), write(20.0), write(0.0), write(f64::NAN)], [Some(0.8), Some(6.5), Some(0.05), None]);
    }

    #[test]
    fn takes_the_eq_curves_of_the_desk() {
        let mut d = desk();
        let points = |ys: &[i16]| Arg::B(ys.iter().enumerate().flat_map(|(x, y)| [(x as i16).to_le_bytes(), y.to_le_bytes()].concat()).collect());
        let msg = |eq: &[i16], cut: &[i16]| {
            let mut args = vec![Arg::I(4)];
            for (which, ys) in [(0, eq), (1, eq), (2, cut), (3, cut)] {
                args.extend([Arg::I(25), Arg::I(4), Arg::I(which), Arg::I(ys.len() as i32), points(ys)]);
            }
            Msg::new("/Notify/EQ/Graphs", args)
        };
        let m = msg(&[500, 750, 1000], &[-500, 500]);
        assert_eq!(d.apply(&m), Some(Event::Master(A)));
        assert_eq!(d.apply(&m), None, "the desk sends every curve several times");
        let a = d.aux(A).unwrap();
        assert_eq!((&a.eq_curve[..], &a.cut_curve[..]), (&[0.0, 9.0, 18.0][..], &[-36.0, 0.0][..]));
        d.apply(&msg(&[500], &[0]));
        assert!(d.aux(A).unwrap().eq_curve.is_empty() && d.aux(A).unwrap().cut_curve.is_empty());
    }

    fn meter(rows: &[(i32, i32, i32, f32)]) -> Msg {
        let rows = rows.iter().flat_map(|r| [Arg::I(r.0), Arg::I(r.1), Arg::I(r.2), Arg::F(r.3)]);
        Msg::new("/Notify/Meters", [Arg::I(rows.clone().count() as i32 / 4)].into_iter().chain(rows).collect())
    }

    #[test]
    fn meters_show_the_louder_side_and_fall_slowly() {
        let mut d = desk();
        let anna = Key(25, 4);
        assert_eq!(d.meters(anna)[&Key(0, 0)], METER_FLOOR, "nothing heard yet");
        assert_eq!(d.apply(&meter(&[(0, 0, 0, -30.0), (0, 0, 1, -12.4), (0, 1, 0, -144.437), (25, 4, 0, -6.0), (0, 9, 0, -3.0)])), None);
        let m = d.meters(anna);
        assert_eq!((m[&Key(0, 0)], m[&Key(0, 1)], m[&anna]), (-12, METER_FLOOR, -6));
        assert!(!m.contains_key(&Key(0, 9)), "not a channel of this aux");
        // A peak must not be gone before a phone has seen it.
        d.apply(&meter(&[(0, 0, 0, -144.437), (0, 0, 1, -144.437)]));
        assert!(d.meters(anna)[&Key(0, 0)] >= -14);
        // The desk stopped sending: nothing old stays on the screen.
        d.meters_at = Instant::now().checked_sub(METER_TIME);
        assert_eq!(d.meters(anna)[&Key(0, 0)], METER_FLOOR);
    }
}
