//! Every change made with the app, step by step, so that a musician can try things out and go back.
//! Whoever moved a fader since (the engineer at the desk) keeps their value.

use crate::desk::{Change, Field, Key, MINUS_INF, Send};
use crate::mix::Sends;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Faders and positions, one or several channels.
    Drag,
    /// The fader of a group.
    Group,
    /// + and −.
    Tap,
    /// On and off.
    Switch,
    /// A stored mix was loaded …
    Load,
    /// … and taken back.
    Unload,
    /// Everything to silence and to the middle.
    Reset,
}

/// Value before and after. On and off are 1 and 0.
pub type Rows = BTreeMap<(Key, Field), (f64, f64)>;

#[derive(Debug, Clone)]
pub struct Step {
    pub id: u64,
    pub kind: Kind,
    /// What the musician had the finger on. "More me" changes others, too.
    srcs: Vec<Key>,
    /// Two fingers on two faders, whose messages come mixed.
    mixed: bool,
    rows: Rows,
    last: Instant,
    time: i64,
}

/// Where to go.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum To {
    Back,
    Forward,
    /// As it was right after this step, None = before the first one.
    After(Option<u64>),
}

#[derive(Debug, Default)]
pub struct History {
    /// Levels of another epoch are others: nothing to go back to.
    epoch: u64,
    next: u64,
    steps: Vec<Step>,
    /// So many of the steps are done, the rest was taken back.
    at: usize,
}

/// One movement of a finger, or a few quick taps, are one step.
const TOGETHER: Duration = Duration::from_millis(1500);
const KEEP: usize = 300;

fn get(s: &Send, f: Field) -> f64 {
    match f {
        Field::Level => s.level,
        Field::On => s.on as i32 as f64,
        Field::Pan => s.pan,
        Field::Width => s.width,
    }
}
fn same(f: Field, a: f64, b: f64) -> bool {
    (a - b).abs() < if f == Field::Width { 0.006 } else { 0.051 }
}

/// What a single write changed on one source.
pub fn difference(src: Key, before: &Send, after: &Send) -> Rows {
    let all = [Field::Level, Field::On, Field::Pan, Field::Width];
    let mut rows: Rows = all.into_iter().map(|f| ((src, f), (get(before, f), get(after, f)))).filter(|((_, f), (a, b))| !same(*f, *a, *b)).collect();
    // The desk switches a send on by itself when its level leaves -inf. We hear of that a moment later.
    if !before.on && !after.on && before.level <= MINUS_INF && after.level > MINUS_INF {
        rows.insert((src, Field::On), (0.0, 1.0));
    }
    rows
}
pub fn absorb(rows: &mut Rows, new: Rows) {
    for (k, (before, after)) in new {
        rows.entry(k).or_insert((before, after)).1 = after;
    }
}

impl Step {
    fn continues(&self, kind: Kind, srcs: &[Key], now: Instant) -> bool {
        let drags = |k| matches!(k, Kind::Drag | Kind::Group);
        let one_hand = self.srcs == srcs && (self.kind == kind || drags(self.kind) && drags(kind));
        let one_message = self.kind == Kind::Drag && kind == Kind::Drag;
        let two_hands = drags(self.kind) && drags(kind) && (self.mixed || one_message) && self.srcs.iter().any(|k| srcs.contains(k));
        !matches!(kind, Kind::Load | Kind::Unload | Kind::Reset) && now.saturating_duration_since(self.last) < TOGETHER && (one_hand || two_hands)
    }

    /// For the phone, which finds the words.
    pub fn json(&self) -> Value {
        let of = |f: Field| self.rows.iter().filter(move |((k, g), _)| *g == f && self.srcs.contains(k)).map(|(_, v)| *v);
        let loudest = of(Field::Level).reduce(|a, b| (a.0.max(b.0), a.1.max(b.1)));
        let mut channels: Vec<Key> = self.rows.keys().map(|(k, _)| *k).collect();
        channels.dedup();
        json!({
            "id": self.id,
            "kind": match self.kind {
                Kind::Drag | Kind::Group => "drag",
                Kind::Tap => "tap",
                Kind::Switch => "switch",
                Kind::Load => "load",
                Kind::Unload => "unload",
                Kind::Reset => "reset",
            },
            "srcs": self.srcs,
            "time": self.time,
            "count": channels.len(),
            "level": loudest,
            "on": of(Field::On).next().map(|(_, v)| v != 0.0),
            "moved": of(Field::Pan).next().is_some() || of(Field::Width).next().is_some(),
            "others": channels.iter().any(|k| !self.srcs.contains(k)),
        })
    }
}

impl History {
    fn current(&self, epoch: u64) -> bool {
        self.epoch == epoch
    }

    pub fn record(&mut self, epoch: u64, kind: Kind, srcs: &[Key], rows: Rows, now: Instant) {
        if !self.current(epoch) {
            (self.epoch, self.at) = (epoch, 0);
            self.steps.clear();
        }
        if rows.is_empty() {
            return;
        }
        let mut srcs = srcs.to_vec();
        srcs.sort();
        srcs.dedup();
        self.steps.truncate(self.at);
        // Everything since the beginning of this movement becomes one step, also what another finger did meanwhile.
        // But never across a whole mix that was loaded or reset in between.
        let whole = |s: &Step| matches!(s.kind, Kind::Load | Kind::Unload | Kind::Reset);
        let since = self.steps.iter().rposition(whole).map_or(0, |i| i + 1);
        if let Some(i) = self.steps.iter().rposition(|s| s.continues(kind, &srcs, now)).filter(|i| *i >= since) {
            let later = self.steps.split_off(i + 1);
            let s = &mut self.steps[i];
            for more in later {
                s.mixed = true;
                absorb(&mut s.rows, more.rows);
                srcs.extend(more.srcs);
            }
            absorb(&mut s.rows, rows);
            s.rows.retain(|(_, f), (a, b)| !same(*f, *a, *b));
            s.srcs.extend(srcs);
            s.srcs.sort();
            s.srcs.dedup();
            s.last = now;
            if s.rows.is_empty() {
                self.steps.pop(); // back where it was
            }
        } else {
            self.next += 1;
            self.steps.push(Step { id: self.next, kind, srcs, mixed: false, rows, last: now, time: crate::db::now() });
        }
        if self.steps.len() > KEEP {
            self.steps.remove(0);
        }
        self.at = self.steps.len();
    }

    /// Goes there and returns what has to be written for it. None: there is no such step, or it is not allowed.
    pub fn travel(&mut self, epoch: u64, to: To, sends: &Sends, may_load: bool) -> Option<Vec<(Key, Change)>> {
        if !self.current(epoch) {
            return None;
        }
        let goal = match to {
            To::Back => self.at.checked_sub(1)?,
            To::Forward => Some(self.at + 1).filter(|n| *n <= self.steps.len())?,
            To::After(None) => 0,
            To::After(Some(id)) => self.steps.iter().position(|s| s.id == id)? + 1,
        };
        let back = goal < self.at;
        let way = if back { &self.steps[goal..self.at] } else { &self.steps[self.at..goal] };
        if !may_load && way.iter().any(|s| matches!(s.kind, Kind::Load | Kind::Unload)) {
            return None;
        }
        let mut now: BTreeMap<(Key, Field), f64> = BTreeMap::new();
        let mut walk = |s: &Step| {
            for ((k, f), (before, after)) in &s.rows {
                let Some(send) = sends.get(k) else { continue };
                let v = now.entry((*k, *f)).or_insert(get(send, *f));
                let (from, to) = if back { (after, before) } else { (before, after) };
                if same(*f, *v, *from) {
                    *v = *to;
                }
            }
        };
        if back { way.iter().rev().for_each(&mut walk) } else { way.iter().for_each(&mut walk) }
        self.at = goal;

        let mut out: BTreeMap<Key, Change> = BTreeMap::new();
        for ((k, f), v) in now.into_iter().filter(|((k, f), v)| !same(*f, get(&sends[k], *f), *v)) {
            let c = out.entry(k).or_default();
            match f {
                Field::Level => c.level = Some(v),
                Field::On => c.on = Some(v != 0.0),
                Field::Pan => c.pan = Some(v),
                Field::Width => c.width = Some(v),
            }
        }
        // A level on a send at -inf switches it on. What was off has to stay off.
        for (k, c) in &mut out {
            let s = &sends[k];
            if !s.on && s.level <= MINUS_INF && c.level.is_some() && c.on.is_none() {
                c.on = Some(false);
            }
        }
        // Quieter first, louder last, as for loading a mix.
        let mut out: Vec<_> = out.into_iter().collect();
        out.sort_by_key(|(k, c)| c.on == Some(true) || c.level.is_some_and(|l| l > sends[k].level));
        Some(out)
    }

    /// The step a tap on "back" and on "forward" would be about.
    pub fn around(&self, epoch: u64) -> (Option<Value>, Option<Value>) {
        if !self.current(epoch) {
            return (None, None);
        }
        (self.at.checked_sub(1).map(|i| self.steps[i].json()), self.steps.get(self.at).map(Step::json))
    }
    pub fn list(&self, epoch: u64) -> Value {
        let known = self.current(epoch);
        let steps: Vec<_> = self.steps.iter().filter(|_| known).map(Step::json).collect();
        json!({ "at": if known { self.at } else { 0 }, "steps": steps })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Key = Key(0, 0);
    const B: Key = Key(0, 1);
    const C: Key = Key(0, 2);

    /// A mix with its history. Every change comes a while after the one before, unless it is `quick`.
    struct Mix {
        sends: Sends,
        h: History,
        now: Instant,
    }
    impl Mix {
        fn new() -> Self {
            let s = |level| Send { level, on: true, pan: 0.0, width: 1.0 };
            Self { sends: [(A, s(-10.0)), (B, s(-20.0)), (C, s(-30.0))].into(), h: History::default(), now: Instant::now() }
        }
        fn quick(&mut self, kind: Kind, srcs: &[Key], f: impl Fn(&mut Sends)) {
            let before = self.sends.clone();
            f(&mut self.sends);
            let mut rows = Rows::new();
            for (k, s) in &before {
                absorb(&mut rows, difference(*k, s, &self.sends[k]));
            }
            self.now += Duration::from_millis(30);
            self.h.record(1, kind, srcs, rows, self.now);
        }
        fn later(&mut self, kind: Kind, srcs: &[Key], f: impl Fn(&mut Sends)) {
            self.now += Duration::from_secs(5);
            self.quick(kind, srcs, f);
        }
        fn level(&mut self, k: Key, l: f64) {
            self.later(Kind::Drag, &[k], |s| s.get_mut(&k).unwrap().level = l);
        }
        fn go(&mut self, to: To) -> bool {
            let Some(c) = self.h.travel(1, to, &self.sends, true) else { return false };
            for (k, c) in c {
                let s = self.sends.get_mut(&k).unwrap();
                (s.level, s.on, s.pan) = (c.level.unwrap_or(s.level), c.on.unwrap_or(s.on), c.pan.unwrap_or(s.pan));
            }
            true
        }
        fn levels(&self) -> [f64; 3] {
            [A, B, C].map(|k| self.sends[&k].level)
        }
    }

    #[test]
    fn back_and_forward() {
        let mut m = Mix::new();
        m.level(A, -5.0);
        m.level(B, -6.0);
        assert!(m.go(To::Back) && m.levels() == [-5.0, -20.0, -30.0]);
        assert!(m.go(To::Back) && m.levels() == [-10.0, -20.0, -30.0]);
        assert!(!m.go(To::Back));
        assert!(m.go(To::Forward) && m.levels() == [-5.0, -20.0, -30.0]);
        // Something new: what was taken back is gone.
        m.level(C, -1.0);
        assert!(!m.go(To::Forward));
        assert!(m.go(To::Back) && m.go(To::Back) && m.levels() == [-10.0, -20.0, -30.0]);
    }

    #[test]
    fn a_movement_and_quick_taps_are_one_step() {
        let mut m = Mix::new();
        for l in [-9.0, -8.0, -7.0] {
            m.quick(Kind::Drag, &[A], |s| s.get_mut(&A).unwrap().level = l);
        }
        for _ in 0..3 {
            // "More me" at the limit: the others go down.
            m.quick(Kind::Tap, &[A], |s| [B, C].iter().for_each(|k| s.get_mut(k).unwrap().level -= 1.0));
        }
        assert_eq!((m.h.steps.len(), m.levels()), (2, [-7.0, -23.0, -33.0]));
        assert_eq!(m.h.steps[1].json()["others"], true);
        assert!(m.go(To::Back) && m.levels() == [-7.0, -20.0, -30.0]);
        assert!(m.go(To::Back) && m.levels() == [-10.0, -20.0, -30.0]);
    }

    #[test]
    fn two_fingers_do_not_fill_the_list() {
        let mut m = Mix::new();
        for n in 1..20 {
            m.quick(Kind::Group, &[A, B], |s| [A, B].iter().for_each(|k| s.get_mut(k).unwrap().level += 0.1));
            m.quick(Kind::Drag, &[C], |s| s.get_mut(&C).unwrap().level = -30.0 + n as f64);
            m.quick(Kind::Drag, &[A, B], |s| [A, B].iter().for_each(|k| s.get_mut(k).unwrap().pan += 1.0));
        }
        assert!(m.h.steps.len() <= 2, "{}", m.h.steps.len());
        while m.go(To::Back) {}
        assert_eq!((m.levels(), m.sends[&A].pan), ([-10.0, -20.0, -30.0], 0.0));
    }

    #[test]
    fn what_came_back_by_itself_is_no_step() {
        let mut m = Mix::new();
        for on in [false, true] {
            m.quick(Kind::Switch, &[A], |s| s.get_mut(&A).unwrap().on = on);
        }
        assert!(m.h.steps.is_empty() && !m.go(To::Back));
    }

    #[test]
    fn a_fader_moved_at_the_desk_stays() {
        let mut m = Mix::new();
        m.level(A, -5.0);
        m.later(Kind::Tap, &[A, B], |s| [A, B].iter().for_each(|k| s.get_mut(k).unwrap().level += 1.0));
        m.sends.get_mut(&A).unwrap().level = -44.0; // not with the app
        assert!(m.go(To::After(None)));
        assert_eq!(m.levels(), [-44.0, -20.0, -30.0]);
    }

    #[test]
    fn jumps_to_any_step() {
        let mut m = Mix::new();
        for l in [-9.0, -8.0, -7.0, -6.0] {
            m.level(A, l);
        }
        let id = m.h.steps[1].id;
        assert!(m.go(To::After(Some(id))) && m.levels()[0] == -8.0);
        assert!(m.go(To::After(None)) && m.levels()[0] == -10.0);
        assert!(m.go(To::After(Some(id + 2))) && m.levels()[0] == -6.0);
        assert!(!m.go(To::After(Some(999))));
    }

    #[test]
    fn another_scene_ends_the_history_and_a_lock_the_way_across_a_loaded_mix() {
        let mut m = Mix::new();
        m.later(Kind::Load, &[], |s| s.get_mut(&A).unwrap().level = 0.0);
        m.level(B, -3.0);
        let sends = m.sends.clone();
        assert!(m.h.travel(1, To::Back, &sends, false).is_some());
        assert!(m.h.travel(1, To::Back, &sends, false).is_none());
        assert!(m.h.travel(2, To::Back, &sends, true).is_none());
        assert_eq!(m.h.around(2), (None, None));
        assert_eq!(m.h.list(2)["steps"], json!([]));
        m.h.record(2, Kind::Tap, &[A], [((A, Field::Level), (0.0, 1.0))].into(), m.now);
        assert_eq!((m.h.steps.len(), m.h.steps[0].id), (1, 3), "numbers are never used twice");
    }

    #[test]
    fn a_reset_is_a_step_of_its_own_and_what_was_off_stays_off() {
        let mut m = Mix::new();
        m.sends.get_mut(&B).unwrap().on = false;
        for _ in 0..2 {
            m.quick(Kind::Reset, &[A, B, C], |s| s.values_mut().for_each(|s| s.level = MINUS_INF));
            m.quick(Kind::Tap, &[A], |s| s.get_mut(&A).unwrap().level = -40.0);
        }
        assert_eq!(m.h.steps.len(), 4);
        assert!(m.go(To::Back) && m.go(To::Back) && m.go(To::Back));
        let c = m.h.travel(1, To::Back, &m.sends, false).expect("no lock for loading in the way");
        assert_eq!(c.iter().find(|(k, _)| *k == B).unwrap().1, Change { level: Some(-20.0), on: Some(false), ..Default::default() });
    }

    #[test]
    fn a_silent_send_goes_back_to_off() {
        let off = Send { level: MINUS_INF, on: false, pan: 0.0, width: 1.0 };
        let rows = difference(A, &off, &Send { level: -20.0, ..off });
        assert_eq!(rows[&(A, Field::On)], (0.0, 1.0));
        assert!(difference(A, &off, &Send { pan: 5.0, ..off }).len() == 1);
    }
}
