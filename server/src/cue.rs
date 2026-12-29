//! The mix the engineer looks into on the headphones of the desk: its own solo, not the "only this" of solo.rs.
//! A solo is for listening and changes nothing in a mix, as long as the desk is in cue mode. In "Solo in Place" it
//! would mute everything else, so it is taken back at once when the desk does not put the aux on its cue bus.

use crate::desk::{Desk, Key};
use crate::osc::Msg;
use std::time::{Duration, Instant};

/// It stays so long when the connection is lost: a hanging Wi-Fi is back before that.
pub const STAY: Duration = Duration::from_millis(if cfg!(test) { 300 } else { 2000 });
/// The desk took 4 to 8 ms to put an aux on its cue bus (docs/PROTOCOL.md).
pub const CONFIRM: Duration = Duration::from_millis(200);

#[derive(Debug, PartialEq)]
enum State {
    /// The desk is not there, or has not said yet what is soloed.
    Wanted,
    /// Written. Has to arrive on the cue bus.
    Asked(Instant),
    /// From now on it belongs to whoever is at the desk: switched off there it stays off.
    Done,
}

#[derive(Debug)]
pub struct Cue {
    aux: Key,
    /// The show file this aux number belongs to.
    session: String,
    /// Connection of the engineer.
    pub by: u64,
    state: State,
    /// It is over at this time.
    until: Option<Instant>,
}

impl Cue {
    /// From one mix to the next the solo moves along.
    pub fn take(old: Option<Cue>, d: &mut Desk, aux: Key, by: u64) -> (Cue, Vec<Msg>) {
        let same = |c: &Cue| c.aux == aux && c.session == d.session;
        let mut cue = match old {
            Some(c) if same(&c) => Cue { by, until: None, ..c },
            _ => Cue { aux, session: d.session.clone(), by, state: State::Wanted, until: None },
        };
        let out = cue.ask(d);
        (cue, out)
    }

    pub fn let_go(&mut self, stay: Duration) {
        self.until = Some(Instant::now() + stay);
    }

    /// The new one first: without any solo the desk would play its other source for a moment.
    fn ask(&mut self, d: &mut Desk) -> Vec<Msg> {
        let Some(others) = d.soloed().filter(|_| self.state == State::Wanted && d.connected && d.aux(self.aux).is_some()) else { return vec![] };
        let others: Vec<Key> = others.iter().filter(|k| **k != self.aux).copied().collect();
        self.state = if d.is_soloed(self.aux) { State::Done } else { State::Asked(Instant::now()) };
        let mut out = vec![d.write_solo(self.aux, true)];
        out.extend(others.into_iter().map(|k| d.write_solo(k, false)));
        out
    }

    /// Called again and again. What to write, and whether it goes on.
    pub fn settle(&mut self, d: &mut Desk) -> (Vec<Msg>, Next) {
        if self.session != d.session || self.until.is_some_and(|t| t <= Instant::now()) {
            return (self.end(d), Next::Over);
        }
        if !d.connected {
            self.state = State::Wanted; // it may have been started anew
        }
        match self.state {
            State::Asked(_) if d.on_cue(self.aux) => self.state = State::Done,
            State::Asked(at) if at.elapsed() >= CONFIRM => return (self.end(d), Next::Refused),
            _ => {}
        }
        (self.ask(d), Next::On)
    }

    /// Only what we switched on, and only if it still is.
    pub fn end(&self, d: &mut Desk) -> Vec<Msg> {
        let ours = d.connected && self.session == d.session && self.state != State::Wanted && d.is_soloed(self.aux);
        if ours { vec![d.write_solo(self.aux, false)] } else { vec![] }
    }
}

#[derive(Debug, PartialEq)]
pub enum Next {
    On,
    Over,
    /// The desk did not put it on the cue bus.
    Refused,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desk::tests::desk;
    use crate::osc::Arg;

    const ANNA: Key = Key(25, 4);
    const VERB: Key = Key(2, 0);
    const KICK: Key = Key(0, 0);

    fn solo(k: Key, on: bool) -> Msg {
        Msg::new("/Set/Solo", vec![Arg::I(k.0), Arg::I(k.1), Arg::I(on as i32)])
    }
    /// The answers of a desk in cue mode.
    fn answer(d: &mut Desk, msgs: &[Msg]) {
        for m in msgs {
            let (g, i, on) = (m.args[0].clone(), m.args[1].clone(), m.args[2].clone());
            d.apply(&Msg::new("/Notify/Solo", vec![g.clone(), i.clone(), on.clone(), Arg::I(1)]));
            d.apply(&Msg::new("/Notify/InternalAssign", vec![g, i, Arg::I(7), Arg::I(0), on, Arg::I(1)]));
        }
    }
    /// `/Channels` with nothing but names and solos.
    fn channels(solos: &[Key]) -> Msg {
        let all = [KICK, VERB, ANNA];
        let mut v = vec![Arg::I(all.len() as i32)];
        for k in all {
            v.extend([Arg::S("x".into()), Arg::I(k.0), Arg::I(k.1), Arg::D(0.0), Arg::D(0.0), Arg::I(solos.contains(&k) as i32)]);
            v.extend((6..19).map(|_| Arg::I(0)));
        }
        Msg::new("/Channels", v)
    }
    fn ready(solos: &[Key]) -> Desk {
        let mut d = desk();
        d.connected = true;
        d.apply(&channels(solos));
        d
    }

    #[test]
    fn the_mix_replaces_whatever_was_soloed() {
        let mut d = ready(&[KICK]);
        let (c, out) = Cue::take(None, &mut d, ANNA, 1);
        assert_eq!(out, [solo(ANNA, true), solo(KICK, false)]);
        answer(&mut d, &out);
        // Straight on to the next one, before the desk has said anything.
        let (_, out) = Cue::take(Some(c), &mut d, VERB, 1);
        assert_eq!(out, [solo(VERB, true), solo(ANNA, false)]);
    }

    #[test]
    fn a_new_connection_goes_on_where_the_old_one_was() {
        let mut d = ready(&[]);
        let (mut c, out) = Cue::take(None, &mut d, ANNA, 1);
        answer(&mut d, &out);
        assert_eq!(c.settle(&mut d), (vec![], Next::On));
        c.let_go(STAY);
        assert_eq!(c.settle(&mut d), (vec![], Next::On));
        // Meanwhile somebody listens to something else at the desk.
        answer(&mut d, &[solo(ANNA, false), solo(KICK, true)]);
        let (mut c, out) = Cue::take(Some(c), &mut d, ANNA, 2);
        assert_eq!((c.by, out), (2, vec![]));
        c.let_go(Duration::ZERO);
        assert_eq!(c.settle(&mut d), (vec![], Next::Over), "their solo is not ours to end");
    }

    #[test]
    fn a_desk_that_would_mute_the_others_gets_it_taken_back() {
        let mut d = ready(&[]);
        let (mut c, out) = Cue::take(None, &mut d, ANNA, 1);
        d.apply(&Msg::new("/Notify/Solo", vec![out[0].args[0].clone(), out[0].args[1].clone(), Arg::I(1), Arg::I(1)]));
        assert_eq!(c.settle(&mut d), (vec![], Next::On));
        c.state = State::Asked(Instant::now() - CONFIRM);
        assert_eq!(c.settle(&mut d), (vec![solo(ANNA, false)], Next::Refused));
    }

    #[test]
    fn waits_for_the_desk_and_comes_back_with_it() {
        let mut d = desk();
        let (mut c, out) = Cue::take(None, &mut d, ANNA, 1);
        assert_eq!(out, []);
        d.connected = true;
        assert_eq!(c.settle(&mut d), (vec![], Next::On), "it has not said yet what is soloed");
        d.apply(&channels(&[]));
        let (out, _) = c.settle(&mut d);
        assert_eq!(out, [solo(ANNA, true)]);
        answer(&mut d, &out);
        c.settle(&mut d);
        d.disconnected();
        assert_eq!(c.settle(&mut d), (vec![], Next::On));
        d.connected = true;
        d.apply(&channels(&[ANNA]));
        c.settle(&mut d);
        assert_eq!(c.state, State::Done, "it was only the connection, the solo is still there");
    }

    #[test]
    fn another_show_file_ends_it_without_a_word() {
        let mut d = ready(&[]);
        let (mut c, out) = Cue::take(None, &mut d, ANNA, 1);
        answer(&mut d, &out);
        d.apply(&Msg::new("/Notify/CurrentSessionID", vec![Arg::S("other".into())]));
        d.apply(&channels(&[ANNA]));
        assert_eq!(c.settle(&mut d), (vec![], Next::Over));
    }
}
