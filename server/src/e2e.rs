//! The whole way against the demo desk, over real TCP: connect, change, save, recall, undo.

use crate::app::App;
use crate::config::{Config, suggest_slots};
use crate::db::Db;
use crate::desk::{Change, Key, Send};
use crate::history::{Kind, To};
use crate::recall::Load;
use crate::solo::DOWN;
use crate::{link, sim};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;

async fn start() -> Arc<App> {
    start_at(sim::start().await.unwrap(), &[]).await.0
}

/// A server for the desk on this port, with this in its database. The tasks are its life.
async fn start_at(port: u16, settings: &[(&str, &str)]) -> (Arc<App>, [tokio::task::JoinHandle<()>; 2]) {
    let (tx, rx) = mpsc::unbounded_channel();
    let (ptx, prx) = mpsc::channel(4);
    let db = Db::open(None).unwrap();
    settings.iter().for_each(|(k, v)| db.set_setting(k, v).unwrap());
    let app = App::new(db, tx, ptx, None, &std::env::temp_dir(), true).unwrap();
    let target = link::Target { host: Some("127.0.0.1".into()), port: Some(port) };
    let connection = tokio::spawn(link::run(app.clone(), target, rx, prx));
    let a = app.clone();
    let chores = tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_millis(100)).await;
            a.settle_scene();
            a.settle_solos();
            a.settle_cue();
        }
    });
    until(|| {
        let d = app.desk();
        let cfg = Config::default();
        !d.auxes.is_empty() && !d.tracks.is_empty() && d.auxes.iter().all(|a| a.fresh || !cfg.is_mix_aux(a.key.unwrap()))
    })
    .await;
    (app, [connection, chores])
}

async fn until(f: impl Fn() -> bool) {
    for _ in 0..200 {
        if f() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("did not happen in time");
}

fn now(app: &App) -> u64 {
    app.desk().epoch
}
fn write(app: &App, aux: Key, c: Vec<(Key, Change)>) {
    let srcs: Vec<Key> = c.iter().map(|(k, _)| *k).collect();
    assert!(app.modify(now(app), aux, Kind::Drag, &srcs, |_| c));
}
fn level(l: f64) -> Change {
    Change { level: Some(l), ..Default::default() }
}
fn aux(app: &App, name: &str) -> Key {
    app.desk().auxes.iter().find(|a| a.name == name).unwrap().key.unwrap()
}
fn input(app: &App, name: &str) -> Key {
    *app.desk().tracks.iter().find(|(k, t)| k.0 == 0 && t.name == name).unwrap().0
}
fn sends(app: &App, aux: Key) -> BTreeMap<Key, Send> {
    app.desk().aux(aux).unwrap().sends.clone()
}

#[tokio::test]
async fn save_recall_on_another_position_and_undo() {
    let app = start().await;
    let slots = suggest_slots(&app.desk(), &app.config());
    assert_eq!(slots.len(), 6);
    app.set_config(Config { slots, ..Config::default() }).unwrap();

    let (mara, ines) = (aux(&app, "Mara IE"), aux(&app, "Ines IE"));
    let (v1, me1) = (input(&app, "Mara"), input(&app, "Voc 1 ME"));
    let (v3, me3) = (input(&app, "Ines"), input(&app, "Voc 3 ME"));
    let kick = input(&app, "Kick");
    write(&app, mara, vec![(kick, Change { level: Some(-7.7), pan: Some(-170.0), ..Default::default() }), (me1, Change { level: Some(2.0), ..Default::default() })]);

    let person = app.db.person_by_name("Mara").unwrap();
    let id = app.save(mara, person.id, "Sunday", "", None).await.unwrap();
    let (_, mix) = app.db.preset(id).unwrap().unwrap();
    let from = sends(&app, mara);
    let before = sends(&app, ines);

    let r = app.recall(ines, Some(person.id), &mix, Load::Own(&BTreeMap::new())).await.unwrap();
    assert!(r.changed > 10 && r.failed.is_empty(), "{r:?}");
    let now = sends(&app, ines);
    assert_eq!((now[&kick].level, now[&kick].pan), (-7.7, -170.0));
    assert_eq!((now[&me3].level, now[&me3].on), (2.0, true));
    assert!(!now[&me1].on && !now[&v3].on);
    assert_eq!((now[&v1].level, now[&v1].on), (from[&v3].level, true));

    let last = app.db.last_backup(&ines.to_string(), "demo").unwrap().unwrap();
    let (_, backup) = app.db.preset(last.id).unwrap().unwrap();
    let r = app.recall(ines, None, &backup, Load::Undo).await.unwrap();
    assert!(r.failed.is_empty());
    let audible = |m: BTreeMap<Key, Send>| m.into_iter().filter(|(_, s)| s.on).collect::<Vec<_>>();
    assert_eq!(audible(sends(&app, ines)), audible(before));
    assert_eq!(sends(&app, mara), from, "the other aux must not change");
}

#[tokio::test]
async fn onto_a_stereo_bus() {
    let app = start().await;
    let (mara, light) = (aux(&app, "Mara IE"), aux(&app, "Light IE"));
    let kick = input(&app, "Kick");
    write(&app, mara, vec![(kick, Change { pan: Some(90.0), ..Default::default() })]);
    app.refresh(mara).await.unwrap();
    let (mix, ..) = app.capture(mara).unwrap();
    let r = app.recall(light, None, &mix, Load::Own(&BTreeMap::new())).await.unwrap();
    assert!(r.failed.is_empty(), "{r:?}");
    assert_eq!(sends(&app, light)[&kick].pan, 45.0);
}

#[tokio::test]
async fn fast_tapping_loses_no_step() {
    let app = start().await;
    let (mara, kick) = (aux(&app, "Mara IE"), input(&app, "Kick"));
    write(&app, mara, vec![(kick, Change { level: Some(-20.0), ..Default::default() })]);
    for _ in 0..25 {
        app.modify(now(&app), mara, Kind::Tap, &[kick], |s| crate::mix::plus(s, &[kick], 1.0, 10.0));
        tokio::time::sleep(Duration::from_millis(7)).await;
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(sends(&app, mara)[&kick].level, 5.0);
    app.refresh(mara).await.unwrap();
    assert_eq!(sends(&app, mara)[&kick].level, 5.0);
}

#[tokio::test]
async fn group_mute_brings_back_only_what_was_on() {
    let app = start().await;
    let mara = aux(&app, "Mara IE");
    let (a, b) = (input(&app, "Kick"), input(&app, "Snare"));
    write(&app, mara, vec![(b, Change { on: Some(false), ..Default::default() })]);
    app.mute_group(now(&app), mara, &[a, b], false);
    assert!(!sends(&app, mara)[&a].on);
    app.mute_group(now(&app), mara, &[a, b], true);
    assert_eq!((sends(&app, mara)[&a].on, sends(&app, mara)[&b].on), (true, false));
}

#[tokio::test]
async fn master_and_eq_come_with_a_probe() {
    let app = start().await;
    let mara = aux(&app, "Mara IE");
    app.probe.send(mara).await.unwrap();
    until(|| app.desk().aux(mara).unwrap().eq.len() == 4).await;
    assert!(app.desk().aux(mara).unwrap().eq_curve.iter().all(|y| y.abs() < 0.5));
    app.write_eq(mara, 2, None, Some(-3.0), Some(2.0), None);
    app.write_eq(mara, 3, None, None, None, Some(false));
    app.write_master(mara, Some(-6.0), Some(true));
    tokio::time::sleep(Duration::from_millis(100)).await;
    let d = app.desk();
    let a = d.aux(mara).unwrap();
    assert_eq!((a.eq[&2].gain, a.gain, a.mute), (-3.0, Some(-6.0), Some(true)));
    assert!(!a.eq[&3].on);
    assert_eq!((a.eq[&2].q, a.eq[&3].q), (2.0, 0.8));
    let low = a.eq_curve.iter().fold(0.0, |m: f64, y| m.min(*y));
    assert!((low + 3.0).abs() < 0.1, "the curve of the desk follows: {low}");
}

#[tokio::test]
async fn the_master_stops_at_its_own_limit() {
    let app = start().await;
    let mara = aux(&app, "Mara IE");
    let written = |gain| {
        app.write_master(mara, Some(gain), None);
        app.desk().aux(mara).unwrap().gain
    };
    assert_eq!((written(6.0), written(-3.0)), (Some(0.0), Some(-3.0)));
    app.patch_config(serde_json::json!({ "max_master": 4.0 }).as_object().unwrap().clone()).unwrap();
    assert_eq!(written(6.0), Some(4.0));
}

#[tokio::test]
async fn a_scene_reads_the_eq_of_open_mixes_again() {
    let app = start().await;
    let ines = aux(&app, "Ines IE");
    app.join(crate::app::Client { device: 1, person: None, aux: Some(ines) });
    assert!(app.desk().aux(ines).unwrap().eq.is_empty());
    app.on_desk(&crate::osc::Msg::new("/Notify/CurSceneIndex", vec![crate::osc::Arg::I(3)]));
    until(|| app.desk().aux(ines).unwrap().eq.len() == 4).await;
}

#[tokio::test]
async fn channels_hidden_for_mymon_are_known_without_asking() {
    let app = start().await;
    let (mara, bass, me1) = (aux(&app, "Mara IE"), aux(&app, "Bass IE"), input(&app, "Voc 1 ME"));
    until(|| app.desk().hidden(bass, me1)).await;
    let d = app.desk();
    assert!(!d.hidden(mara, me1));
    let v = d.tracks.iter().find(|(_, t)| t.name == "Mara").map(|(k, _)| *k).unwrap();
    assert!(d.hidden(mara, v) && !d.hidden(bass, v));
}

#[tokio::test]
async fn the_last_state_of_a_person_is_stored() {
    let app = start().await;
    let p = app.db.person_by_name("Mara").unwrap();
    app.touched(p.id, aux(&app, "Mara IE"));
    app.autosave(Duration::from_secs(20));
    assert!(app.db.presets(p.id).unwrap().is_empty());
    app.autosave(Duration::ZERO);
    assert_eq!(app.db.presets(p.id).unwrap()[0].kind, "auto");
}

#[tokio::test]
async fn what_others_do_on_this_aux_later_is_not_stored_for_a_person() {
    let app = start().await;
    let (mara, kick) = (aux(&app, "Mara IE"), input(&app, "Kick"));
    let p = app.db.person_by_name("Mara").unwrap();
    write(&app, mara, vec![(kick, level(-3.0))]);
    app.touched(p.id, mara);
    app.autosave(Duration::ZERO);
    // The next band: moved at the desk and from another phone, while Mara's phone still has the mix open.
    app.join(crate::app::Client { device: 1, person: Some("Mara".into()), aux: Some(mara) });
    let n = app.desk().aux_index(mara).unwrap();
    app.on_desk(&crate::osc::Msg::new("/Notify/Aux/Send/Gain", vec![crate::osc::Arg::I(kick.0), crate::osc::Arg::I(kick.1), crate::osc::Arg::I(n), crate::osc::Arg::D(-40.0), crate::osc::Arg::T]));
    let other = app.db.person_by_name("Ines").unwrap();
    write(&app, mara, vec![(input(&app, "Snare"), level(-9.0))]);
    app.touched(other.id, mara);
    app.autosave(Duration::ZERO);
    app.autosave_of(p.id);
    let stored = app.db.presets(p.id).unwrap();
    assert_eq!(stored.len(), 1);
    let (_, mix) = app.db.preset(stored[0].id).unwrap().unwrap();
    assert_eq!(mix.sources.iter().find(|s| s.key == kick).unwrap().send.level, -3.0);
}

#[tokio::test]
async fn a_mix_stored_by_hand_stays_the_newest() {
    let app = start().await;
    let (mara, ines) = (aux(&app, "Mara IE"), aux(&app, "Ines IE"));
    let p = app.db.person_by_name("Mara").unwrap();
    let kinds = || app.db.presets(p.id).unwrap().into_iter().map(|p| p.kind).collect::<Vec<_>>();
    app.touched(p.id, mara);
    app.save(mara, p.id, "Sunday", "", None).await.unwrap();
    app.autosave(Duration::ZERO);
    assert_eq!(kinds(), ["user"], "nothing has changed since");
    // Leaving the mix stores what changed after that at once.
    app.touched(p.id, mara);
    app.autosave_of(p.id + 1);
    assert_eq!(kinds().len(), 1);
    app.autosave_of(p.id);
    assert_eq!(kinds().len(), 2);
    // A loaded mix counts as heard only where this person is.
    app.join(crate::app::Client { device: 1, person: Some("Mara".into()), aux: Some(ines) });
    let last = || app.db.presets(p.id).unwrap().into_iter().find(|p| p.kind == "auto").unwrap().aux;
    app.heard(&p, mara);
    app.heard(&p, ines);
    app.autosave(Duration::ZERO);
    assert_eq!(last(), "Ines IE");
}

#[tokio::test]
async fn a_second_tap_on_group_mute_forgets_nothing() {
    let app = start().await;
    let mara = aux(&app, "Mara IE");
    let (a, b) = (input(&app, "Kick"), input(&app, "Snare"));
    write(&app, mara, vec![(b, Change { on: Some(false), ..Default::default() })]);
    app.mute_group(now(&app), mara, &[a, b], false);
    app.mute_group(now(&app), mara, &[a, b], false);
    app.mute_group(now(&app), mara, &[a, b], true);
    assert_eq!((sends(&app, mara)[&a].on, sends(&app, mara)[&b].on), (true, false));
}

#[tokio::test]
async fn nothing_is_written_between_a_scene_and_its_levels() {
    let app = start().await;
    let (mara, kick) = (aux(&app, "Mara IE"), input(&app, "Kick"));
    let before = now(&app);
    app.on_desk(&crate::osc::Msg::new("/Notify/CurSceneIndex", vec![crate::osc::Arg::I(3)]));
    let plus = |e| app.modify(e, mara, Kind::Tap, &[kick], |s| crate::mix::plus(s, &[kick], 1.0, 10.0));
    assert!(!plus(before) && !plus(now(&app)));
    // A table that was on its way does not count, only the one read after the scene has settled.
    app.request_tables();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!plus(now(&app)));
    until(|| app.desk().aux(mara).unwrap().fresh).await;
    assert!(!plus(before) && plus(now(&app)));
}

#[tokio::test]
async fn a_fader_moved_while_a_mix_is_loading_stays_where_it_is() {
    let app = start().await;
    let (mara, ines) = (aux(&app, "Mara IE"), aux(&app, "Ines IE"));
    let (kick, snare) = (input(&app, "Kick"), input(&app, "Snare"));
    write(&app, mara, vec![(kick, level(5.0)), (snare, level(4.0))]);
    let (mix, ..) = app.capture(mara).unwrap();
    let a = app.clone();
    let job = tokio::spawn(async move { a.recall(ines, None, &mix, Load::Own(&BTreeMap::new())).await.unwrap() });
    tokio::time::sleep(Duration::from_millis(250)).await;
    write(&app, ines, vec![(kick, level(-50.0))]);
    let r = job.await.unwrap();
    assert!(r.failed.is_empty(), "{r:?}");
    assert_eq!((sends(&app, ines)[&kick].level, sends(&app, ines)[&snare].level), (-50.0, 4.0));
}

#[tokio::test]
async fn a_scene_stops_loading() {
    let app = start().await;
    let (mara, ines) = (aux(&app, "Mara IE"), aux(&app, "Ines IE"));
    let (mix, ..) = app.capture(mara).unwrap();
    let a = app.clone();
    let job = tokio::spawn(async move { a.recall(ines, None, &mix, Load::Own(&BTreeMap::new())).await });
    tokio::time::sleep(Duration::from_millis(150)).await;
    app.on_desk(&crate::osc::Msg::new("/Notify/CurSceneIndex", vec![crate::osc::Arg::I(3)]));
    assert!(matches!(job.await.unwrap(), Err(crate::app::Fail::Scene)));
}

#[tokio::test]
async fn the_last_state_is_from_before_the_scene() {
    let app = start().await;
    let (mara, kick) = (aux(&app, "Mara IE"), input(&app, "Kick"));
    let p = app.db.person_by_name("Mara").unwrap();
    write(&app, mara, vec![(kick, level(-3.0))]);
    app.touched(p.id, mara);
    app.desk().disconnected();
    app.autosave(Duration::ZERO);
    let (_, mix) = app.db.preset(app.db.presets(p.id).unwrap()[0].id).unwrap().unwrap();
    assert_eq!(mix.sources.iter().find(|s| s.key == kick).unwrap().send.level, -3.0);
}

#[tokio::test]
async fn mono_auxes_work_without_pan() {
    let app = start().await;
    let (mara, guest, kick) = (aux(&app, "Mara IE"), aux(&app, "Guest IE"), input(&app, "Kick"));
    assert!(app.desk().aux(guest).unwrap().mono());
    write(&app, mara, vec![(kick, Change { pan: Some(90.0), ..level(-5.0) })]);
    let (mix, ..) = app.capture(mara).unwrap();
    let r = app.recall(guest, None, &mix, Load::Own(&BTreeMap::new())).await.unwrap();
    assert!(r.failed.is_empty(), "{r:?}");
    assert_eq!(sends(&app, guest)[&kick].level, -5.0);
    // Back again: the sides of the other aux stay.
    let (mix, ..) = app.capture(guest).unwrap();
    app.recall(mara, None, &mix, Load::Own(&BTreeMap::new())).await.unwrap();
    assert_eq!(sends(&app, mara)[&kick].pan, 90.0);
}

#[tokio::test]
async fn settings_are_changed_field_by_field() {
    let app = start().await;
    let patch = |v: serde_json::Value| app.patch_config(v.as_object().unwrap().clone());
    patch(serde_json::json!({ "mix_locked": true })).unwrap();
    patch(serde_json::json!({ "recall_locked": true })).unwrap();
    assert!(app.config().mix_locked && app.config().recall_locked);
    let v = input(&app, "Mara").to_string();
    patch(serde_json::json!({ "slots": [{ "aux": aux(&app, "Mara IE").to_string(), "vocal": v, "me": null }] })).unwrap();
    assert_eq!(app.config().slots[0].vocal_name, "Mara");
    assert!(patch(serde_json::json!({ "step": "x" })).is_err());
}

#[tokio::test]
async fn meters_arrive() {
    let app = start().await;
    let (mara, bass, quiet) = (aux(&app, "Mara IE"), input(&app, "Bass"), input(&app, "Spotify"));
    until(|| app.desk().meters(mara)[&bass] > crate::desk::METER_FLOOR).await;
    let m = app.desk().meters(mara);
    assert!(m[&mara] > crate::desk::METER_FLOOR);
    assert_eq!(m[&quiet], crate::desk::METER_FLOOR);
    // Hidden for MyMon. The desk tells that on another connection, maybe later than the first meters.
    let hidden = input(&app, "Ref Mic");
    until(|| !app.desk().meters(mara).contains_key(&hidden)).await;
}

#[tokio::test]
async fn every_step_can_be_taken_back_also_a_loaded_mix() {
    let app = start().await;
    let (mara, ines) = (aux(&app, "Mara IE"), aux(&app, "Ines IE"));
    let (kick, snare) = (input(&app, "Kick"), input(&app, "Snare"));
    let first = sends(&app, ines);
    write(&app, ines, vec![(kick, level(-3.3))]);
    let moved = sends(&app, ines);
    let (mix, ..) = app.capture(mara).unwrap();
    app.recall(ines, None, &mix, Load::Own(&BTreeMap::new())).await.unwrap();
    let loaded = sends(&app, ines);
    assert_ne!(loaded, moved);
    write(&app, ines, vec![(snare, Change { on: Some(false), ..Default::default() })]);
    let go = |to| app.travel(now(&app), ines, to, true);
    let heard = |m: &BTreeMap<Key, Send>| m.iter().filter(|(_, s)| s.on && s.level > -144.0).map(|(k, s)| (*k, *s)).collect::<Vec<_>>();
    assert!(go(To::Back).await);
    assert_eq!(heard(&sends(&app, ines)), heard(&loaded));
    assert!(!app.travel(now(&app), ines, To::Back, false).await, "loading is locked");
    assert!(go(To::Back).await);
    app.refresh(ines).await.unwrap();
    assert_eq!(heard(&sends(&app, ines)), heard(&moved), "the desk has them, too");
    assert!(go(To::After(None)).await && !go(To::Back).await);
    assert_eq!(heard(&sends(&app, ines)), heard(&first));
    assert!(go(To::Forward).await && go(To::Forward).await);
    assert_eq!(heard(&sends(&app, ines)), heard(&loaded));
    // Another scene has other levels.
    app.on_desk(&crate::osc::Msg::new("/Notify/CurSceneIndex", vec![crate::osc::Arg::I(3)]));
    until(|| app.desk().aux(ines).unwrap().fresh).await;
    assert!(!go(To::Back).await && !go(To::After(None)).await);
}

#[tokio::test]
async fn a_reset_is_silent_and_can_be_taken_back_exactly() {
    let app = start().await;
    let (mara, kick, snare, talk) = (aux(&app, "Mara IE"), input(&app, "Kick"), input(&app, "Snare"), input(&app, "Bass"));
    // Off, but with a level: it must not come back switched on.
    write(&app, mara, vec![(kick, Change { pan: Some(90.0), ..level(-5.0) }), (snare, Change { on: Some(false), ..level(-3.0) })]);
    app.refresh(mara).await.unwrap();
    let before = sends(&app, mara);
    let srcs: Vec<Key> = before.keys().copied().filter(|k| *k != talk).collect();
    assert!(!app.reset(now(&app) + 1, mara, &srcs).await, "other levels than the phone has seen");
    assert_eq!(sends(&app, mara), before);
    assert!(app.reset(now(&app), mara, &srcs).await);
    app.refresh(mara).await.unwrap();
    let after = sends(&app, mara);
    assert!(srcs.iter().all(|k| after[k].level == -144.0 && after[k].pan == 0.0));
    assert_eq!(after[&talk], before[&talk], "not asked for");
    // One step, also with loading locked.
    assert!(app.travel(now(&app), mara, To::Back, false).await);
    app.refresh(mara).await.unwrap();
    assert_eq!(sends(&app, mara), before);
}

/// The level of one send, moved at the desk: past our model.
fn at_the_desk(app: &App, aux: Key, src: Key, level: f64) {
    use crate::osc::{Arg, Msg};
    let n = app.desk().aux_index(aux).unwrap();
    app.send(vec![Msg::new("/Set/Aux/Send/Gain", vec![Arg::I(src.0), Arg::I(src.1), Arg::I(n), Arg::D(level)])]);
}
fn down(app: &App, aux: Key) -> usize {
    sends(app, aux).values().filter(|s| s.level == DOWN).count()
}

#[tokio::test]
async fn a_solo_ends_by_itself_and_is_never_stored() {
    let app = start().await;
    let (mara, kick) = (aux(&app, "Mara IE"), input(&app, "Kick"));
    let before = sends(&app, mara);
    assert!(app.solo(now(&app), mara, &[kick], 7));
    app.refresh(mara).await.unwrap();
    let silent = sends(&app, mara);
    assert!(down(&app, mara) > 10 && silent[&kick] == before[&kick]);
    assert!(before.iter().all(|(k, s)| silent[k].on == s.on), "nothing is switched, the desk would mute for a moment");
    // What is saved now, or shown on a phone, or planned for later, is the whole mix.
    let (mix, ..) = app.capture(mara).unwrap();
    for load in [Load::Undo, Load::Own(&BTreeMap::new())] {
        assert!(app.preview(mara, &mix, load).await.unwrap().rows.iter().all(|r| r.from == before[&r.key]));
    }
    assert_eq!(mix.sources.iter().map(|s| (s.key, s.send)).collect::<BTreeMap<_, _>>(), before);
    // A fader moved meanwhile, on another phone or at the desk, stays moved.
    let (snare, bass) = (input(&app, "Snare"), input(&app, "Bass"));
    write(&app, mara, vec![(snare, level(-33.0))]);
    at_the_desk(&app, mara, bass, -22.0);
    // The Wi-Fi is gone: no word from the phone any more.
    until(|| down(&app, mara) == 0).await;
    app.refresh(mara).await.unwrap();
    let mut want = before.clone();
    want.get_mut(&snare).unwrap().level = -33.0;
    want.get_mut(&bass).unwrap().level = -22.0;
    assert_eq!(sends(&app, mara), want);
    assert_ne!(app.db.setting("solos").unwrap().as_deref(), Some("{}"), "not before the desk has had time to confirm it");
    until(|| app.db.setting("solos").unwrap().as_deref() == Some("{}")).await;
}

#[tokio::test]
async fn letting_go_or_leaving_ends_a_solo_and_a_load_does_not_mix_with_it() {
    let app = start().await;
    let (mara, ines, kick) = (aux(&app, "Mara IE"), aux(&app, "Ines IE"), input(&app, "Kick"));
    let (before, hers) = (sends(&app, ines), sends(&app, mara));
    app.solo(now(&app), ines, &[kick], 7);
    app.end_solos(|_, by| by == 8);
    assert_ne!(sends(&app, ines), before, "somebody else");
    app.end_solos(|_, by| by == 7);
    assert_eq!(sends(&app, ines), before);
    // A mix is loaded while a finger is still down.
    app.solo(now(&app), ines, &[kick], 7);
    let (mix, ..) = app.capture(mara).unwrap();
    let r = app.recall(ines, None, &mix, Load::Own(&BTreeMap::new())).await.unwrap();
    assert!(r.failed.is_empty());
    let snare = input(&app, "Snare");
    assert_eq!(sends(&app, ines)[&snare], hers[&snare]);
    until(|| app.desk().solos.is_empty()).await;
    assert_eq!((sends(&app, ines)[&snare], down(&app, ines)), (hers[&snare], 0));
}

#[tokio::test]
async fn a_server_that_died_during_a_solo_leaves_no_silence() {
    let port = sim::start().await.unwrap();
    let (app, life) = start_at(port, &[]).await;
    let (mara, kick, bass) = (aux(&app, "Mara IE"), input(&app, "Kick"), input(&app, "Bass"));
    let before = sends(&app, mara);
    app.solo(now(&app), mara, &[kick], 7);
    app.refresh(mara).await.unwrap(); // it has reached the desk
    at_the_desk(&app, mara, bass, -22.0);
    app.refresh(mara).await.unwrap();
    life.iter().for_each(|t| t.abort());
    // The next server only knows what is in the database.
    let (next, _life) = start_at(port, &[("solos", &app.db.setting("solos").unwrap().unwrap())]).await;
    let (mix, ..) = next.capture(mara).unwrap();
    assert!(mix.sources.iter().all(|s| s.send.level != DOWN));
    until(|| down(&next, mara) == 0).await;
    next.refresh(mara).await.unwrap();
    let mut want = before.clone();
    want.get_mut(&bass).unwrap().level = -22.0;
    assert_eq!(sends(&next, mara), want);
}

#[tokio::test]
async fn a_scene_during_a_solo_keeps_its_own_levels() {
    let app = start().await;
    let (mara, kick, snare) = (aux(&app, "Mara IE"), input(&app, "Kick"), input(&app, "Snare"));
    let before = sends(&app, mara);
    let old = now(&app);
    app.solo(old, mara, &[kick], 7);
    app.refresh(mara).await.unwrap();
    // The scene changes the snare and leaves the others where they are.
    at_the_desk(&app, mara, snare, -18.0);
    app.on_desk(&crate::osc::Msg::new("/Notify/CurSceneIndex", vec![crate::osc::Arg::I(3)]));
    assert!(!app.solo(old, mara, &[kick], 7), "the phone has not seen the scene yet");
    until(|| app.desk().aux(mara).unwrap().fresh && down(&app, mara) == 0).await;
    app.refresh(mara).await.unwrap();
    let mut want = before.clone();
    want.get_mut(&snare).unwrap().level = -18.0;
    assert_eq!(sends(&app, mara), want);
}

#[tokio::test]
async fn a_server_that_stops_brings_the_levels_back_first() {
    let port = sim::start().await.unwrap();
    let (app, life) = start_at(port, &[]).await;
    let (mara, kick) = (aux(&app, "Mara IE"), input(&app, "Kick"));
    let before = sends(&app, mara);
    app.solo(now(&app), mara, &[kick], 7);
    app.stop_solos().await;
    assert!(!app.solo(now(&app), mara, &[kick], 7), "the finger is still there");
    assert_eq!(app.db.setting("solos").unwrap().as_deref(), Some("{}"));
    life.iter().for_each(|t| t.abort());
    let (next, _life) = start_at(port, &[]).await;
    assert_eq!(sends(&next, mara), before);
}

#[tokio::test]
async fn levels_come_back_also_where_musicians_may_not_go() {
    let port = sim::start().await.unwrap();
    let (app, life) = start_at(port, &[]).await;
    let (mara, kick) = (aux(&app, "Mara IE"), input(&app, "Kick"));
    let before = sends(&app, mara);
    app.solo(now(&app), mara, &[kick], 7);
    app.refresh(mara).await.unwrap();
    life.iter().for_each(|t| t.abort());
    let config = serde_json::to_string(&Config { hidden_auxes: vec![mara], ..Config::default() }).unwrap();
    let (next, _life) = start_at(port, &[("solos", &app.db.setting("solos").unwrap().unwrap()), ("config", &config)]).await;
    until(|| next.desk().aux(mara).unwrap().fresh && down(&next, mara) == 0).await;
    next.refresh(mara).await.unwrap();
    assert_eq!(sends(&next, mara), before);
}

/// What the solo buttons of the desk show, asked anew.
async fn soloed(port: u16) -> Vec<String> {
    use crate::osc::{Arg, Msg, drain_frames, frame};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let (mut hello, mut rx, mut d) = (vec![], vec![], crate::desk::Desk::default());
    frame(&Msg::new("/handshake", vec![Arg::I(1), Arg::I(-1), Arg::I(1)]), &mut hello);
    s.write_all(&hello).await.unwrap();
    while d.soloed().is_none() {
        s.read_buf(&mut rx).await.unwrap();
        drain_frames(&mut rx).iter().for_each(|m| _ = d.apply(m));
    }
    d.soloed().unwrap().iter().map(|k| d.track_name(*k).to_string()).collect()
}

#[tokio::test]
async fn the_headphones_of_the_desk_follow_the_engineer() {
    let port = sim::start().await.unwrap();
    let (app, _life) = start_at(port, &[]).await;
    let (mara, ines, kick) = (aux(&app, "Mara IE"), aux(&app, "Ines IE"), input(&app, "Kick"));
    let before = sends(&app, ines);
    let press = |k, on| {
        let m = app.desk().write_solo(k, on);
        app.send(vec![m]);
    };
    press(kick, true);
    app.cue(mara, 1);
    until(|| app.desk().on_cue(mara) && !app.desk().on_cue(kick)).await;
    assert_eq!(soloed(port).await, ["Mara IE"]);
    // Back to the tiles and into the next mix.
    app.end_cue(1);
    app.cue(ines, 1);
    until(|| app.desk().on_cue(ines) && !app.desk().on_cue(mara)).await;
    assert_eq!(soloed(port).await, ["Ines IE"]);
    // The phone of before is only now gone for good: that is not about this mix any more.
    app.cue(ines, 2);
    app.end_cue(1);
    press(kick, true);
    tokio::time::sleep(crate::cue::STAY * 2).await;
    assert_eq!(soloed(port).await, ["Kick", "Ines IE"]);
    // The Wi-Fi is gone for a moment, then for good.
    app.lost_cue(2);
    app.cue(ines, 3);
    tokio::time::sleep(crate::cue::STAY * 2).await;
    assert_eq!(soloed(port).await, ["Kick", "Ines IE"]);
    app.lost_cue(3);
    assert!(app.desk().is_soloed(ines));
    until(|| !app.desk().is_soloed(ines)).await;
    assert_eq!(soloed(port).await, ["Kick"], "what was pressed at the desk stays");
    // The way back does not wait.
    app.cue(ines, 4);
    app.end_cue(4);
    assert!(!app.desk().is_soloed(ines));
    app.refresh(ines).await.unwrap();
    assert_eq!(sends(&app, ines), before);
}

#[tokio::test]
async fn a_desk_with_solo_in_place_does_not_stay_muted() {
    let port = sim::start_solo_in_place().await.unwrap();
    let (app, _life) = start_at(port, &[]).await;
    let mut events = app.events.subscribe();
    app.cue(aux(&app, "Mara IE"), 5);
    let told = async { while !matches!(events.recv().await, Ok(crate::app::Ev::NoCue(5))) {} };
    tokio::time::timeout(Duration::from_secs(2), told).await.unwrap();
    assert!(soloed(port).await.is_empty());
}

#[tokio::test]
async fn a_server_that_stops_leaves_no_solo_at_the_desk() {
    let port = sim::start().await.unwrap();
    let (app, _life) = start_at(port, &[]).await;
    let mara = aux(&app, "Mara IE");
    app.cue(mara, 1);
    until(|| app.desk().on_cue(mara)).await;
    app.stop_cue().await;
    app.cue(mara, 1); // the phone is still there
    assert!(soloed(port).await.is_empty());
}
