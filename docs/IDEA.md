# Idea: in-ear mix presets for eMotion LV1

## Problem

Our band changes from week to week. Each musician gets an aux bus for their in-ear mix, but not
always the same one: Anna sings on "Anna IE" one week and on "Lia IE" the next, or the input
channels move around. LV1 has no way to save one person's monitor mix and recall it on another
aux. Scenes can be bent into doing it (store a scene, copy the mix between auxes), but that is
clumsy, touches more than the one mix, and needs the FOH engineer every time.

## Goal

A preset database of in-ear mixes, kept **per person**, not per aux:

- **Save**: take the current mix of an aux (level, on/off and pan of every send into it) and
  store it under a person's name, e.g. "Anna, IEM", optionally with a note ("Christmas set").
- **Recall**: load a stored mix onto any aux, today's aux for that person.
- **Self-service**: musicians save their own mix from their phone once it sounds right, and get
  it back next time without anyone rebuilding it.

## What a mix is

For one aux bus, per source (input channel, group, FX return, talkback, other aux):

| Field | Source on the wire | Notes |
| ----- | ------------------ | ----- |
| level (dB) | `/Notify/Sends` | -144 = -inf, one decimal |
| on/off | `/Notify/Sends/On` | |
| pan | `/Notify/Sends/Pan` (stereo bus, -45…45) or `/Notify/Sends/PanNX` (Nx bus, degrees) | see [PROTOCOL.md](PROTOCOL.md) |
| width | `/Notify/Sends/Width` or `/Notify/Sends/WidthNX` | stereo sources |
| pre/post (chain position) | `/Notify/Sends/ChainPos` | store, but probably do not recall by default |

Not part of a mix: the aux master fader, its EQ / dynamics / plugins, the output patch. These
belong to the aux and the person's in-ear system, not to the mix balance.

## Key design decisions

1. **Sources are matched by name, not by number.** A preset stores "Kick", "Lia", "Click", not
   "channel 1, 19, 51". On recall the app maps every stored source to a current track by name
   (exact match first, then normalized: case, spaces, separators), shows the mapping, and lets
   the user fix it before anything is sent. Sources it cannot place are listed, never guessed.
   The channel number is stored too, as a fallback hint.
2. **Presets belong to people.** A person can have several (e.g. "IEM", "IEM acoustic set").
   The aux is chosen at recall time.
3. **Recall touches only the target aux.** Only send level / on / pan / width into that aux.
   Nothing else on the desk changes.
4. **Safety in the live situation:**
   - Before every recall the current mix of the target aux is saved automatically, so one
     click undoes it.
   - Recall shows a diff (what changes by how much) before it is applied.
   - Large level jumps can be ramped instead of jumped.
   - Saving is open to musicians; recalling can be restricted to the engineer (or needs a
     confirmation) until we trust it.
5. **Bus formats.** Our in-ear buses come in two kinds: plain stereo (pan -45…45) and Nx
   (binaural, pan as an angle in degrees), and they use different messages. A preset records
   the format it was saved from. Recalling onto the same format is exact; across formats the
   pan has to be converted (mapping still to be decided), and on a mono aux it is dropped.

## Architecture (planned)

```
 phones / laptop ──HTTP/WebSocket──▶  lv1-mon-recall service  ──OSC over TCP (MyRemote)──▶  eMotion LV1
                                       │
                                       └── preset store (SQLite or JSON files)
```

- A small Node.js service on any computer in the desk network (or on the LV1 machine itself).
  It connects to LV1 the way Waves' MyFOH / MyMon apps do, so nothing has to be installed in
  eMotion. Discovery finds the desk; the control port changes on every eMotion start.
- A web UI served by the service: mobile first for musicians, a fuller view for the engineer.
- The protocol code is a condensed port of the MIT-licensed
  [Companion module for LV1](https://github.com/bitfocus/companion-module-waves-lv1).
- Not built through Bitfocus Companion: Companion is for buttons, not for a database with
  name mapping and a UI.

## Musician mixing UI (idea, 2026-12-17)

Our in-ear buses run the **eMo IEM** plugin for 360° panning (the "Nx" bus format in the
protocol: `PanNX` is the azimuth in degrees, -180…180). That makes a personal mixing app in the
spirit of immersive in-ear mixing apps a natural extension of the preset idea: the musician
does not only save and recall, they mix themselves.

- **Own mix only.** A phone is bound to one aux; it can change nothing else on the desk.
- **Faders with + / − buttons** per source, besides dragging. Fine steps (e.g. 1 dB) are
  easier on stage than a fader.
- **"More me" at the limit.** When a source is already at its maximum and + is pressed, all
  other sources in the mix go down by the same step instead. The balance the musician asked for
  still happens, and the mix cannot clip from pushing one channel. Sources at -inf stay there;
  sources that would fall below a floor (e.g. -60 dB) stop there.
- **360° stage view.** Sources as dots on a circle around the listener, drag to move them
  (writes `PanNX`). On a plain stereo bus the same view becomes a left/right line.
- **Groups.** "Drums", "Vocals", "Band" as one fader that moves its members relatively.
  Defined in the app, not on the desk.
- **Show only what matters.** Hide sources that are off or not used in the session.
- **Presets** are part of the same UI: "save my mix", "load my mix", with the safety rules
  above.
- **Live both ways.** The desk reports every change immediately (also those made in eMotion),
  the service forwards them over a WebSocket, throttled to what a phone can draw.

Possible later bonus: the showfile parser of
[lv1-offline-patcher](../../lv1-offline-patcher) could import mixes from old `.emo` showfiles.

## Risks

- The MyRemote protocol is not documented or supported by Waves. An eMotion update can change
  it (v17 already moved the monitor buses to a new track group).
- A scene recall in LV1 overwrites a recalled mix unless the sends are recall-safe.
- If the desk does not report changes made elsewhere live, the app must re-read the aux
  (`/Get/Sends`) right before saving. That is cheap: one request, six replies.

## Roadmap

1. **Protocol spike** (done 2026-12-17): reading and writing of send level and pan verified.
   See [PROTOCOL.md](PROTOCOL.md).
2. **Service core**: a desk model kept live from the notifications, save / recall of presets
   as JSON files, name mapping, automatic backup before recall. Testable from a small CLI.
3. **Web UI for one mix**: faders with + / −, "more me" at the limit, presets.
4. **360° view** for eMo IEM buses, groups.
5. **Engineer view**: all mixes, who is connected, lock / unlock musicians.
