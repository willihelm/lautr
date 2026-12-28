//! "Only this": as long as a finger stays on a channel, everything else is switched off in this one mix.
//! Levels are never touched, so in the worst case something stays muted that one tap brings back. The rest
//! of the server sees the mix as the musician made it (`Desk::meant`), so nobody stores the silence.

use crate::desk::{Change, Desk, Key, MINUS_INF, Send};
use crate::mix::audible;
use crate::osc::Msg;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// Kept in the database as well: if the server dies meanwhile, the next one switches everything on again.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Solo {
    session: String,
    /// What we switched off, with its level at that moment.
    off: BTreeMap<Key, f64>,
    #[serde(skip)]
    srcs: Vec<Key>,
    /// Connection of the phone.
    #[serde(skip)]
    by: u64,
    #[serde(skip)]
    until: Option<Instant>,
    #[serde(skip)]
    epoch: u64,
}

/// The phone repeats that the finger is still there. Without a word for this long it is over.
const HOLD: Duration = Duration::from_millis(1500);
const TALKBACK: i32 = 8;

impl Desk {
    /// The mix as the musician made it: what a solo has switched off for a moment counts as on.
    pub fn meant(&self, aux: Key) -> Option<BTreeMap<Key, Send>> {
        let mut sends = self.aux(aux)?.sends.clone();
        if let Some(s) = self.solos.get(&aux).filter(|s| s.epoch == self.epoch) {
            s.off.keys().for_each(|k| {
                if let Some(x) = sends.get_mut(k) {
                    x.on = true;
                }
            });
        }
        Some(sends)
    }

    /// None if there is nothing to hear on these sources.
    pub fn start_solo(&mut self, aux: Key, srcs: &[Key], by: u64) -> Option<Vec<Msg>> {
        let until = Some(Instant::now() + HOLD);
        let epoch = self.epoch;
        if let Some(s) = self.solos.get_mut(&aux).filter(|s| s.epoch == epoch && s.by == by && s.srcs == srcs) {
            s.until = until;
            return Some(vec![]);
        }
        let mut out = self.end_solo(aux);
        let a = self.aux(aux).filter(|a| a.fresh)?;
        if !srcs.iter().any(|k| a.sends.get(k).is_some_and(audible)) {
            return Some(out).filter(|o| !o.is_empty());
        }
        // The engineer must be able to talk to the musician, and what is hidden is not the musician's business.
        let ours = |k: &Key| !srcs.contains(k) && k.0 != TALKBACK && !self.hidden(aux, *k);
        let off: BTreeMap<Key, f64> = a.sends.iter().filter(|(k, s)| s.on && s.level > MINUS_INF && ours(k)).map(|(k, s)| (*k, s.level)).collect();
        for k in off.keys() {
            out.extend(self.write_send(aux, *k, Change { on: Some(false), ..Default::default() }));
        }
        self.solos.insert(aux, Solo { session: self.session.clone(), off, srcs: srcs.to_vec(), by, until, epoch });
        Some(out)
    }

    /// Switches everything on again that is still as we left it.
    pub fn end_solo(&mut self, aux: Key) -> Vec<Msg> {
        let Some(s) = self.solos.remove(&aux) else { return vec![] };
        let Some(a) = self.aux(aux).filter(|_| s.session == self.session) else { return vec![] };
        let still = |k: &Key, level: f64| a.sends.get(k).is_some_and(|x| !x.on && (s.epoch == self.epoch || (x.level - level).abs() < 0.051));
        // After a scene or a restart: if anything is different the desk has a mix of its own now.
        if s.epoch != self.epoch && !s.off.iter().all(|(k, l)| still(k, *l)) {
            return vec![];
        }
        let back: Vec<Key> = s.off.iter().filter(|(k, l)| still(k, **l)).map(|(k, _)| *k).collect();
        back.into_iter().flat_map(|k| self.write_send(aux, k, Change { on: Some(true), ..Default::default() })).collect()
    }

    /// Somebody switched this one on or off on purpose.
    pub fn leave_out_of_solo(&mut self, aux: Key, src: Key) {
        if let Some(s) = self.solos.get_mut(&aux) {
            s.off.remove(&src);
        }
    }

    /// They end with the next look at `finished_solos`.
    pub fn let_go(&mut self, which: impl Fn(Key, u64) -> bool) {
        self.solos.iter_mut().filter(|(k, s)| which(**k, s.by)).for_each(|(_, s)| s.until = None);
    }

    /// Solos that are over and can be ended now. After a scene or a lost connection that has to wait for the levels.
    pub fn finished_solos(&mut self) -> Vec<Key> {
        if !self.connected || self.session.is_empty() {
            return vec![];
        }
        let (session, epoch) = (self.session.clone(), self.epoch);
        let over = |s: &Solo| s.epoch != epoch || s.until.is_none_or(|t| t < Instant::now());
        let done: Vec<Key> = self.solos.iter().filter(|(_, s)| s.session != session || over(s)).map(|(k, _)| *k).collect();
        done.into_iter().filter(|k| self.solos[k].session != session || self.aux(*k).is_some_and(|a| a.fresh)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desk::tests::desk;

    const ANNA: Key = Key(25, 4);
    const KICK: Key = Key(0, 0);
    const SNARE: Key = Key(0, 1);

    /// Kick and snare, both to be heard.
    fn both() -> Desk {
        let mut d = desk();
        d.connected = true;
        d.session = "show".into();
        d.write_send(ANNA, SNARE, Change { level: Some(-7.0), on: Some(true), ..Default::default() });
        d
    }
    fn on(d: &Desk) -> [bool; 2] {
        [KICK, SNARE].map(|k| d.aux(ANNA).unwrap().sends[&k].on)
    }

    #[test]
    fn switches_the_others_off_and_on_again_and_nobody_else_sees_it() {
        let mut d = both();
        let before = d.aux(ANNA).unwrap().sends.clone();
        assert_eq!(d.start_solo(ANNA, &[KICK], 1).unwrap().len(), 1);
        assert_eq!((on(&d), d.meant(ANNA).unwrap()), ([true, false], before.clone()));
        assert!(d.start_solo(ANNA, &[KICK], 1).unwrap().is_empty(), "the finger is still there");
        assert!(d.finished_solos().is_empty());
        assert_eq!(d.end_solo(ANNA).len(), 1);
        assert_eq!(d.aux(ANNA).unwrap().sends, before);
        assert!(d.end_solo(ANNA).is_empty());
    }

    #[test]
    fn no_solo_for_something_silent() {
        let mut d = desk(); // the snare is off
        assert!(d.start_solo(ANNA, &[SNARE], 1).is_none());
        assert!(on(&d)[0] && d.solos.is_empty());
    }

    #[test]
    fn what_was_switched_on_purpose_stays() {
        let mut d = both();
        d.start_solo(ANNA, &[KICK], 1);
        d.leave_out_of_solo(ANNA, SNARE);
        assert!(!d.meant(ANNA).unwrap()[&SNARE].on);
        assert!(d.end_solo(ANNA).is_empty() && !on(&d)[1]);
    }

    #[test]
    fn after_a_scene_only_if_the_mix_is_the_same() {
        for (level, back) in [(-7.0, true), (-3.0, false)] {
            let mut d = both();
            d.start_solo(ANNA, &[KICK], 1);
            d.invalidate();
            assert!(d.finished_solos().is_empty(), "the levels are not known yet");
            let a = d.auxes.iter_mut().find(|a| a.key == Some(ANNA)).unwrap();
            a.fresh = true;
            a.sends.get_mut(&SNARE).unwrap().level = level;
            assert_eq!(d.finished_solos(), [ANNA]);
            d.end_solo(ANNA);
            assert_eq!(on(&d)[1], back);
        }
    }

    #[test]
    fn a_restart_switches_on_again() {
        let mut d = both();
        d.start_solo(ANNA, &[KICK], 1);
        let stored: BTreeMap<Key, Solo> = serde_json::from_str(&serde_json::to_string(&d.solos).unwrap()).unwrap();
        let mut d = both();
        d.epoch = 77;
        d.write_send(ANNA, SNARE, Change { on: Some(false), ..Default::default() });
        d.solos = stored.clone();
        assert_eq!(d.finished_solos(), [ANNA]);
        assert_eq!((d.end_solo(ANNA).len(), on(&d)), (1, [true, true]));
        // Another show file has nothing to do with it.
        d.write_send(ANNA, SNARE, Change { on: Some(false), ..Default::default() });
        (d.session, d.solos) = ("other".into(), stored);
        assert_eq!(d.finished_solos(), [ANNA]);
        assert!(d.end_solo(ANNA).is_empty() && d.solos.is_empty());
    }
}
