//! "Only this": as long as a finger stays on a channel, everything else is pulled down in this one mix.
//! Never switched off: on and off change the routing inside the desk, it compensates the latency of the plugins anew
//! and mutes for a moment. A level does not do that (docs/PROTOCOL.md). The price is that only we know the levels
//! meanwhile, so they are noted before anything is written and until the desk has them back. The rest of the server
//! sees the mix as the musician made it (`Desk::meant`), so nobody stores the silence.

use crate::desk::{Change, Desk, ECHO_TIME, Key, MINUS_INF, Send, round1};
use crate::mix::audible;
use crate::osc::Msg;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// By aux.
pub type Solos = BTreeMap<Key, Solo>;

/// Kept in the database as well: if the server dies meanwhile, the next one brings the levels back.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Solo {
    session: String,
    /// Where the channels belong that we pulled down. Only those that are still at `DOWN` are ours to move.
    levels: BTreeMap<Key, f64>,
    /// What is to be heard.
    #[serde(skip)]
    srcs: Vec<Key>,
    /// Connection of the phone.
    #[serde(skip)]
    by: u64,
    /// When the finger came down. None: it is up again.
    #[serde(skip)]
    began: Option<Instant>,
    /// None: it is over, all levels go back.
    #[serde(skip)]
    until: Option<Instant>,
    #[serde(skip)]
    epoch: u64,
    /// Since when it is over and there was nothing left to write.
    #[serde(skip)]
    quiet: Option<Instant>,
}

/// Silent, but not -inf: when a level leaves -inf the desk switches the send on, even if it is on already. Nobody
/// else uses this value, so it also tells which channels are still as we left them.
pub const DOWN: f64 = -120.0;
/// The phone repeats that the finger is still there. Without a word for this long it is over.
const HOLD: Duration = Duration::from_millis(1500);
/// A finger that never leaves, or a phone that only thinks so: after this time the mix is back anyway.
const LONGEST: Duration = Duration::from_secs(10);
const TALKBACK: i32 = 8;

fn down(level: f64) -> bool {
    (level - DOWN).abs() < 0.051
}

impl Solo {
    fn holds(&self, src: Key) -> bool {
        self.until.is_some() && !self.srcs.contains(&src)
    }
    /// Somebody moved this one at the desk.
    pub fn moved(&mut self, src: Key, level: f64) {
        if let Some(l) = self.levels.get_mut(&src).filter(|_| !down(level)) {
            *l = round1(level);
        }
    }
}

impl Desk {
    /// The mix as the musician made it: what a solo has pulled down for a moment counts with its own level.
    pub fn meant(&self, aux: Key) -> Option<BTreeMap<Key, Send>> {
        let mut sends = self.aux(aux)?.sends.clone();
        if let Some(s) = self.solos.get(&aux).filter(|s| s.session == self.session) {
            for (k, level) in &s.levels {
                if let Some(x) = sends.get_mut(k).filter(|x| down(x.level)) {
                    x.level = *level;
                }
            }
        }
        Some(sends)
    }

    /// `note` has to store all solos before anything is written. None if that failed or the finger is there for too
    /// long: then nothing happens.
    pub fn start_solo(&mut self, aux: Key, srcs: &[Key], by: u64, note: impl FnOnce(&Solos) -> bool) -> Option<Vec<Msg>> {
        let (now, epoch) = (Instant::now(), self.epoch);
        let mut same = self.solos.get_mut(&aux).filter(|s| s.epoch == epoch && s.by == by && s.srcs == srcs);
        // Also after a gap in the Wi-Fi it is still the same finger.
        let began = same.as_ref().and_then(|s| s.began).unwrap_or(now);
        let until = Some((now + HOLD).min(began + LONGEST));
        if let Some(s) = same.as_mut().filter(|s| s.began.is_some()) {
            if now - began >= LONGEST {
                s.quiet = Some(now); // remembered as long as the phone repeats it, or it would start again
                return None;
            }
            if s.until.is_some() {
                s.until = until;
                return Some(vec![]);
            }
        }
        let Some(sends) = self.aux(aux).filter(|a| a.fresh).and_then(|_| self.meant(aux)) else { return Some(vec![]) };
        if !srcs.iter().any(|k| sends.get(k).is_some_and(audible)) {
            self.let_go(|a, _| a == aux);
            return Some(self.give_back(aux));
        }
        // The engineer must be able to talk to the musician, and what is hidden is not the musician's business.
        let ours = |k: &Key| !srcs.contains(k) && k.0 != TALKBACK && !self.hidden(aux, *k);
        let others: Vec<(Key, f64)> = sends.iter().filter(|(k, s)| s.on && s.level > DOWN + 0.1 && ours(k)).map(|(k, s)| (*k, s.level)).collect();
        // From one channel to the next: what is already down stays there.
        let before = self.solos.remove(&aux).filter(|s| s.session == self.session);
        let mut levels = before.as_ref().map(|s| s.levels.clone()).unwrap_or_default();
        levels.extend(others.iter().copied());
        self.solos.insert(aux, Solo { session: self.session.clone(), levels, srcs: srcs.to_vec(), by, began: Some(began), until, epoch, quiet: None });
        if !note(&self.solos) {
            self.solos.remove(&aux);
            self.solos.extend(before.map(|s| (aux, Solo { began: None, until: None, ..s })));
            return None;
        }
        let mut out = vec![];
        for (k, _) in others {
            if !self.is_down(aux, k) {
                out.extend(self.write_send(aux, k, Change { level: Some(DOWN), ..Default::default() }));
            }
        }
        out.extend(self.give_back(aux));
        Some(out)
    }

    fn is_down(&self, aux: Key, src: Key) -> bool {
        self.aux(aux).and_then(|a| a.sends.get(&src)).is_some_and(|s| down(s.level))
    }

    /// Everything that is still down and does not have to be any more.
    fn give_back(&mut self, aux: Key) -> Vec<Msg> {
        let Some(s) = self.solos.get(&aux) else { return vec![] };
        let back: Vec<(Key, f64)> = s.levels.iter().filter(|(k, l)| !s.holds(**k) && !down(**l) && self.is_down(aux, **k)).map(|(k, l)| (*k, *l)).collect();
        back.into_iter().flat_map(|(k, l)| self.write_send(aux, k, Change { level: Some(l), ..Default::default() })).collect()
    }

    /// `write_send` for what people do: the level of a channel that is down right now is only noted for later.
    pub fn change_send(&mut self, aux: Key, src: Key, mut c: Change) -> Vec<Msg> {
        let is_down = self.is_down(aux, src);
        if let (Some(v), Some(s)) = (c.level.filter(|v| v.is_finite()), self.solos.get_mut(&aux))
            && s.levels.contains_key(&src)
        {
            s.levels.insert(src, round1(v.clamp(MINUS_INF, 10.0)));
            if is_down && s.holds(src) {
                c.level = None;
            }
        }
        self.write_send(aux, src, c)
    }

    /// The levels go back with the next `settle_solos`.
    pub fn let_go(&mut self, which: impl Fn(Key, u64) -> bool) {
        self.solos.iter_mut().filter(|(k, s)| which(**k, s.by)).for_each(|(_, s)| (s.began, s.until) = (None, None));
    }

    /// Called a few times per second. Ends what is over, and forgets a solo only when the desk has confirmed all levels:
    /// the connection may be lost with them on the way. After a scene, a restart or a lost connection it waits for the
    /// table. Whatever is not down in there has a new level, and that one counts.
    pub fn settle_solos(&mut self) -> Vec<Msg> {
        if !self.connected || self.session.is_empty() {
            return vec![];
        }
        let (now, epoch, session) = (Instant::now(), self.epoch, self.session.clone());
        self.solos.retain(|_, s| s.session == session);
        let mut out = vec![];
        for aux in self.solos.keys().copied().collect::<Vec<_>>() {
            let Some(loaded) = self.aux(aux).filter(|a| a.fresh).map(|a| a.loaded()) else { continue };
            let Some(s) = self.solos.get_mut(&aux) else { continue };
            if s.epoch != epoch || s.until.is_some_and(|t| t < now) {
                (s.epoch, s.until) = (epoch, None);
            }
            let (over, quiet) = (s.until.is_none(), s.quiet);
            let levels: Vec<Key> = s.levels.keys().copied().collect();
            let mut msgs = self.give_back(aux);
            if over && msgs.is_empty() && quiet.is_some() {
                if !loaded || quiet.is_some_and(|t| now - t < ECHO_TIME) {
                    continue;
                }
                if !levels.iter().any(|k| self.unconfirmed(aux, *k)) {
                    self.solos.remove(&aux);
                    continue;
                }
                msgs = self.ask_again(aux);
            }
            out.extend(msgs);
            if let Some(s) = self.solos.get_mut(&aux) {
                s.quiet = Some(now);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desk::Event;
    use crate::desk::tests::desk;
    use crate::osc::Arg;

    const ANNA: Key = Key(25, 4);
    const KICK: Key = Key(0, 0);
    const SNARE: Key = Key(0, 1);

    /// Kick at -2.5 and snare at -7, both to be heard, and the desk has confirmed it.
    fn both() -> Desk {
        let mut d = desk();
        d.connected = true;
        d.session = "show".into();
        d.write_send(ANNA, SNARE, Change { level: Some(-7.0), on: Some(true), ..Default::default() });
        d.forget_pending(ANNA);
        d
    }
    fn levels(d: &Desk) -> [f64; 2] {
        [KICK, SNARE].map(|k| d.aux(ANNA).unwrap().sends[&k].level)
    }
    fn meant(d: &Desk) -> [f64; 2] {
        [KICK, SNARE].map(|k| d.meant(ANNA).unwrap()[&k].level)
    }
    fn solo(d: &mut Desk, src: Key) -> Vec<Msg> {
        d.start_solo(ANNA, &[src], 1, |_| true).unwrap()
    }
    fn end(d: &mut Desk) -> Vec<Msg> {
        d.let_go(|_, _| true);
        d.settle_solos()
    }
    fn to(level: f64) -> Change {
        Change { level: Some(level), ..Default::default() }
    }
    /// The desk says that a level is there now.
    fn told(d: &mut Desk, src: Key, level: f64) -> Option<Event> {
        d.apply(&Msg::new("/Notify/Aux/Send/Gain", vec![Arg::I(src.0), Arg::I(src.1), Arg::I(1), Arg::D(level), Arg::T]))
    }
    /// All levels were read again, after a scene or a new connection.
    fn read_again(d: &mut Desk, now: [f64; 2]) {
        d.invalidate();
        let a = d.auxes.iter_mut().find(|a| a.key == Some(ANNA)).unwrap();
        (a.fresh, a.seen) = (true, 0xff);
        [KICK, SNARE].iter().zip(now).for_each(|(k, l)| a.sends.get_mut(k).unwrap().level = l);
    }
    fn later(d: &mut Desk) {
        let s = d.solos.get_mut(&ANNA).unwrap();
        s.quiet = s.quiet.and_then(|t| t.checked_sub(ECHO_TIME * 2));
    }

    #[test]
    fn pulls_the_others_down_and_up_again_and_nobody_else_sees_it() {
        let mut d = both();
        let before = d.aux(ANNA).unwrap().sends.clone();
        let mut all = solo(&mut d, KICK);
        assert_eq!((levels(&d), d.meant(ANNA).unwrap()), ([-2.5, DOWN], before.clone()));
        assert!(solo(&mut d, KICK).is_empty(), "the finger is still there");
        assert!(d.settle_solos().is_empty());
        all.extend(end(&mut d));
        assert_eq!(d.aux(ANNA).unwrap().sends, before);
        // On and off, or a level that leaves -inf, change the routing of the desk: the in-ear would drop out.
        let wrote: Vec<_> = all.iter().map(|m| (m.addr.as_str(), m.num(3).unwrap())).collect();
        assert_eq!(wrote, [("/Set/Aux/Send/Gain", DOWN), ("/Set/Aux/Send/Gain", -7.0)]);
    }

    /// As if the finger had come down this much earlier.
    fn held_for(d: &mut Desk, t: Duration) {
        let s = d.solos.get_mut(&ANNA).unwrap();
        (s.began, s.until) = (s.began.and_then(|b| b.checked_sub(t)), s.until.and_then(|u| u.checked_sub(t)));
    }

    #[test]
    fn a_finger_that_never_leaves_gets_the_mix_back() {
        let mut d = both();
        solo(&mut d, KICK);
        // The phone repeats it all the time, but the end comes closer.
        held_for(&mut d, LONGEST - Duration::from_millis(300));
        d.start_solo(ANNA, &[KICK], 1, |_| true).unwrap();
        let left = d.solos[&ANNA].until.unwrap() - Instant::now();
        assert!(left <= Duration::from_millis(300), "{left:?}");
        held_for(&mut d, Duration::from_millis(400));
        assert_eq!((d.settle_solos().len(), levels(&d)), (1, [-2.5, -7.0]));
        // It must not begin again, no matter how long the phone goes on.
        for _ in 0..3 {
            later(&mut d);
            assert!(d.start_solo(ANNA, &[KICK], 1, |_| true).is_none());
            assert!(d.settle_solos().is_empty() && !d.solos.is_empty());
        }
        assert_eq!(levels(&d), [-2.5, -7.0]);
        // Another channel, or the finger up and down again, is a new one.
        solo(&mut d, SNARE);
        assert_eq!(levels(&d), [DOWN, -7.0]);
        held_for(&mut d, LONGEST);
        d.settle_solos();
        assert!(d.start_solo(ANNA, &[SNARE], 1, |_| true).is_none());
        d.let_go(|_, by| by == 1);
        solo(&mut d, SNARE);
        assert_eq!(levels(&d), [DOWN, -7.0]);
    }

    #[test]
    fn a_gap_in_the_wifi_does_not_start_the_time_anew() {
        let mut d = both();
        solo(&mut d, KICK);
        held_for(&mut d, Duration::from_secs(6));
        d.settle_solos();
        assert_eq!(levels(&d), [-2.5, -7.0], "no word for too long");
        solo(&mut d, KICK);
        assert_eq!(levels(&d), [-2.5, DOWN]);
        held_for(&mut d, Duration::from_secs(4));
        assert!(d.start_solo(ANNA, &[KICK], 1, |_| true).is_none());
        d.settle_solos();
        assert_eq!(levels(&d), [-2.5, -7.0]);
    }

    #[test]
    fn no_solo_for_something_silent_and_nothing_silent_is_touched() {
        let mut d = desk(); // the snare is off at -inf
        (d.connected, d.session) = (true, "show".into());
        assert!(solo(&mut d, SNARE).is_empty() && d.solos.is_empty());
        assert!(solo(&mut d, KICK).is_empty(), "a level would switch the snare on");
        assert!(end(&mut d).is_empty());
        assert_eq!(levels(&d), [-2.5, MINUS_INF]);
    }

    #[test]
    fn what_is_hidden_is_left_alone() {
        let mut d = both();
        let mut rows = vec![0u8; 33 * 16];
        rows[0] = 0b10;
        d.apply(&Msg::new("/CP/UpdateHiddenChannels", vec![Arg::I(0), Arg::B(rows)]));
        assert!(solo(&mut d, KICK).is_empty());
    }

    #[test]
    fn from_one_channel_to_the_next() {
        let mut d = both();
        solo(&mut d, KICK);
        solo(&mut d, SNARE);
        assert_eq!((levels(&d), meant(&d)), ([DOWN, -7.0], [-2.5, -7.0]));
        end(&mut d);
        // Again before the desk has confirmed anything.
        solo(&mut d, KICK);
        end(&mut d);
        assert_eq!(levels(&d), [-2.5, -7.0]);
    }

    #[test]
    fn nothing_happens_if_the_levels_cannot_be_noted() {
        let mut d = both();
        assert!(d.start_solo(ANNA, &[KICK], 1, |_| false).is_none());
        assert!(d.solos.is_empty() && levels(&d) == [-2.5, -7.0]);
        // The one before ends.
        solo(&mut d, KICK);
        assert!(d.start_solo(ANNA, &[SNARE], 1, |_| false).is_none());
        d.settle_solos();
        assert_eq!(levels(&d), [-2.5, -7.0]);
    }

    #[test]
    fn the_levels_are_noted_before_the_first_message() {
        let mut d = both();
        let mut noted = String::new();
        d.start_solo(ANNA, &[KICK], 1, |all| {
            noted = serde_json::to_string(all).unwrap();
            true
        });
        assert!(noted.contains(r#""0.1":-7.0"#), "{noted}");
    }

    #[test]
    fn what_is_moved_on_a_phone_meanwhile_is_heard_afterwards() {
        let mut d = both();
        solo(&mut d, KICK);
        assert!(d.change_send(ANNA, SNARE, to(-12.0)).is_empty(), "it stays silent");
        assert_eq!((levels(&d), meant(&d)), ([-2.5, DOWN], [-2.5, -12.0]));
        assert_eq!(d.change_send(ANNA, KICK, to(-4.0)).len(), 1);
        // Switched off on purpose: the level comes back, on it does not.
        d.change_send(ANNA, SNARE, Change { on: Some(false), ..Default::default() });
        end(&mut d);
        assert_eq!((levels(&d), d.aux(ANNA).unwrap().sends[&SNARE].on), ([-4.0, -12.0], false));
    }

    #[test]
    fn what_is_moved_at_the_desk_meanwhile_stays_there() {
        let mut d = both();
        solo(&mut d, KICK);
        told(&mut d, SNARE, DOWN);
        assert!(told(&mut d, SNARE, -20.0).is_some());
        assert_eq!(meant(&d), [-2.5, -20.0]);
        assert_eq!(d.change_send(ANNA, SNARE, to(-19.0)).len(), 1, "not ours any more, so a phone moves it at once");
        assert!(end(&mut d).is_empty());
        assert_eq!(levels(&d), [-2.5, -19.0]);
    }

    #[test]
    fn a_move_at_the_desk_in_the_same_moment_is_not_lost() {
        let mut d = both();
        solo(&mut d, KICK);
        // The engineer was faster, so their level comes first and then ours.
        told(&mut d, SNARE, -20.0);
        end(&mut d);
        told(&mut d, SNARE, DOWN);
        assert_eq!(meant(&d), [-2.5, -20.0]);
        assert_eq!(d.settle_solos().len(), 1);
        assert_eq!(levels(&d), [-2.5, -20.0]);
    }

    #[test]
    fn after_a_scene_only_what_is_still_down_comes_back() {
        for (now, want) in [(DOWN, -7.0), (-3.0, -3.0), (MINUS_INF, MINUS_INF)] {
            let mut d = both();
            solo(&mut d, KICK);
            d.invalidate();
            assert!(d.settle_solos().is_empty(), "the levels are not known yet");
            read_again(&mut d, [-30.0, now]);
            assert_eq!(meant(&d), [-30.0, want]);
            d.settle_solos();
            assert_eq!(levels(&d), [-30.0, want]);
        }
    }

    #[test]
    fn a_restart_brings_the_levels_back() {
        let mut d = both();
        solo(&mut d, KICK);
        let stored: Solos = serde_json::from_str(&serde_json::to_string(&d.solos).unwrap()).unwrap();
        let next = || {
            let mut d = both();
            read_again(&mut d, [-2.5, DOWN]);
            d.solos = stored.clone();
            d
        };
        let mut d = next();
        assert_eq!(meant(&d), [-2.5, -7.0], "nobody may store the silence in between");
        assert_eq!((d.settle_solos().len(), levels(&d)), (1, [-2.5, -7.0]));
        // Another show file has nothing to do with it.
        let mut d = next();
        d.session = "other".into();
        assert_eq!(meant(&d), [-2.5, DOWN]);
        assert!(d.settle_solos().is_empty() && d.solos.is_empty());
    }

    #[test]
    fn levels_that_got_lost_with_the_connection_are_written_again() {
        let mut d = both();
        solo(&mut d, KICK);
        assert_eq!(end(&mut d).len(), 1);
        d.disconnected();
        assert!(d.settle_solos().is_empty());
        d.connected = true;
        read_again(&mut d, [-2.5, DOWN]);
        assert_eq!((d.settle_solos().len(), levels(&d)), (1, [-2.5, -7.0]));
    }

    #[test]
    fn a_solo_is_forgotten_when_the_desk_has_confirmed_the_levels() {
        let mut d = both();
        solo(&mut d, KICK);
        end(&mut d);
        d.settle_solos();
        assert!(!d.solos.is_empty(), "too early");
        // No word from the desk: ask.
        later(&mut d);
        assert_eq!(d.settle_solos()[0].addr, "/Get/Sends");
        later(&mut d);
        assert!(d.settle_solos().is_empty() && !d.solos.is_empty(), "no answer yet");
        read_again(&mut d, [-2.5, DOWN]);
        assert_eq!(d.settle_solos().len(), 1);
        told(&mut d, SNARE, -7.0);
        later(&mut d);
        assert!(d.settle_solos().is_empty() && d.solos.is_empty());
    }
}
