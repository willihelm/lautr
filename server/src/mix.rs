//! Fader logic of the app: + and −, "more me" at the limit, relative group faders.

use crate::desk::{Change, Key, MINUS_INF, Send, round1};
use std::collections::BTreeMap;

/// Faders, + and − go down to here, below there is only -inf. As `FLOOR` in the web app (`fader.ts`).
pub const FLOOR: f64 = -100.0;
/// Below this nobody hears a send, although its fader still moves: the own voice must not be left down there by a loaded mix.
const HEARD: f64 = -60.0;
/// + on a silent source starts here instead of taking many presses.
pub const START: f64 = -40.0;

pub type Sends = BTreeMap<Key, Send>;
pub type Changes = Vec<(Key, Change)>;

pub fn audible(s: &Send) -> bool {
    s.on && s.level > HEARD
}

fn level(v: f64) -> Change {
    Change { level: Some(round1(v)), ..Default::default() }
}

fn active<'a>(sends: &'a Sends, srcs: &'a [Key]) -> Vec<(Key, f64)> {
    srcs.iter().filter_map(|k| sends.get(k).filter(|s| s.on && s.level > MINUS_INF).map(|s| (*k, s.level))).collect()
}

fn loudest(a: &[(Key, f64)]) -> f64 {
    a.iter().map(|(_, l)| *l).fold(MINUS_INF, f64::max)
}

/// One press of +. Raises the sources by `step` until the loudest of them reaches `max`;
/// whatever does not fit is taken away from all other audible sources instead.
pub fn plus(sends: &Sends, srcs: &[Key], step: f64, max: f64) -> Changes {
    let act = active(sends, srcs);
    if act.is_empty() {
        // Everything off: bring it back quietly.
        let known = |k: &&Key| sends.get(k).is_some_and(|s| srcs.len() == 1 || s.level > MINUS_INF);
        let mut pick: Vec<_> = srcs.iter().filter(known).collect();
        if pick.is_empty() {
            pick = srcs.iter().filter(|k| sends.contains_key(k)).collect();
        }
        return pick.into_iter().map(|k| (*k, Change { level: Some(START.min(max)), on: Some(true), ..Default::default() })).collect();
    }
    let top = loudest(&act);
    let want = if top < START { START - top } else { step };
    let room = round1((max - top).clamp(0.0, want));
    let rest = round1(want - room);
    let mut out: Changes = vec![];
    if room > 0.0 {
        out.extend(act.iter().map(|(k, l)| (*k, level(l + room))));
    }
    if rest > 0.0 {
        let others = sends.iter().filter(|(k, s)| !srcs.contains(k) && s.on && s.level > FLOOR);
        out.extend(others.map(|(k, s)| (*k, level((s.level - rest).max(FLOOR)))));
    }
    out
}

/// + while it is held: goes up to `max` and stops there. Only a tap takes something away from the others.
pub fn plus_held(sends: &Sends, srcs: &[Key], step: f64, max: f64) -> Changes {
    let mut out = plus(sends, srcs, step, max);
    out.retain(|(k, _)| srcs.contains(k));
    out
}

/// One press of −: only the sources themselves go down.
pub fn minus(sends: &Sends, srcs: &[Key], step: f64) -> Changes {
    let act = active(sends, srcs);
    if loudest(&act) <= FLOOR {
        return vec![];
    }
    if let [(k, l)] = act[..] {
        return vec![(k, level(if l - step <= FLOOR { MINUS_INF } else { l - step }))];
    }
    // Not to -inf: from there a member would not come back with its group.
    act.iter().map(|(k, l)| (*k, level((l - step).max(MINUS_INF + 0.1)))).collect()
}

/// Everything to silence and to the middle. Off and on stay: + switches a source on by itself.
pub fn reset(sends: &Sends, srcs: &[Key]) -> Changes {
    let zero = Change { level: Some(MINUS_INF), pan: Some(0.0), ..Default::default() };
    srcs.iter().filter(|k| sends.get(k).is_some_and(|s| s.level > MINUS_INF || s.pan != 0.0)).map(|k| (*k, zero)).collect()
}

/// Levels of a group at the moment its fader was touched.
#[derive(Debug, Clone)]
pub struct Grip(Vec<(Key, f64)>);

impl Grip {
    pub fn take(sends: &Sends, srcs: &[Key]) -> Self {
        Self(active(sends, srcs))
    }
    /// Moves the group so that its loudest member sits at `target`; the balance inside stays.
    pub fn moved(&self, target: f64, max: f64) -> Changes {
        if self.0.is_empty() || !target.is_finite() {
            return vec![];
        }
        let delta = target.clamp(FLOOR, max) - loudest(&self.0);
        self.0.iter().map(|(k, l)| (*k, level((l + delta).max(MINUS_INF + 0.1)))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Key = Key(0, 0);
    const B: Key = Key(0, 1);
    const C: Key = Key(0, 2);
    const OFF: Key = Key(0, 3);

    fn mix(a: f64, b: f64, c: f64) -> Sends {
        let s = |level, on| Send { level, on, pan: 0.0, width: 1.0 };
        [(A, s(a, true)), (B, s(b, true)), (C, s(c, true)), (OFF, s(-3.0, false))].into()
    }
    fn levels(c: Changes) -> Vec<(Key, f64)> {
        c.into_iter().map(|(k, c)| (k, c.level.unwrap())).collect()
    }

    #[test]
    fn plus_raises_only_the_source_below_the_limit() {
        assert_eq!(levels(plus(&mix(-5.0, -10.0, -20.0), &[A], 1.0, 10.0)), [(A, -4.0)]);
    }

    #[test]
    fn plus_at_the_limit_lowers_everything_else_that_is_on() {
        assert_eq!(levels(plus(&mix(10.0, -10.0, -20.0), &[A], 1.0, 10.0)), [(B, -11.0), (C, -21.0)]);
    }

    #[test]
    fn the_step_across_the_limit_is_shared() {
        assert_eq!(levels(plus(&mix(9.6, -10.0, -144.0), &[A], 1.0, 10.0)), [(A, 10.0), (B, -10.6)]);
    }

    #[test]
    fn a_held_plus_stops_at_the_limit_and_leaves_the_others_alone() {
        assert_eq!(levels(plus_held(&mix(-5.0, -10.0, -20.0), &[A], 1.0, 0.0)), [(A, -4.0)]);
        assert_eq!(levels(plus_held(&mix(-0.4, -10.0, -20.0), &[A], 1.0, 0.0)), [(A, 0.0)]);
        assert!(plus_held(&mix(0.0, -10.0, -20.0), &[A], 1.0, 0.0).is_empty());
        assert!(plus_held(&mix(3.0, -10.0, -20.0), &[A, B], 1.0, 0.0).is_empty());
    }

    #[test]
    fn others_stop_at_the_floor_and_stay_silent_if_silent() {
        assert_eq!(levels(plus(&mix(10.0, -99.5, -110.0), &[A], 1.0, 10.0)), [(B, -100.0)]);
    }

    #[test]
    fn a_source_above_a_lowered_limit_is_not_pushed_or_pulled() {
        assert_eq!(levels(plus(&mix(8.0, -10.0, -144.0), &[A], 1.0, 5.0)), [(B, -11.0)]);
    }

    #[test]
    fn plus_on_a_silent_source_starts_quietly() {
        assert_eq!(levels(plus(&mix(-144.0, 0.0, 0.0), &[A], 1.0, 10.0)), [(A, -40.0)].to_vec().into_iter().take(1).collect::<Vec<_>>());
        let c = plus(&mix(0.0, 0.0, 0.0), &[OFF], 1.0, 10.0);
        assert_eq!(c, vec![(OFF, Change { level: Some(-40.0), on: Some(true), ..Default::default() })]);
    }

    #[test]
    fn a_group_at_the_limit_keeps_its_balance() {
        assert_eq!(levels(plus(&mix(10.0, 4.0, -20.0), &[A, B, OFF], 1.0, 10.0)), [(C, -21.0)]);
        assert_eq!(levels(plus(&mix(3.0, -4.0, -20.0), &[A, B, OFF], 1.0, 10.0)), [(A, 4.0), (B, -3.0)]);
    }

    #[test]
    fn minus() {
        assert_eq!(levels(super::minus(&mix(-5.0, 0.0, 0.0), &[A], 1.0)), [(A, -6.0)]);
        assert_eq!(levels(super::minus(&mix(-60.0, 0.0, 0.0), &[A], 1.0)), [(A, -61.0)]);
        assert_eq!(levels(super::minus(&mix(-99.5, 0.0, 0.0), &[A], 1.0)), [(A, -144.0)]);
        assert_eq!(levels(super::minus(&mix(-80.0, -143.5, 0.0), &[A, B], 1.0)), [(A, -81.0), (B, -143.9)]);
        assert!(super::minus(&mix(-144.0, 0.0, 0.0), &[A], 1.0).is_empty());
        assert!(super::minus(&mix(-101.0, -120.0, 0.0), &[A, B], 1.0).is_empty());
    }

    #[test]
    fn a_group_fader_can_go_down_and_back_without_losing_the_balance() {
        let mut m = mix(0.0, -30.0, 5.0);
        for target in [-100.0, 0.0] {
            for (k, l) in levels(Grip::take(&m, &[A, B]).moved(target, 10.0)) {
                m.get_mut(&k).unwrap().level = l;
            }
        }
        assert_eq!((m[&A].level, m[&B].level, m[&C].level), (0.0, -30.0, 5.0));
        assert_eq!(levels(Grip::take(&m, &[A, B]).moved(99.0, 10.0)), [(A, 10.0), (B, -20.0)]);
    }
}
