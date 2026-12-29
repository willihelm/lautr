//! Settings the engineer edits in the admin view. Stored as one JSON document.

use crate::desk::{Desk, Key, MINUS_INF};
use regex_lite::Regex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::LazyLock;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Config {
    /// dB per press of + or −.
    pub step: f64,
    /// Upper limit of every fader. + stops earlier, see `plus_limit`.
    pub max_level: f64,
    /// Upper limit of the aux master, the overall volume of a mix.
    pub max_master: f64,
    /// Level a vocal gets when a change of position would leave it silent.
    pub quiet_default: f64,
    pub recall_locked: bool,
    pub mix_locked: bool,
    /// Auxes musicians do not see. All others are open to them.
    pub hidden_auxes: Vec<Key>,
    /// Vocal and untuned "ME" channel of every vocal aux.
    pub slots: Vec<Slot>,
    /// Sources no musician needs to see.
    pub hidden: Vec<Key>,
    pub groups: Groups,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Slot {
    pub aux: Key,
    pub vocal: Key,
    pub me: Option<Key>,
    /// Names at the time the slot was set, to find the channels again when numbers have moved.
    #[serde(default)]
    pub vocal_name: String,
    #[serde(default)]
    pub me_name: String,
}

impl Slot {
    pub fn new(desk: &Desk, aux: Key, vocal: Key, me: Option<Key>) -> Self {
        let name = |k| desk.track_name(k).to_string();
        Self { aux, vocal, me, vocal_name: name(vocal), me_name: me.map(name).unwrap_or_default() }
    }

    /// The channels of this slot in the session that is open now, None if they cannot be told.
    /// ME channels keep their name, vocal channels are often named after today's singer.
    fn on(&self, d: &Desk) -> Option<Self> {
        let ok = |k: Key, n: &str| n.is_empty() || d.track_name(k) == n;
        if ok(self.vocal, &self.vocal_name) && self.me.is_none_or(|m| ok(m, &self.me_name)) {
            return Some(self.clone());
        }
        let find = |g: i32, n: &str| d.tracks.iter().find(|(k, t)| k.0 == g && t.name == n).map(|(k, _)| *k);
        let color = |k: Key| d.tracks.get(&k).map(|t| t.color_id);
        let Some(m) = self.me else {
            // Not found anywhere: the channel has a new singer.
            return Some(Self::new(d, self.aux, find(self.vocal.0, &self.vocal_name).unwrap_or(self.vocal), None));
        };
        let (vocal, me) = match if ok(m, &self.me_name) { Some(m) } else { find(m.0, &self.me_name) } {
            Some(me) => {
                let beside = Some(Key(self.vocal.0, self.vocal.1 + me.1 - m.1)).filter(|k| color(*k).is_some() && color(*k) == color(me));
                let named = find(self.vocal.0, &self.vocal_name);
                (if me == m { beside.or(named) } else { named.or(beside) }?, me)
            }
            None if ok(self.vocal, &self.vocal_name) && color(m).is_some() && color(m) == color(self.vocal) => (self.vocal, m),
            None => return None,
        };
        Some(Self::new(d, self.aux, vocal, Some(me)))
    }
}

/// Changes on top of the groups that follow from the channel colors ("c18" = color 18).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Groups {
    pub names: BTreeMap<String, String>,
    pub custom: Vec<CustomGroup>,
    pub assign: BTreeMap<Key, String>,
    pub order: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CustomGroup {
    pub id: String,
    pub name: String,
    pub color: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            step: 1.0,
            max_level: 10.0,
            max_master: 0.0,
            quiet_default: -25.0,
            recall_locked: false,
            mix_locked: false,
            hidden_auxes: vec![],
            slots: vec![],
            hidden: vec![],
            groups: Groups::default(),
        }
    }
}

static IN_EAR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)(^|[\s_-])(ie|iem|in[\s-]?ears?)([\s_-]|\d*$)").unwrap());
static ME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(ME|Me)$").unwrap());

impl Config {
    pub fn sane(mut self) -> Self {
        let f = |v: f64, lo: f64, hi: f64, d: f64| if v.is_finite() { v.clamp(lo, hi) } else { d };
        self.step = f(self.step, 0.1, 6.0, 1.0);
        self.max_level = f(self.max_level, -20.0, 10.0, 10.0);
        self.max_master = f(self.max_master, -20.0, 10.0, 0.0);
        self.quiet_default = f(self.quiet_default, -60.0, 0.0, -25.0);
        self
    }
    /// From here on + lowers everything else: at 0 dB, only the fader itself goes above.
    pub fn plus_limit(&self) -> f64 {
        self.max_level.min(0.0)
    }
    /// The slots with the channels where they are today.
    pub fn slots_on(&self, desk: &Desk) -> Vec<Slot> {
        if desk.tracks.is_empty() {
            return self.slots.clone();
        }
        self.slots.iter().filter_map(|s| s.on(desk)).collect()
    }
    /// Musicians may open this aux.
    pub fn is_mix_aux(&self, key: Key) -> bool {
        !self.hidden_auxes.contains(&key)
    }
}

/// Looks like an in-ear bus by its name. Such a bus is never a source in the mix of somebody else.
pub fn is_in_ear(name: &str) -> bool {
    IN_EAR.is_match(name)
}

/// Suggests vocal and ME channel per aux: "Anna IE" → channel "Anna", and as ME the ME channel
/// that is loudest in that mix right now, otherwise the one right after the vocal.
pub fn suggest_slots(desk: &Desk, cfg: &Config) -> Vec<Slot> {
    let inputs: Vec<(Key, &str)> = desk.tracks.iter().filter(|(k, _)| k.0 == 0).map(|(k, t)| (*k, t.name.trim())).collect();
    let is_me = |k: &Key| ME.is_match(desk.track_name(*k).trim());
    let mut out = vec![];
    for a in &desk.auxes {
        let Some(aux) = a.key.filter(|k| cfg.is_mix_aux(*k)) else { continue };
        let person = IN_EAR.replace(a.name.trim(), "").trim().to_lowercase();
        let Some(vocal) = inputs.iter().find(|(_, n)| !person.is_empty() && n.to_lowercase() == person).map(|(k, _)| *k) else { continue };
        let sends = desk.meant(aux).unwrap_or_default();
        let loudest = sends
            .iter()
            .filter(|(k, s)| k.0 == 0 && is_me(k) && s.on && s.level > MINUS_INF)
            .max_by(|x, y| x.1.level.total_cmp(&y.1.level))
            .map(|(k, _)| *k);
        let next = Some(Key(0, vocal.1 + 1)).filter(is_me);
        // "Bass IE" also has a channel of the same name, but no singer: vocals share their color.
        let color = |k: Key| desk.tracks.get(&k).map(|t| t.color_id);
        if let Some(me) = loudest.or(next).filter(|me| color(*me) == color(vocal)) {
            out.push(Slot::new(desk, aux, vocal, Some(me)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_ear_names() {
        for n in ["Anna IE", "IEM 3", "Bass IEM", "In-Ear 2", "IE Voc 2"] {
            assert!(is_in_ear(n), "{n}");
        }
        for n in ["DrumVerb", "Stage Center", "Friends", "Pier"] {
            assert!(!is_in_ear(n), "{n}");
        }
    }

    #[test]
    fn every_aux_is_open_until_it_is_hidden() {
        assert!(Config::default().is_mix_aux(Key(2, 0)));
        let c = Config { hidden_auxes: vec![Key(2, 0)], ..Config::default() };
        assert!(!c.is_mix_aux(Key(2, 0)) && c.is_mix_aux(Key(25, 0)));
    }

    #[test]
    fn plus_stops_at_zero_or_at_a_lower_limit() {
        let at = |max_level| Config { max_level, ..Config::default() }.plus_limit();
        assert_eq!((at(10.0), at(0.0), at(-6.0)), (0.0, 0.0, -6.0));
    }

    #[test]
    fn old_config_documents_still_load() {
        let c: Config = serde_json::from_str(r#"{"step":0.5,"slots":[{"aux":"25.4","vocal":"0.16","me":null}]}"#).unwrap();
        assert_eq!((c.step, c.max_level, c.max_master, c.slots[0].vocal), (0.5, 10.0, 0.0, Key(0, 16)));
    }
}
