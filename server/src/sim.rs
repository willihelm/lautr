//! A pretend LV1 for development, tests and demos (`--demo`). It answers like the real desk does
//! (checked against eMotion LV1 v17.6.26.456), including its habits: echoes are merged, a level
//! on a send at -inf switches the send on (it says so even if it was on), angles wrap at 180.

use crate::desk::{FORMAT_MONO, FORMAT_NX, FORMAT_STEREO, Key, MINUS_INF, Send, wrap};
use crate::osc::{Arg, Msg, drain_frames, frame};
use anyhow::Result;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::broadcast;

struct Tr(&'static str, i32, bool, u16); // name, color, stereo, link DCAs

const fn bit(n: u16) -> u16 {
    1 << n
}
const INPUTS: &[Tr] = &[
    Tr("Kick", 18, false, bit(7)),
    Tr("Snare", 18, false, bit(7)),
    Tr("HiHat", 18, false, bit(8)),
    Tr("Toms", 18, true, 0),
    Tr("Ride", 18, true, bit(8)),
    Tr("Crash", 18, true, bit(8)),
    Tr("Bass", 7, false, bit(5)),
    Tr("E-Git", 15, false, bit(1) | bit(5)),
    Tr("A-Git", 15, false, bit(1) | bit(5)),
    Tr("A-Git 2", 15, false, bit(1) | bit(5)),
    Tr("Keys", 6, true, bit(2) | bit(5)),
    Tr("Pads", 6, true, bit(2) | bit(5)),
    Tr("Organ", 6, true, bit(2) | bit(5)),
    Tr("Tracks", 5, true, bit(3) | bit(5)),
    Tr("Mara", 30, false, bit(4)),
    Tr("Voc 1 ME", 30, false, 0),
    Tr("Timo", 30, false, bit(4)),
    Tr("Voc 2 ME", 30, false, 0),
    Tr("Ines", 30, false, bit(4)),
    Tr("Voc 3 ME", 30, false, 0),
    Tr("Paul", 30, false, bit(4)),
    Tr("Voc 4 ME", 30, false, 0),
    Tr("Nora", 30, false, bit(4)),
    Tr("Emil", 30, false, bit(4)),
    Tr("Pastor", 9, false, bit(6)),
    Tr("Host 1", 9, false, bit(6)),
    Tr("Host 2", 9, false, bit(6)),
    Tr("Video", 24, true, 0),
    Tr("Spotify", 24, true, 0),
    Tr("Choir 1", 21, false, bit(9)),
    Tr("Choir 2", 21, false, bit(9)),
    Tr("Ambience", 25, true, 0),
    Tr("Click", 13, false, 0),
    Tr("Cue", 13, false, 0),
    Tr("MD", 13, false, 0),
    Tr("Ref Mic", 19, false, 0),
];
const GROUPS: &[Tr] = &[Tr("Drums", 18, true, bit(0)), Tr("Instruments", 31, true, 0), Tr("Vocals", 30, true, 0), Tr("Speak", 9, true, 0), Tr("Choir", 21, true, 0)];
const FX: &[Tr] = &[Tr("Drum Verb", 2, true, bit(0)), Tr("Voc Room", 2, true, bit(15)), Tr("Voc Delay", 2, true, bit(15)), Tr("Voc Verb", 2, true, bit(15))];
const MONITORS: &[&str] = &["Drum IE", "Bass IE", "Keys IE", "Git IE", "Mara IE", "Timo IE", "Ines IE", "Paul IE", "Nora IE", "Emil IE", "Stage Center", "Light IE", "Guest IE"];
const LINKS: &[(&str, i32)] = &[
    ("Drums", 18), ("Guitars", 15), ("Keys", 6), ("Tracks", 5), ("Vocals", 30), ("Band", 31), ("Speak", 9), ("Kick/Snare", 18),
    ("Cymbals", 18), ("Choir", 21), ("Link 11", 24), ("Link 12", 24), ("Link 13", 24), ("Link 14", 24), ("Link 15", 24), ("Voc FX", 2),
];

fn rgb(color: i32) -> [u8; 3] {
    match color {
        2 => [0x68, 0x9f, 0x38],
        3 => [0x1a, 0x8e, 0x66],
        5 => [0x5c, 0x71, 0x82],
        6 => [0xf5, 0xbb, 0x41],
        7 => [0xee, 0x00, 0x74],
        9 => [0x38, 0xc9, 0xff],
        13 => [0x0f, 0xa2, 0xab],
        15 => [0x75, 0xf6, 0xb7],
        18 => [0xf3, 0xfa, 0x1d],
        19 => [0xff, 0x4f, 0x4f],
        21 => [0xa3, 0x00, 0x00],
        24 => [0xfa, 0x7b, 0x14],
        25 => [0xff, 0x00, 0xff],
        30 => [0xa0, 0x41, 0x82],
        31 => [0x7c, 0x4d, 0xff],
        _ => [0x80, 0x80, 0x80],
    }
}

struct Bus {
    key: Key,
    name: &'static str,
    nx: bool,
    mono: bool,
    sends: BTreeMap<Key, Send>,
    gain: f64,
    mute: bool,
    /// Frequency, gain, on, Q.
    eq: Option<[(f64, f64, bool, f64); 4]>,
}

impl Bus {
    /// The curves the desk draws: four bells and a low cut.
    fn graphs(&self) -> Msg {
        let bell = |f: f64, f0: f64, gain: f64, q: f64| {
            let (w, a) = (f / f0, 10f64.powf(gain / 40.0));
            let part = |b: f64| (1.0 - w * w).powi(2) + (w * b / q).powi(2);
            10.0 * (part(a) / part(1.0 / a)).log10()
        };
        let mut args = vec![Arg::I(4)];
        for which in 0..4 {
            let points = if self.eq.is_some() { 100 } else { 1 };
            let mut bytes = vec![];
            for i in 0..points {
                let f = 16.0 * (21357f64 / 16.0).powf(i as f64 / 99.0);
                let db: f64 = match &self.eq {
                    None => -18.0,
                    Some(bands) if which < 2 => bands.iter().filter(|b| b.2).map(|b| bell(f, b.0, b.1, b.3)).sum(),
                    Some(_) => -10.0 * (1.0 + (34.0 / f).powi(4)).log10(),
                };
                bytes.extend(((i * 1000 / 99) as i16).to_le_bytes());
                bytes.extend(((500.0 + db / 0.036).round() as i16).to_le_bytes());
            }
            args.extend([Arg::I(self.key.0), Arg::I(self.key.1), Arg::I(which), Arg::I(points), Arg::B(bytes)]);
        }
        Msg::new("/Notify/EQ/Graphs", args)
    }
}

pub struct Sim {
    buses: Vec<Bus>,
    soloed: BTreeSet<Key>,
    /// Set to "Solo in Place" instead of cue.
    in_place: bool,
}

/// Comes to the headphones when nothing is soloed.
const ALTERNATE: Key = Key(3, 0);

fn index(name: &str) -> Key {
    Key(0, INPUTS.iter().position(|t| t.0 == name).unwrap_or(0) as i32)
}

impl Sim {
    fn new() -> Self {
        let mut buses: Vec<Bus> = vec![];
        let names = FX.iter().enumerate().map(|(i, t)| (Key(2, i as i32), t.0));
        let names = names.chain(MONITORS.iter().enumerate().map(|(i, n)| (Key(25, i as i32), *n)));
        for (n, (key, name)) in names.enumerate() {
            let mono = matches!(name, "Stage Center" | "Guest IE");
            let nx = name.ends_with("IE") && name != "Light IE" && !mono;
            let mut sends = BTreeMap::new();
            for (g, list) in [(0, INPUTS), (1, GROUPS), (2, FX)] {
                for (i, t) in list.iter().enumerate() {
                    // A believable starting point: a bit different on every bus, always the same.
                    let wobble = ((i * 7 + n * 13) % 11) as f64 - 5.0;
                    let used = key.0 == 25 && g == 0 && !t.0.ends_with("ME") && !["Ref Mic", "Spotify", "Host 2"].contains(&t.0);
                    let level = if used { -14.0 + wobble } else { MINUS_INF };
                    let side = if i % 2 == 0 { -1.0 } else { 1.0 };
                    let pan = if !nx { side * (i % 5) as f64 * 5.0 } else { side * ((i * 29) % 150) as f64 };
                    let own = matches!(t.0, "Click" | "MD" | "Cue");
                    sends.insert(Key(g, i as i32), Send { level: if used && own { -6.0 } else { level }, on: used, pan: if own { 0.0 } else { pan }, width: if t.2 { 1.0 } else { 0.0 } });
                }
            }
            sends.insert(Key(8, 0), Send::default());
            if let Some(v) = name.strip_suffix(" IE").filter(|v| INPUTS.iter().any(|t| t.0 == *v && t.1 == 30)) {
                let k = index(v);
                let me = [index("Voc 1 ME"), index("Voc 2 ME"), index("Voc 3 ME"), index("Voc 4 ME")];
                let nth = ["Mara", "Timo", "Ines", "Paul", "Nora", "Emil"].iter().position(|x| *x == v).unwrap_or(0);
                sends.insert(k, Send { level: MINUS_INF, on: false, pan: 0.0, width: 0.0 });
                sends.insert(me[nth % 4], Send { level: -3.0, on: true, pan: 0.0, width: 0.0 });
            }
            let eq = nx.then_some([(92.0, 0.0, true, 0.8), (471.0, 0.4, true, 0.8), (2890.0, 0.0, true, 0.8), (10992.0, 0.0, true, 0.8)]);
            buses.push(Bus { key, name, nx, mono, sends, gain: 0.0, mute: false, eq });
        }
        Self { buses, soloed: BTreeSet::new(), in_place: false }
    }

    fn topology(&self) -> Vec<Msg> {
        let i = Arg::I;
        let s = |v: &str| Arg::S(v.into());
        let mut aux = vec![i(self.buses.len() as i32)];
        for b in &self.buses {
            aux.extend([i(b.key.1), i(b.key.0), s(b.name)]);
        }
        let mut all: Vec<(Key, &str, i32, bool, u16, f64, bool)> = vec![];
        for (g, list) in [(0, INPUTS), (1, GROUPS), (2, FX)] {
            all.extend(list.iter().enumerate().map(|(n, t)| (Key(g, n as i32), t.0, t.1, t.2, t.3, 0.0, false)));
        }
        all.push((Key(8, 0), "Talk Back", 8, false, 0, 0.0, false));
        all.extend(LINKS.iter().enumerate().map(|(n, l)| (Key(12, n as i32), l.0, l.1, false, 0, 0.0, false)));
        all.extend(self.buses.iter().filter(|b| b.key.0 == 25).map(|b| (b.key, b.name, 3, true, 0, b.gain, b.mute)));
        let mut ch = vec![i(all.len() as i32)];
        let mut out = vec![Msg::new("/Aux/Tracks", aux)];
        let mut colors = vec![];
        for (k, name, color, stereo, links, gain, mute) in all {
            ch.extend([s(name), i(k.0), i(k.1), Arg::D(gain), Arg::D(0.0), i(self.soloed.contains(&k) as i32), i(mute as i32)]);
            ch.extend((0..9).map(|_| i(-1)));
            ch.extend([i(if stereo { 2 } else { 1 }), Arg::H(links as i64), Arg::D(0.0)]);
            let [r, g, b] = rgb(color).map(|v| Arg::F(v as f32 / 255.0));
            colors.push(Msg::new("/Notify/TrackColor", vec![i(k.0), i(k.1), i(color), r, g, b]));
        }
        out.push(Msg::new("/Channels", ch));
        out.extend(colors);
        out.push(Msg::new("/Notify/Scene/Name", vec![s("Demo")]));
        out
    }

    fn table(&self, n: usize) -> Vec<Msg> {
        let Some(b) = self.buses.get(n) else { return vec![] };
        let head = |addr: &str| (addr.to_string(), vec![Arg::I(n as i32), Arg::I(b.sends.len() as i32)]);
        let nx = if b.nx { "NX" } else { "" };
        let mut t = [head("/Notify/Sends"), head("/Notify/Sends/On"), head("/Notify/Sends/ChainPos"), head(&format!("/Notify/Sends/Pan{nx}")), head(&format!("/Notify/Sends/Width{nx}"))];
        for (k, s) in &b.sends {
            t.iter_mut().for_each(|(_, a)| a.extend([Arg::I(k.0), Arg::I(k.1)]));
            t[0].1.push(Arg::D(s.level));
            t[1].1.push(flag(s.on));
            t[2].1.push(Arg::I(1));
            t[3].1.extend([Arg::T, Arg::D(s.pan)]);
            t[4].1.push(Arg::D(s.width));
        }
        let mut t = t.to_vec();
        if b.mono {
            t.truncate(3);
        }
        let format = if b.mono { [FORMAT_MONO, 1] } else if b.nx { [FORMAT_NX, 4] } else { [FORMAT_STEREO, 2] };
        let mut out = vec![Msg::new("/Notify/StemFormatForSource", vec![Arg::I(b.key.0), Arg::I(b.key.1), Arg::I(format[0]), Arg::I(format[1])])];
        out.extend(t.into_iter().map(|(a, v)| Msg::new(&a, v)));
        out
    }

    /// A made-up signal: drums hit, everything else moves slowly, some channels are quiet.
    fn meters(&self, t: f64) -> Msg {
        let level = |k: Key, name: &str| -> f64 {
            if ["Ref Mic", "Spotify", "Video", "Host 2", "Talk Back"].contains(&name) {
                return -144.437;
            }
            let n = (k.0 * 7 + k.1) as f64;
            match name {
                "Kick" | "Snare" | "HiHat" | "Toms" | "Click" => -6.0 - 40.0 * (t * 2.0 + n * 0.5).fract(),
                _ => -20.0 + 6.0 * (t * 1.3 + n).sin() + 5.0 * (t * 7.1 + n * 2.0).sin(),
            }
        };
        let mut rows = vec![];
        let mut add = |k: Key, name: &str, stereo: bool| {
            for side in 0..=(stereo as i32) {
                rows.extend([Arg::I(k.0), Arg::I(k.1), Arg::I(side), Arg::F(level(k, name) as f32 - 2.0 * side as f32)]);
            }
        };
        for (g, list) in [(0, INPUTS), (1, GROUPS), (2, FX)] {
            list.iter().enumerate().for_each(|(i, t)| add(Key(g, i as i32), t.0, t.2));
        }
        add(Key(8, 0), "Talk Back", false);
        self.buses.iter().filter(|b| b.key.0 == 25).for_each(|b| add(b.key, b.name, !b.mono));
        rows.insert(0, Arg::I(rows.len() as i32 / 4));
        Msg::new("/Notify/Meters", rows)
    }

    /// Like in our session: ME channels are hidden, singers see theirs instead of the vocals that share it.
    fn hidden(&self) -> Msg {
        let mut rows = vec![0u8; 33 * 16];
        let mut flip = |row: usize, name: &str| rows[row * 16 + index(name).1 as usize / 8] ^= 1 << (index(name).1 % 8);
        ["Voc 1 ME", "Voc 2 ME", "Voc 3 ME", "Voc 4 ME", "Ref Mic", "Host 2"].iter().for_each(|n| flip(0, n));
        for (n, b) in self.buses.iter().enumerate() {
            for pos in [&["Voc 1 ME", "Mara", "Nora"][..], &["Voc 2 ME", "Timo", "Emil"], &["Voc 3 ME", "Ines"], &["Voc 4 ME", "Paul"]] {
                if b.name.strip_suffix(" IE").is_some_and(|v| pos.contains(&v)) {
                    pos.iter().for_each(|c| flip(n + 1, c));
                }
            }
        }
        Msg::new("/CP/UpdateHiddenChannels", vec![Arg::I(0), Arg::B(rows)])
    }

    fn focus(&self, n: usize) -> Vec<Msg> {
        let Some(b) = self.buses.get(n) else { return vec![] };
        let at = |v: Vec<Arg>| [vec![Arg::I(b.key.0), Arg::I(b.key.1)], v].concat();
        let mut out = vec![b.graphs()];
        for band in 0..4 {
            let (f, g, on, q) = b.eq.map_or((0.0, 0.0, false, 0.05), |e| e[band]);
            let ok = || flag(b.eq.is_some());
            for (name, v) in [("Freq", Arg::D(f)), ("Gain", Arg::D(g)), ("Q", Arg::D(q_to_report(q))), ("On", flag(on))] {
                out.push(Msg::new(&format!("/Notify/EQ/Band/{name}"), at(vec![Arg::I(band as i32 + 1), v, ok()])));
            }
        }
        out.push(Msg::new("/Notify/Track/Out/Gain", at(vec![Arg::D(b.gain), Arg::T])));
        out.push(Msg::new("/Notify/Track/Out/Mute", at(vec![Arg::I(b.mute as i32), Arg::T])));
        out.push(self.hidden());
        out
    }

    /// Whatever is soloed goes to the cue bus, and something else if nothing is.
    fn solo(&mut self, key: Key, on: bool) -> Vec<Msg> {
        let at = |k: Key, v: &[i32]| [k.0, k.1].iter().chain(v).map(|v| Arg::I(*v)).collect();
        let before = self.soloed.clone();
        if on { self.soloed.insert(key) } else { self.soloed.remove(&key) };
        let mut out = vec![Msg::new("/Notify/Solo", at(key, &[on as i32, 1]))];
        if self.soloed != before && !self.in_place {
            let mut assign = vec![(key, on)];
            if before.is_empty() || self.soloed.is_empty() {
                assign.push((ALTERNATE, !on));
            }
            out.extend(assign.into_iter().map(|(k, on)| Msg::new("/Notify/InternalAssign", at(k, &[7, 0, on as i32, 1]))));
        }
        out
    }

    /// Returns the messages every client gets.
    fn set(&mut self, m: &Msg) -> Option<Vec<Msg>> {
        let what = m.addr.strip_prefix("/Set/")?;
        if let Some(field) = what.strip_prefix("Aux/Send/") {
            let (src, n) = (Key(m.int(0)?, m.int(1)?), m.int(2)?);
            let b = self.buses.get_mut(n as usize)?;
            let s = b.sends.get_mut(&src)?;
            let tell = |f: &str, v: Arg| Msg::new(&format!("/Notify/Aux/Send/{f}"), vec![Arg::I(src.0), Arg::I(src.1), Arg::I(n), v, Arg::T]);
            let mut out = vec![];
            match (field, b.nx) {
                ("Gain", _) => {
                    if s.level <= MINUS_INF && m.num(3)? > MINUS_INF {
                        s.on = true;
                        out.push(tell("On", Arg::T));
                    }
                    s.level = m.num(3)?.clamp(MINUS_INF, 10.0);
                    out.push(tell("Gain", Arg::D(s.level)));
                }
                ("On", _) => {
                    s.on = m.bool(3)?;
                    out.push(tell("On", flag(s.on)));
                }
                ("Pan" | "PanNX" | "Width" | "WidthNX", _) if b.mono => return None,
                ("Pan", false) => {
                    s.pan = m.num(3)?.clamp(-45.0, 45.0);
                    out.push(tell("Pan", Arg::D(s.pan)));
                }
                ("PanNX", true) => {
                    s.pan = wrap(m.num(3)?);
                    out.push(tell("PanNX", Arg::D(s.pan)));
                }
                ("Width", false) | ("WidthNX", true) => {
                    s.width = m.num(3)?;
                    out.push(tell(field, Arg::D(s.width)));
                }
                _ => return None,
            }
            return Some(out);
        }
        let key = Key(m.int(0)?, m.int(1)?);
        if what == "Solo" {
            return Some(self.solo(key, m.int(2)? != 0));
        }
        let b = self.buses.iter_mut().find(|b| b.key == key)?;
        let v = match what {
            "Track/Out/Gain" => {
                b.gain = m.num(2)?;
                vec![Arg::D(b.gain)]
            }
            "Track/Out/Mute" => {
                b.mute = m.bool(2)?;
                vec![Arg::I(b.mute as i32)]
            }
            "EQ/Band/Freq" | "EQ/Band/Gain" | "EQ/Band/Q" | "EQ/Band/On" => {
                let band = b.eq.as_mut()?.get_mut(m.int(2)? as usize - 1)?;
                match what {
                    "EQ/Band/Freq" => band.0 = m.num(3)?,
                    "EQ/Band/Gain" => band.1 = m.num(3)?,
                    "EQ/Band/Q" => band.3 = m.num(3)?.clamp(0.05, 6.5),
                    _ => band.2 = m.bool(3)?,
                }
                let told = if what == "EQ/Band/Q" { Arg::D(q_to_report(band.3)) } else { m.args[3].clone() };
                vec![Arg::I(m.int(2)?), told]
            }
            _ => return None,
        };
        let mut out = vec![Msg::new(&format!("/Notify/{what}"), [vec![Arg::I(key.0), Arg::I(key.1)], v, vec![Arg::T]].concat())];
        if what.starts_with("EQ/") {
            out.push(b.graphs());
        }
        Some(out)
    }
}

/// The desk reports Q as 0 to 1000 on a log scale.
fn q_to_report(q: f64) -> f64 {
    ((q / 0.05).ln() / 130f64.ln() * 10000.0).round() / 10.0
}

fn flag(on: bool) -> Arg {
    if on { Arg::T } else { Arg::Fa }
}

/// Starts the pretend desk on a free local port and returns it.
pub async fn start() -> Result<u16> {
    start_as(Sim::new()).await
}
#[cfg(test)]
pub async fn start_solo_in_place() -> Result<u16> {
    start_as(Sim { in_place: true, ..Sim::new() }).await
}
async fn start_as(sim: Sim) -> Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    let sim = Arc::new(Mutex::new(sim));
    let (tell, _) = broadcast::channel::<Arc<Vec<Msg>>>(1024);
    tokio::spawn(async move {
        while let Ok((sock, _)) = listener.accept().await {
            let (sim, tell) = (sim.clone(), tell.clone());
            tokio::spawn(async move {
                if let Err(e) = client(sock, sim, tell).await {
                    tracing::debug!("demo desk: client left: {e}");
                }
            });
        }
    });
    Ok(port)
}

async fn client(mut s: TcpStream, sim: Arc<Mutex<Sim>>, tell: broadcast::Sender<Arc<Vec<Msg>>>) -> Result<()> {
    let mut news = tell.subscribe();
    let mut ping = tokio::time::interval(Duration::from_secs(1));
    let mut meters = tokio::time::interval(Duration::from_millis(50));
    let started = std::time::Instant::now();
    let mut whole_desk = false;
    let mut merge = tokio::time::interval(Duration::from_millis(20));
    let (mut rx, mut buf) = (vec![], vec![0u8; 65536]);
    let mut waiting: Vec<Msg> = vec![];
    put(&mut s, &[Msg::new("/Notify/ServiceVersion", vec![Arg::S("v.demo".into())]), Msg::new("/Notify/CurrentSessionID", vec![Arg::S("demo".into())])]).await?;
    loop {
        tokio::select! {
            n = s.read(&mut buf) => {
                let n = n?;
                anyhow::ensure!(n > 0, "closed");
                rx.extend_from_slice(&buf[..n]);
                for m in drain_frames(&mut rx) {
                    let reply = match m.addr.as_str() {
                        "/handshake" => {
                            whole_desk = m.int(2) == Some(1);
                            let mut out = vec![Msg::new("/handshake", vec![Arg::I(1)])];
                            if whole_desk { out.extend(sim.lock().unwrap().topology()) }
                            out
                        }
                        "/Get/Aux/Tracks" => sim.lock().unwrap().topology().into_iter().take(1).collect(),
                        "/Get/Sends" => sim.lock().unwrap().table(m.int(0).unwrap_or(-1) as usize),
                        "/Set/AuxId" => sim.lock().unwrap().focus(m.int(0).unwrap_or(-1) as usize),
                        _ => {
                            let out = sim.lock().unwrap().set(&m);
                            if let Some(out) = out { let _ = tell.send(Arc::new(out)); }
                            vec![]
                        }
                    };
                    put(&mut s, &reply).await?;
                }
            }
            Ok(m) = news.recv() => {
                for m in m.iter() {
                    // Like the desk: only the latest value of a control survives.
                    let same = |w: &Msg| w.addr == m.addr && w.args[..w.args.len() - 2] == m.args[..m.args.len() - 2];
                    waiting.retain(|w| !same(w));
                    waiting.push(m.clone());
                }
            }
            _ = merge.tick() => {
                if !waiting.is_empty() { put(&mut s, &std::mem::take(&mut waiting)).await? }
            }
            _ = meters.tick(), if whole_desk => {
                let m = sim.lock().unwrap().meters(started.elapsed().as_secs_f64());
                put(&mut s, &[m]).await?;
            }
            _ = ping.tick() => put(&mut s, &[Msg::new("/ping", vec![Arg::H(1), Arg::I(0)])]).await?,
        }
    }
}

async fn put(s: &mut TcpStream, msgs: &[Msg]) -> Result<()> {
    let mut b = vec![];
    msgs.iter().for_each(|m| frame(m, &mut b));
    Ok(s.write_all(&b).await?)
}
