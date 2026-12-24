//! Turns a stored mix into the changes that bring it onto an aux: matching sources by name,
//! swapping the vocal / ME pairs when the singer stands somewhere else, converting the panning.

use crate::config::{Config, Slot};
use crate::desk::{Change, Desk, FORMAT_MONO, FORMAT_NX, FORMAT_STEREO, Key, MINUS_INF, Send, round1, wrap};
use crate::mix::audible;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Source {
    pub key: Key,
    pub name: String,
    #[serde(default)]
    pub color_id: i32,
    #[serde(flatten)]
    pub send: Send,
}

/// A stored mix.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Mix {
    pub format: i32,
    pub slot: Option<Slot>,
    pub sources: Vec<Source>,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Via {
    Name,
    /// Same channel number and color, but another name.
    Number,
    /// Own vocal / ME channel of the new position, or the source it displaced.
    Swap,
    Manual,
    /// Would have been silent after the change of position.
    Quiet,
}

#[derive(Debug, Clone, Serialize)]
pub struct Row {
    pub key: Key,
    pub from: Send,
    pub to: Send,
    pub via: Via,
    /// The stored source these values come from, if any.
    pub source: Option<Key>,
    pub saved: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Plan {
    pub rows: Vec<Row>,
    /// Audible in the stored mix, but not found on the desk.
    pub unplaced: Vec<Source>,
    /// Audible on the aux now and not part of the stored mix: left as they are.
    pub untouched: Vec<Key>,
    /// The mix belongs to a vocal position, but the target aux has none assigned.
    pub slot_missing: bool,
    pub moved: bool,
    /// Copied from somebody else: the own channels, which stay as they are.
    pub kept: Vec<Key>,
}

/// What a stored mix is loaded for.
#[derive(Debug, Clone, Copy)]
pub enum Load<'a> {
    /// Back to exactly these values.
    Undo,
    /// The musician's own mix. With the sources placed by hand.
    Own(&'a BTreeMap<Key, Option<Key>>),
    /// Somebody else's mix. Also with the own channels of the musician who loads it.
    Copy(&'a BTreeMap<Key, Option<Key>>, &'a [Key]),
}
impl Load<'_> {
    pub fn plan(self, desk: &Desk, cfg: &Config, aux: Key, mix: &Mix) -> Option<Plan> {
        match self {
            Load::Undo => plan_exact(desk, aux, mix),
            Load::Own(manual) => plan(desk, cfg, aux, mix, manual),
            Load::Copy(manual, own) => plan_copy(desk, cfg, aux, mix, manual, own),
        }
    }
}

pub fn capture(desk: &Desk, cfg: &Config, aux: Key) -> Option<Mix> {
    let a = desk.aux(aux)?;
    let sources = a
        .sends
        .iter()
        .map(|(k, s)| {
            let t = desk.tracks.get(k);
            Source {
                key: *k,
                name: t.map(|t| t.name.clone()).unwrap_or_default(),
                color_id: t.map(|t| t.color_id).unwrap_or_default(),
                send: *s,
            }
        })
        .collect();
    Some(Mix { format: a.format, slot: cfg.slots_on(desk).into_iter().find(|s| s.aux == aux), sources })
}

fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Stereo pan is -45…45, Nx an angle where 0 is in front. Sources behind the head fold to the front.
pub fn convert_pan(pan: f64, from: i32, to: i32, positive_is_left: bool) -> f64 {
    let sign = if positive_is_left { -1.0 } else { 1.0 };
    match (from, to) {
        (FORMAT_NX, FORMAT_STEREO) => round1(45.0 * pan.to_radians().sin() * sign),
        (FORMAT_STEREO, FORMAT_NX) => wrap((pan / 45.0).clamp(-1.0, 1.0).asin().to_degrees() * sign),
        _ => pan,
    }
}

/// `manual`: stored source → source on the desk, chosen by the user (None = leave out).
pub fn plan(desk: &Desk, cfg: &Config, aux: Key, mix: &Mix, manual: &BTreeMap<Key, Option<Key>>) -> Option<Plan> {
    let a = desk.aux(aux)?;
    let mut p = Plan::default();
    let mut to: BTreeMap<Key, (Key, Via)> = BTreeMap::new(); // stored → desk
    let mut taken: BTreeSet<Key> = BTreeSet::new();
    let mut open: Vec<&Source> = vec![];
    let mut place = |from: Key, at: Key, via: Via, taken: &mut BTreeSet<Key>| -> bool {
        let ok = a.sends.contains_key(&at) && !to.contains_key(&from) && taken.insert(at);
        if ok {
            to.insert(from, (at, via));
        }
        ok
    };

    for (from, at) in manual {
        if let Some(at) = at {
            place(*from, *at, Via::Manual, &mut taken);
        }
    }

    // 1. The singer's own channels go to the channels of the new position.
    let slots = cfg.slots_on(desk);
    let slot = slots.iter().find(|s| s.aux == aux);
    // Hidden by the engineer: the musician could not turn it down again. The own voice is theirs.
    let hidden = |k: &Key| desk.hidden(aux, *k) && !slot.is_some_and(|s| s.vocal == *k || s.me == Some(*k));
    let stored = |k: Key| mix.sources.iter().find(|s| s.key == k);
    p.slot_missing = mix.slot.is_some() && slot.is_none();
    let mut own: Vec<Key> = vec![];
    let mut pairs: Vec<(Key, Key)> = vec![];
    let mut old_me = None; // heard until now, but the new position has no ME channel
    if let (Some(old), Some(new)) = (&mix.slot, slot) {
        p.moved = old.aux != new.aux;
        own = [Some(old.vocal), old.me].into_iter().flatten().collect();
        pairs = [Some((old.vocal, new.vocal)), old.me.zip(new.me)].into_iter().flatten().collect();
        old_me = old.me.filter(|m| new.me.is_none() && stored(*m).is_some_and(|s| audible(&s.send)));
        if let Some(me) = old_me {
            // The own voice as loud as before, only from the tuned channel.
            place(me, new.vocal, Via::Swap, &mut taken);
        }
        for (o, n) in &pairs {
            let same = stored(*o).is_some_and(|s| norm(&s.name) == norm(desk.track_name(*n)));
            place(*o, *n, if !p.moved || same { Via::Name } else { Via::Swap }, &mut taken);
        }
    }

    // 2. Everything else by name: exact first, then ignoring case, spaces and separators.
    let find = |s: &Source, exact: bool, taken: &BTreeSet<Key>| -> Option<Key> {
        let same = |k: &&Key| {
            let n = desk.track_name(**k);
            if exact { n == s.name } else { norm(n) == norm(&s.name) && !norm(n).is_empty() }
        };
        let hits: Vec<Key> = a.sends.keys().filter(|k| k.0 == s.key.0).filter(same).copied().collect();
        let best = hits.iter().find(|k| **k == s.key).or(hits.first()).copied()?;
        // A name whose channel is taken by the singer is displaced, not matched to a namesake.
        (!taken.contains(&best)).then_some(best)
    };
    for s in &mix.sources {
        if manual.contains_key(&s.key) || own.contains(&s.key) {
            continue;
        }
        open.push(s);
    }
    for exact in [true, false] {
        open.retain(|s| match find(s, exact, &taken) {
            Some(at) => !place(s.key, at, Via::Name, &mut taken),
            None => true,
        });
    }

    // 3. Whoever lost their place to the singer gets the singer's old one.
    let color = |k: Key| desk.tracks.get(&k).map(|t| t.color_id);
    for (old, new) in pairs.iter().filter(|_| p.moved) {
        let named = |n: &str| open.iter().position(|s| !n.is_empty() && norm(&s.name) == norm(n) && s.key.0 == new.0);
        let displaced = named(desk.track_name(*new)).or_else(|| open.iter().position(|s| s.key == *new));
        let (Some(i), Some(was)) = (displaced, stored(*old)) else { continue };
        let by_name = desk.tracks.iter().find(|(k, t)| k.0 == old.0 && t.name == was.name).map(|(k, _)| *k);
        let by_number = Some(*old).filter(|k| color(*k) == Some(was.color_id));
        if [by_name, by_number].into_iter().flatten().any(|at| place(open[i].key, at, Via::Swap, &mut taken)) {
            open.remove(i);
        }
    }

    // 4. Same number and same color: most likely the same thing under a new name.
    open.retain(|s| {
        let same_color = color(s.key) == Some(s.color_id);
        !(same_color && place(s.key, s.key, Via::Number, &mut taken))
    });
    p.unplaced = open.into_iter().filter(|s| audible(&s.send)).cloned().collect();

    // Values
    let mut result: BTreeMap<Key, Row> = BTreeMap::new();
    for s in &mix.sources {
        let Some((at, via)) = to.get(&s.key) else { continue };
        let mut send = s.send;
        send.level = send.level.min(cfg.max_level);
        if mix.format == FORMAT_MONO || a.format == FORMAT_MONO {
            (send.pan, send.width) = (a.sends[at].pan, a.sends[at].width); // mono knows nothing about sides
        }
        send.pan = convert_pan(send.pan, mix.format, a.format, cfg.positive_is_left);
        result.insert(*at, Row { key: *at, from: a.sends[at], to: send, via: *via, source: Some(s.key), saved: Some(s.name.clone()) });
    }

    // Without an ME at the new position nobody needs the old one: it is somebody else's voice now.
    if let Some(s) = old_me.and_then(stored)
        && let Some(at) = find(s, true, &taken)
    {
        result.insert(at, Row { key: at, from: a.sends[&at], to: Send { on: false, ..a.sends[&at] }, via: Via::Swap, source: None, saved: None });
    }

    // 5. After a change of position no vocal may be silent by accident.
    if let (true, Some(slot)) = (p.moved, slot) {
        let me_ok = |r: &BTreeMap<Key, Row>| slot.me.and_then(|m| r.get(&m)).is_some_and(|r| audible(&r.to));
        let own_ok = me_ok(&result) || result.get(&slot.vocal).is_some_and(|r| audible(&r.to));
        let mut check: BTreeSet<Key> = slots.iter().map(|s| s.vocal).filter(|v| *v != slot.vocal && !hidden(v)).collect();
        if !own_ok {
            check.insert(slot.me.filter(|m| a.sends.contains_key(m)).unwrap_or(slot.vocal));
        }
        for k in check {
            let Some(now) = a.sends.get(&k) else { continue };
            let silent = result.get(&k).map_or(!audible(now), |r| !audible(&r.to));
            if silent {
                let row = result.entry(k).or_insert(Row { key: k, from: *now, to: *now, via: Via::Quiet, source: None, saved: None });
                row.to.on = true;
                row.to.level = cfg.quiet_default.min(cfg.max_level);
                row.via = Via::Quiet;
            }
        }
    }

    result.retain(|k, _| !hidden(k));
    p.untouched = a.sends.iter().filter(|(k, s)| audible(s) && !hidden(k) && !result.contains_key(k)).map(|(k, _)| *k).collect();
    p.rows = result.into_values().collect();
    Some(p)
}

/// The mix of another musician. Between two vocal positions the voices are swapped like after a change
/// of position. In all other cases the own channels stay as they are: nobody else's mix knows how
/// loud they have to be, and a singer would lose the own voice.
pub fn plan_copy(desk: &Desk, cfg: &Config, aux: Key, mix: &Mix, manual: &BTreeMap<Key, Option<Key>>, own: &[Key]) -> Option<Plan> {
    let slot = cfg.slots_on(desk).into_iter().find(|s| s.aux == aux);
    let mut mix = mix.clone();
    let mut kept = vec![];
    match (mix.slot.take(), slot) {
        (Some(old), Some(_)) => mix.slot = Some(old),
        (Some(old), None) => {
            kept = own.to_vec();
            // The singer hears their untuned ME channel, everybody else the vocal.
            let at = |k: Key| mix.sources.iter().position(|s| s.key == k);
            if let (Some(v), Some(me)) = (at(old.vocal), old.me.and_then(at)) {
                if audible(&mix.sources[me].send) && !audible(&mix.sources[v].send) {
                    mix.sources[v].send = mix.sources[me].send;
                }
                mix.sources[me].send.on = false;
            }
        }
        (None, Some(new)) => kept = [Some(new.vocal), new.me].into_iter().flatten().collect(),
        (None, None) => kept = own.to_vec(),
    }
    let mut p = plan(desk, cfg, aux, &mix, manual)?;
    p.rows.retain(|r| !kept.contains(&r.key));
    p.untouched.retain(|k| !kept.contains(k));
    p.kept = kept;
    Some(p)
}

/// Undo: exactly the stored values on exactly the same channels.
pub fn plan_exact(desk: &Desk, aux: Key, mix: &Mix) -> Option<Plan> {
    let a = desk.aux(aux)?;
    let rows = mix.sources.iter().filter_map(|s| {
        let from = *a.sends.get(&s.key)?;
        Some(Row { key: s.key, from, to: s.send, via: Via::Name, source: Some(s.key), saved: Some(s.name.clone()) })
    });
    Some(Plan { rows: rows.collect(), ..Default::default() })
}

/// What has to be written to get from `now` to `to`. Silent sends count as equal.
pub fn difference(now: &Send, to: &Send, stereo: bool) -> Change {
    let off = |s: &Send| !s.on;
    let mut c = Change::default();
    if now.on != to.on {
        c.on = Some(to.on);
    }
    if (now.level - to.level).abs() > 0.05 && !(now.level <= MINUS_INF && to.level <= MINUS_INF) {
        c.level = Some(to.level);
        // A level on a send at -inf switches it on.
        if off(to) && now.level <= MINUS_INF {
            c.on = Some(false);
        }
    }
    if (now.pan - to.pan).abs() > 0.05 && (now.pan - to.pan).abs() < 359.95 {
        c.pan = Some(to.pan);
    }
    if stereo && (now.width - to.width).abs() > 0.005 {
        c.width = Some(to.width);
    }
    c
}

/// Quieter first, louder last, so nothing jumps out while the mix is changing.
pub fn changes(desk: &Desk, aux: Key, plan: &Plan) -> Vec<(Key, Change)> {
    let Some(a) = desk.aux(aux) else { return vec![] };
    let eff = |s: &Send| if s.on { s.level } else { MINUS_INF };
    let mut v: Vec<(bool, Key, Change)> = plan
        .rows
        .iter()
        .filter_map(|r| {
            let now = a.sends.get(&r.key)?;
            let c = difference(now, &r.to, desk.tracks.get(&r.key).is_some_and(|t| t.stereo));
            (c != Change::default()).then_some((eff(&r.to) > eff(now), r.key, c))
        })
        .collect();
    v.sort_by_key(|(louder, k, _)| (*louder, *k));
    v.into_iter().map(|(_, k, c)| (k, c)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desk::{Aux, Track};

    const IE1: Key = Key(25, 0);
    const IE3: Key = Key(25, 2);
    const LIGHT: Key = Key(25, 9);
    const KICK: Key = Key(0, 0);
    const V1: Key = Key(0, 1);
    const ME1: Key = Key(0, 2);
    const V2: Key = Key(0, 3);
    const V3: Key = Key(0, 5);
    const ME3: Key = Key(0, 6);

    fn s(level: f64) -> Send {
        Send { level, on: level > MINUS_INF, pan: 0.0, width: 1.0 }
    }

    /// Singer on position 1: hears ME1, not the tuned vocal 1.
    fn desk(names: &[(Key, &str)]) -> Desk {
        let mut d = Desk::default();
        for (k, n) in names {
            let color_id = if *k == KICK { 18 } else { 30 };
            d.tracks.insert(*k, Track { name: n.to_string(), color_id, ..Default::default() });
        }
        for (key, format) in [(IE1, FORMAT_NX), (IE3, FORMAT_NX), (LIGHT, FORMAT_STEREO)] {
            let sends = names.iter().map(|(k, _)| (*k, s(-50.0))).collect();
            d.auxes.push(Aux { key: Some(key), format, sends, ..Default::default() });
        }
        d
    }
    const NAMES: [(Key, &str); 6] = [(KICK, "Kick"), (V1, "Vocal 1"), (ME1, "Voc 1 ME"), (V2, "Vocal 2"), (V3, "Vocal 3"), (ME3, "Voc 3 ME")];

    /// As stored by an older version, without names.
    fn slot(aux: Key, vocal: Key, me: Option<Key>) -> Slot {
        Slot { aux, vocal, me, vocal_name: String::new(), me_name: String::new() }
    }
    fn cfg() -> Config {
        Config {
            slots: vec![
                slot(IE1, V1, Some(ME1)),
                slot(IE3, V3, Some(ME3)),
                slot(Key(25, 1), V2, None),
            ],
            ..Default::default()
        }
    }
    fn stored(d: &mut Desk, levels: &[(Key, f64)]) -> Mix {
        let a = d.auxes.iter_mut().find(|a| a.key == Some(IE1)).unwrap();
        for (k, l) in levels {
            a.sends.insert(*k, s(*l));
        }
        capture(d, &cfg(), IE1).unwrap()
    }
    fn result(p: &Plan) -> BTreeMap<Key, f64> {
        p.rows.iter().map(|r| (r.key, if r.to.on { r.to.level } else { MINUS_INF })).collect()
    }
    fn go(d: &Desk, aux: Key, m: &Mix) -> Plan {
        plan(d, &cfg(), aux, m, &BTreeMap::new()).unwrap()
    }
    const MIX: [(Key, f64); 6] = [(KICK, -20.0), (V1, -144.0), (ME1, 0.0), (V2, -11.0), (V3, -9.0), (ME3, -144.0)];

    #[test]
    fn same_position_is_unchanged() {
        let mut d = desk(&NAMES);
        let m = stored(&mut d, &MIX);
        let p = go(&d, IE1, &m);
        assert_eq!(result(&p), MIX.into());
        assert!(!p.moved && changes(&d, IE1, &p).is_empty());
    }

    #[test]
    fn position_1_to_3_swaps_vocal_and_me() {
        let mut d = desk(&NAMES);
        let m = stored(&mut d, &MIX);
        let p = go(&d, IE3, &m);
        // ME3 up instead of ME1, vocal 1 up instead of vocal 3.
        assert_eq!(result(&p), [(KICK, -20.0), (V1, -9.0), (ME1, -144.0), (V2, -11.0), (V3, -144.0), (ME3, 0.0)].into());
        assert!(p.moved && p.unplaced.is_empty() && p.untouched.is_empty());
    }

    #[test]
    fn position_change_with_people_as_channel_names() {
        // Saved: Joao on 1, Lia on 2, Chanel on 3. Next week Joao stands on 3 and Chanel on 1.
        let n = |a, b, c| [(KICK, "Kick"), (V1, a), (ME1, "Voc 1 ME"), (V2, b), (V3, c), (ME3, "Voc 3 ME")];
        let mut d = desk(&n("Joao", "Lia", "Chanel"));
        let m = stored(&mut d, &MIX);
        let p = go(&desk(&n("Chanel", "Lia", "Joao")), IE3, &m);
        assert_eq!(result(&p), [(KICK, -20.0), (V1, -9.0), (ME1, -144.0), (V2, -11.0), (V3, -144.0), (ME3, 0.0)].into());
        // Somebody new on 1 gets the level of the singer who used to be heard there.
        let p = go(&desk(&n("Maria", "Lia", "Joao")), IE3, &m);
        assert_eq!(result(&p)[&V1], -9.0);
        // Lia took position 1, a new singer is on 2: Lia keeps her level, nobody is silent.
        let mut d = desk(&n("Lia", "Maria", "Joao"));
        let p = go(&d, IE3, &m);
        assert_eq!((result(&p)[&V1], p.untouched), (-11.0, vec![V2]));
        d.auxes[1].sends.insert(V2, s(-144.0));
        assert_eq!(result(&go(&d, IE3, &m))[&V2], -25.0);
    }

    #[test]
    fn a_copied_mix_keeps_or_swaps_the_own_voice() {
        let none = BTreeMap::new();
        let mut d = desk(&NAMES);
        let singer = stored(&mut d, &MIX);
        let copy = |m: &Mix, aux, own: &[Key]| plan_copy(&d, &cfg(), aux, m, &none, own).unwrap();
        // Singer to singer: like a change of position.
        assert_eq!(result(&copy(&singer, IE3, &[])), result(&go(&d, IE3, &singer)));
        // Singer to band: the vocal instead of the ME, the own channel stays.
        let p = copy(&singer, LIGHT, &[KICK]);
        assert_eq!(result(&p), [(V1, 0.0), (ME1, -144.0), (V2, -11.0), (V3, -9.0), (ME3, -144.0)].into());
        assert!(!p.slot_missing && p.untouched.is_empty() && p.kept == [KICK]);
        // Band to singer: the own voice stays.
        let band = Mix { slot: None, ..singer };
        let p = copy(&band, IE3, &[]);
        assert_eq!(result(&p), [(KICK, -20.0), (V1, -144.0), (ME1, 0.0), (V2, -11.0)].into());
        assert_eq!(p.kept, [V3, ME3]);
    }

    #[test]
    fn a_vocal_that_would_be_silent_gets_the_quiet_default() {
        let mut d = desk(&NAMES);
        let m = stored(&mut d, &[(V1, -144.0), (ME1, 0.0), (V3, -144.0), (ME3, -144.0)]);
        let p = go(&d, IE3, &m);
        let r = p.rows.iter().find(|r| r.key == V1).unwrap();
        assert_eq!((r.to.level, r.to.on, r.via), (-25.0, true, Via::Quiet));
        assert_eq!(result(&p)[&V3], MINUS_INF); // the own tuned vocal stays off, ME is heard
    }

    #[test]
    fn channels_hidden_at_the_desk_are_left_alone() {
        use crate::osc::{Arg, Msg};
        let mut d = desk(&NAMES);
        let m = stored(&mut d, &[(KICK, -20.0), (V1, -144.0), (ME1, 0.0), (V2, -144.0), (V3, -9.0), (ME3, -144.0)]);
        let mut rows = vec![0u8; 33 * 16];
        rows[0] = 0b1101001; // Kick, Vocal 2, Vocal 3 and ME 3: the last two are the own voice on position 3
        d.apply(&Msg::new("/CP/UpdateHiddenChannels", vec![Arg::I(0), Arg::B(rows)]));
        let p = go(&d, IE3, &m);
        // Vocal 2 is silent, but not brought up to the quiet default.
        assert_eq!(result(&p), [(V1, -9.0), (ME1, -144.0), (V3, -144.0), (ME3, 0.0)].into());
        assert!(p.untouched.is_empty() && p.unplaced.is_empty());
        assert_eq!(plan_exact(&d, IE1, &m).unwrap().rows.len(), 6, "undo brings back everything");
    }

    #[test]
    fn shared_me_channel_is_kept() {
        let mut d = desk(&NAMES);
        let m = stored(&mut d, &MIX);
        let mut c = cfg();
        c.slots[1].me = Some(ME1); // both positions use the same ME channel
        let p = plan(&d, &c, IE3, &m, &BTreeMap::new()).unwrap();
        assert_eq!((result(&p)[&ME1], result(&p)[&V1], result(&p)[&V3]), (0.0, -9.0, MINUS_INF));
    }

    #[test]
    fn without_a_me_channel_the_own_voice_moves_to_the_tuned_one() {
        let mut d = desk(&NAMES);
        let m = stored(&mut d, &MIX);
        let mut c = cfg();
        c.slots[1].me = None;
        let p = plan(&d, &c, IE3, &m, &BTreeMap::new()).unwrap();
        assert_eq!((result(&p)[&V3], result(&p)[&ME1], result(&p)[&V1]), (0.0, MINUS_INF, -9.0));
    }

    #[test]
    fn names_win_over_numbers_and_leftovers_are_listed() {
        let mut d = desk(&NAMES);
        let m = stored(&mut d, &MIX);
        let moved = desk(&[(KICK, "vocal-2"), (V1, "Snare"), (ME1, "Voc 1 ME"), (V2, "KICK"), (V3, "Vocal 3")]);
        let c = Config::default();
        let p = plan(&moved, &c, LIGHT, &m, &BTreeMap::new()).unwrap();
        assert_eq!((result(&p)[&KICK], result(&p)[&V2]), (-11.0, -20.0));
        assert_eq!(p.rows.iter().find(|r| r.key == V1).unwrap().via, Via::Number);
        assert!(p.slot_missing);
        // By hand: Vocal 2 is left out.
        let p = plan(&moved, &c, LIGHT, &m, &[(V2, None)].into()).unwrap();
        assert!(!result(&p).contains_key(&KICK));
        assert_eq!(p.untouched, vec![KICK]);
    }

    #[test]
    fn a_different_color_is_not_matched_by_number() {
        let mut d = desk(&NAMES);
        let m = stored(&mut d, &MIX);
        let other = desk(&[(KICK, "Trumpet"), (V1, "Vocal 1")]);
        let mut other = other;
        other.tracks.get_mut(&KICK).unwrap().color_id = 7;
        let p = plan(&other, &Config::default(), LIGHT, &m, &BTreeMap::new()).unwrap();
        assert!(p.unplaced.iter().any(|s| s.name == "Kick"));
        assert_eq!(p.untouched, vec![KICK]);
    }

    #[test]
    fn pan_between_formats() {
        let to_stereo = |v| convert_pan(v, FORMAT_NX, FORMAT_STEREO, false);
        let to_nx = |v| convert_pan(v, FORMAT_STEREO, FORMAT_NX, false);
        assert_eq!((to_stereo(90.0), to_stereo(-30.0), to_stereo(180.0)), (45.0, -22.5, 0.0));
        assert_eq!((to_nx(45.0), to_nx(-22.5)), (90.0, -30.0));
        assert_eq!(convert_pan(90.0, FORMAT_NX, FORMAT_STEREO, true), -45.0);
        assert_eq!(convert_pan(170.0, FORMAT_NX, FORMAT_NX, true), 170.0);
    }

    #[test]
    fn quieter_changes_come_first() {
        let mut d = desk(&NAMES);
        let m = stored(&mut d, &[(KICK, 0.0), (V2, -55.0)]);
        let p = go(&d, IE3, &m);
        let c = changes(&d, IE3, &p);
        let at = |k| c.iter().position(|(x, _)| *x == k).unwrap();
        assert!(at(V2) < at(KICK));
    }

    #[test]
    fn a_level_on_a_silent_send_that_must_stay_off_is_switched_off_again() {
        let now = Send { on: false, ..s(MINUS_INF) };
        let to = Send { level: -10.0, on: false, pan: 0.0, width: 1.0 };
        let c = difference(&now, &to, false);
        assert_eq!((c.level, c.on), (Some(-10.0), Some(false)));
    }

    /// One more input in front of the vocals: every vocal and ME has the next number.
    fn shifted() -> Desk {
        let k = |i| Key(0, i);
        desk(&[(KICK, "Kick"), (k(1), "Pastor"), (k(2), "Vocal 1"), (k(3), "Voc 1 ME"), (k(4), "Vocal 2"), (k(6), "Vocal 3"), (k(7), "Voc 3 ME")])
    }
    fn names(d: &Desk, p: &Plan) -> BTreeMap<String, f64> {
        result(p).into_iter().map(|(k, l)| (d.track_name(k).to_string(), l)).collect()
    }
    fn expect(v: &[(&str, f64)]) -> BTreeMap<String, f64> {
        v.iter().map(|(n, l)| (n.to_string(), *l)).collect()
    }
    const SAME: [(&str, f64); 6] = [("Kick", -20.0), ("Vocal 1", -144.0), ("Voc 1 ME", 0.0), ("Vocal 2", -11.0), ("Vocal 3", -9.0), ("Voc 3 ME", -144.0)];

    #[test]
    fn channels_that_moved_are_found_by_name() {
        let mut d = desk(&NAMES);
        let mut c = cfg();
        c.slots = c.slots.iter().map(|s| Slot::new(&d, s.aux, s.vocal, s.me)).collect();
        let m = stored(&mut d, &MIX);
        let d = shifted();
        // The slots still have the old numbers, or were set again: the same result.
        let again = Config { slots: c.slots_on(&d), ..c.clone() };
        assert_eq!((again.slots[0].vocal, again.slots[0].me), (Key(0, 2), Some(Key(0, 3))));
        for c in [c, again] {
            let p = plan(&d, &c, IE1, &m, &BTreeMap::new()).unwrap();
            assert_eq!(names(&d, &p), expect(&SAME));
            assert!(!p.moved && p.rows.iter().all(|r| r.via == Via::Name));
            let p = plan(&d, &c, IE3, &m, &BTreeMap::new()).unwrap();
            assert_eq!(names(&d, &p), expect(&[("Kick", -20.0), ("Vocal 1", -9.0), ("Voc 1 ME", -144.0), ("Vocal 2", -11.0), ("Vocal 3", -144.0), ("Voc 3 ME", 0.0)]));
        }
    }

    #[test]
    fn without_slots_a_shift_changes_nothing_but_the_numbers() {
        let mut d = desk(&NAMES);
        let m = stored(&mut d, &MIX);
        let d = shifted();
        let p = plan(&d, &Config::default(), IE1, &m, &BTreeMap::new()).unwrap();
        assert_eq!(names(&d, &p), expect(&SAME));
    }

    #[test]
    fn a_slot_keeps_its_channels_when_the_singer_changes() {
        let mut d = desk(&NAMES);
        let s = Slot::new(&d, IE1, V1, Some(ME1));
        let c = Config { slots: vec![s], ..Default::default() };
        // Another name on the vocal, and the old name on another position.
        d.tracks.get_mut(&V1).unwrap().name = "Maria".into();
        d.tracks.get_mut(&V3).unwrap().name = "Vocal 1".into();
        assert_eq!((c.slots_on(&d)[0].vocal, c.slots_on(&d)[0].me), (V1, Some(ME1)));
        // A session that has nothing to do with it.
        let d = desk(&[(KICK, "Kick"), (V1, "Horn"), (ME1, "Trumpet")]);
        assert!(c.slots_on(&d).is_empty());
    }

    #[test]
    fn a_vocal_switched_off_on_purpose_stays_off_on_the_same_position() {
        let mut d = desk(&NAMES);
        let m = stored(&mut d, &[(V1, -144.0), (ME1, 0.0), (V2, -144.0)]);
        assert_eq!(result(&go(&d, IE1, &m))[&V2], MINUS_INF);
    }
}
