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

## Architecture

```
 phones / laptop ──HTTP/WebSocket──▶  lautr (Rust)  ──OSC over TCP (MyRemote)──▶  eMotion LV1
   Svelte app                          │
                                       └── SQLite: people, devices, mixes, settings
```

- One Rust program with the Svelte app inside, for Mac and Windows, on the desk computer or another
  one in its network. It connects to LV1 the way Waves' MyFOH / MyMon apps do, so nothing has to be
  installed in eMotion. The control port changes on every eMotion start, so the program always
  searches.
- `server/src/desk.rs` keeps a live model of all sends, `link.rs` the connection, `mix.rs` the plus
  button, `recall.rs` saving and loading, `api.rs` / `ws.rs` the interface to the phones, `sim.rs` a
  pretend desk for tests and `--demo`.
- The protocol code is a condensed port of the MIT-licensed
  [Companion module for LV1](https://github.com/bitfocus/companion-module-waves-lv1).

## Decisions of 2026-12-24

- The musician always chooses the aux, the last one is on top. There is no plan by the engineer.
- Musicians load their mixes themselves after a preview. The engineer can lock loading, or mixing.
- Every vocal position (aux) has a vocal channel and an ME channel (untuned), set by the engineer;
  the app suggests them. Loading on another position swaps both pairs: the ME of the new position
  gets the level of the old ME, and the colleague who now sings on the old channel gets the level the
  other one had. A vocal that would be silent after that starts at a low default level (-25 dB).
- Groups follow the channel colors of LV1, the engineer can change them, and musicians add their own.
- What happens while everything changes at once (scene, show file, lost connection) is never
  carried over: faders let go, taps that were stuck are dropped, a mix that is loading stops.
- A phone is recognised by a cookie, not by its MAC address (phones hide it).

## Musician mixing UI (idea of 2026-12-17, now built)

Our in-ear buses run the **eMo IEM** plugin for 360° panning (the "Nx" bus format in the
protocol: `PanNX` is the azimuth in degrees, -180…180). That makes a personal mixing app in the
spirit of immersive in-ear mixing apps a natural extension of the preset idea: the musician
does not only save and recall, they mix themselves.

- **Own mix only.** A phone is bound to one aux; it can change nothing else on the desk.
- **Faders with + / − buttons** per source, besides dragging. Fine steps (e.g. 1 dB) are
  easier on stage than a fader. They lie on the fader (2026-12-28), which runs behind them: a tap is a step, holding
  repeats, and a drag that starts on them moves the fader.
- **"More me" at the limit.** When a source is already at 0 dB or above and + is pressed, all
  other sources in the mix go down by the same step instead. The balance the musician asked for
  still happens, and the mix cannot clip from pushing one channel. Sources at -inf stay there;
  sources that would fall below a floor (-100 dB, the end of the faders) stop there. Only a tap does this: a held + stops at 0 dB
  (2026-12-28).
- **360° stage view.** Sources as dots on a circle around the listener, drag to move them
  (writes `PanNX`). On a plain stereo bus the same view becomes a left/right line
  (since 2026-12-27 the front half of the room, see below).
- **Groups.** "Drums", "Vocals", "Band" as one fader that moves its members relatively.
  Defined in the app, not on the desk.
- **Show only what matters.** Hide sources that are off or not used in the session.
- **Presets** are part of the same UI: "save my mix", "load my mix", with the safety rules
  above.
- **Live both ways.** The desk reports every change immediately (also those made in eMotion),
  the service forwards them over a WebSocket, throttled to what a phone can draw.

Possible later bonus: the showfile parser of
[lv1-offline-patcher](../../lv1-offline-patcher) could import mixes from old `.emo` showfiles.

## Ideas of 2026-12-24 (built the same day, tried with the demo desk only)

Mixing:

- **Pan on the strip.** Every channel strip shows its pan; a tap on it opens the 360° view with
  that channel or group chosen (2026-12-28, before that an overlay with a small ring of its own). A group shows a
  dot for each of its members on the strip; in the 360° view it is turned as a whole, the pinned strip of an open
  group leads to its members instead. "Faders" in the corner goes back to where the strip was. During such a visit
  (`Visit`) the volume is locked without changing `Prefs.level_lock`, and what is silent is shown pale and can be moved.
  Dragging the small ring itself pans right there among the faders: up is right, down is left, 1° per pixel, with the
  place shown above the finger. Holding it only shows the place; letting go then opens nothing.
  While it is held or dragged the row of strips does not scroll; a swipe to the side without holding still does.
  Look: about like the sends in eMotion, but at the bottom of the strip: a small ring with a head seen from above in the middle and a dot on the ring at the angle of the channel (own drawing,
  not the Waves graphic). For stereo channels a line at the bottom of the strip's picture shows the
  width; in the 360° view it is a line around the element itself (full width = from 8 to 4 o'clock). Only a picture.
  A chosen stereo channel has a knob for its width in the bottom left corner of the 360° view (`WidthKnob.svelte`, 2026-12-30):
  a drag stops at 0, only the next one goes on to swapped sides; a double tap brings back 100 %. Groups and mono channels have none.
  A negative width swaps left and right in LV1; it is drawn as a dashed line in
  its own color. That is for eMo IEM buses; a plain stereo bus needs a left/right display
  instead, a mono bus has no pan to show.
- **Own channel not pinned in a spill.** While a group (DCA) is spilled, the own channel is not pinned
  on the left; only the group fader stays there.
- **A whole group as "me"** (2026-12-28), for drums, keys or voice and guitar: `Prefs.mine` is a channel or a group
  (`Layout.mine` / `Layout.myGroup`). Its fader is pinned as "Me", a tap opens it, building a mix starts with it, and
  it stays as it is when a mix is copied. Chosen in "Who are you?" or with "This is me" in the opened group. If
  the musician made the group, its channels leave the groups of the desk, as a single own channel does. On a vocal
  position the vocal / ME channel set by the engineer comes first.
- **Groups of the desk look different from ours** (2026-12-28): "Speak" on the desk is one signal with all speakers
  mixed, our group "Speak" only moves faders. The bus stays in the group of its color, but its name has a frame and
  "Summe" below it instead of a filled plate, on the ring its dot is a frame. Its details warn that channels
  that are on by themselves as well are heard twice.
- **Favorite channels.** A musician marks channels as favorites; they then stand next to the groups (DCAs)
  in the overview as strips of their own, much like the own channel. Decided 2026-12-24:
  - They are not pinned but scroll along, in front of the groups: a phone has no room for more pinned strips.
  - They also stay in their group: its fader still moves them, and they show up in its spill.
  - The 360° view shows them separately too, like the own channel.
- **Panning on the ring.** As soon as an element is being panned in the 360° view, its line disappears
  and the element itself moves on the ring. After letting go it may sit inside with a line again.
  Elements may overlap a little (2026-12-27), so that fewer of them need a line; the small ones are on top.
- **Into a group and back on the ring** (2026-12-28): a chosen group shows a button in the bottom right corner with a
  small live picture of its channels (`MiniRing.svelte`). In the group the same place leads back to the overview.

Mixes and people:

- **Mix and name in the header are buttons**: tap the mix (aux) or the name to change it.
- **Volume and EQ in the header**: the master fader (red "muted"), the signal and a small EQ curve
  including the cuts (±12 dB), so that a wrong volume or EQ is seen at once. A tap opens "Overall".
- **Copy the mix of another musician.** Decided 2026-12-24: the other one does not have to agree,
  and both their saved mixes and their current one can be copied. Between two vocal positions the
  voices are swapped as for loading on another position. In all other cases the own channel stays as
  it is (`recall::plan_copy`), otherwise a singer who copies the mix of the guitarist would lose the
  own voice.

Getting started and devices:

- **Tutorial** when the app is opened for the first time.
- **iPad Air**: the layout works in portrait and landscape (checked at 820 × 1180 in a desktop
  browser, not on a real iPad). The first iPad Air stays at iOS 12: the build is made for Safari 12,
  and `web/src/old.ts` adds what is missing there (pointer events, dialogs, flexbox gaps). Tried only
  in a new browser with these features taken away.

## Building a mix (2026-12-27)

The faders were fine for changing a mix, but a musician who starts from nothing had no help. Four things:

- **Distance is volume** in the 360° view (`Ring.svelte`, `room.ts`), on unless switched off (`Prefs.depth`). A drag
  starts either around the head or towards it, the other direction joins in once the finger clearly goes there:
  panning must not change the volume by accident. Dots at the same place move apart, with a line to the true
  one. What was moved last keeps its true place and the others glide aside: it must never jump back. What is silent waits below the picture, a tap brings it in quietly. A lock beside the circle
  (`Prefs.level_lock`) keeps a drag to the direction only; + / − and mute still work.
- **Hear only this** (`solo.rs`, `listen.ts`): pulls the other sends down to -120 dB and up again. Until 2026-12-29 it
  switched them off, but on and off make the desk compensate the latency of the plugins anew and mute for a moment.
  The phone repeats every 400 ms that the finger is still there; after 1.5 s without a word, or when it disconnects, the
  server brings the levels back. After 10 s it does so in any case, also if the finger stays or the phone goes on.
  Phones and saved mixes always get the mix as it is meant, not the silence. Talkback and channels hidden for MyMon are
  left alone.
  - Meanwhile only we know the levels. They are in the database before the first message goes out and stay there until
    the desk has confirmed them, so a crash or a lost connection only makes the silence longer: it ends when the server
    is back. A server that is stopped brings them back first.
  - Only what is still at -120 is ours: what a scene or the engineer has moved meanwhile stays there. What is moved on a
    phone meanwhile is heard afterwards.
  - What is left: a scene **stored** on the desk, or a server that never comes back, while a finger is down. Then these
    channels stay at -120 and have to be brought back by hand or from a saved mix.
  - Mute and loading a mix still switch sends on and off. That stays so (decided 2026-12-29): the gap only matters here.
- **Every step can be taken back** (`history.rs`): at most 300 per aux, kept in memory, void after a scene. Values
  somebody else has changed since are left alone.
- **Step by step** (`Build.svelte`, `build.ts`): everything the musician sees goes off, then one group after the other
  comes in at the quiet starting level with its old balance. Groups that were not in the mix are only
  offered at the end. Cancel goes back to the step before the start.

This is not the automatic mix below: the app decides nothing, it only asks in a good order.

## After the usability review (2026-12-29)

Built, tried with the demo desk only:

- **The FX buses come last** wherever auxes are listed, as in MyMon (`Desk::listed`). That is the group of the
  desk, not the name, so an in-ear on an FX bus ("Khang IE") is down there as well.
- **One automatic state per day** and show file instead of a single "last heard" (`Db::save_auto`): the last ten days of
  everybody. Only a change made in the app stores one, so the next band on the same desk does not end up in it. A day
  that gets a name becomes an ordinary mix. No reminders to save.
- **The engineer area leaves the own mix open**, also after a look into somebody else's (`live.endVisit`).
- **Live view as tiles** (`Board.svelte`): person, signal, level and mute of every monitor. A phone in the pocket has no
  connection, so the tile then says who was there last.
- **The tiles are the main view of the engineer**, everything else is behind "Einstellungen". A tap opens the mix of that person,
  "Monitore" at the top leads back to the same place. Where the engineer is stands in the address (`route.ts`), so the back
  gesture does the same. The way back is a real step back in the history, otherwise it would get longer with each mix.
  A device with engineer access starts with the tiles if it has no person or was there the last time.
- **The mix on the headphones of the desk** (`cue.rs`): if switched on with "Cue" above the tiles (or under "Allgemein"), opening a mix from its tile solos this aux at the
  desk, and other solos go off. The way back to the tiles ends the solo at once. A wait of two seconds, to get from mix to mix without the
  other source of the desk in between, felt slow; it is only left for a lost connection. The switch counts for one device: there is only
  one pair of headphones, and somebody helping with a phone on stage must not change them. A headphones sign beside the name shows what
  the desk confirms. If the desk is set to Solo in Place, the solo is taken back at once and the switch goes off.
- **Sideways on a phone** the tabs also show the monitor and the output level or "muted".
- **QR code for musicians** under "More", with the address that works on their own phone.

Decided: − does not give back what + took from the others (a mix rather gets too loud than too quiet), mute stays below −,
no soft fade when a mix is loaded, no call button, no soundcheck lights, no checklist.

### Introduction at the start, one hint later (decided 2026-12-29)

The introduction stays where it is, before the first mix. Hints that wait for the first use of a function were
considered and dropped: some would never come (nobody mutes three channels in a row to find a sound).

One exception, because nobody would guess it: a fader that is pulled up stops at 0 dB, and at that moment a hint says that + goes
on from there by lowering everything else. Once for each person (`Prefs.plus`), and not at all for those who have tapped + there
before (`live.hintPlus`). Not while a mix is being built and not for the engineer in somebody else's mix.

### Stage mode (idea only)

Four or five big faders for the service: me, click, band, vocals, overall. Not urgent, the app is easy to survey as it is.

## Later: automatic mix (idea only, not started)

Feed the audio of the channels to the server over SoundGrid (e.g. the SoundGrid driver on the
server computer, channels patched in LV1), and let software suggest or keep a mix:

- **Starting mix** for somebody without a saved one: from the role ("Vocal 2", "Keys"), the
  measured loudness of every channel and the mixes others with that role have saved.
- **Leveling**: a channel is much louder or quieter than when the mix was saved (other player, other
  gain), so its send is corrected by the difference. This alone would be useful and needs no AI.
- **Assistant**: "I cannot hear the pitch" becomes a concrete suggestion with preview.

Rules it would have to keep: only suggestions or slow, limited changes; never louder than the limit
of the person; one tap turns it off; the musician's own moves always win. Open: how many channels the
driver gives us, load on the desk computer, latency (irrelevant for leveling), and whether a
measurement of pre-fader levels through the protocol would do without any audio.

## Risks

- The MyRemote protocol is not documented or supported by Waves. An eMotion update can change
  it (v17 already moved the monitor buses to a new track group).
- A scene recall in LV1 overwrites a recalled mix unless the sends are recall-safe.
- If the desk does not report changes made elsewhere live, the app must re-read the aux
  (`/Get/Sends`) right before saving. That is cheap: one request, six replies.

## Roadmap

1. **Protocol spike** (done 2026-12-17): reading and writing of send level and pan verified.
   See [PROTOCOL.md](PROTOCOL.md).
2. **Prototype** (done 2026-12-24): server, web app with faders, plus button, groups, 360° view, saved
   mixes with vocal / ME swap, engineer view. Tested on the real desk with "Light IE" only.
3. **Rehearsal test** with a few musicians: feel of the faders, EQ, 360° view.
4. **Windows** test on the desk computer, including the start with the computer (built 2026-12-24, tried on the Mac only).
5. Meters: built, to be checked with a real signal (see docs/PROTOCOL.md). Import of mixes from showfiles.
6. Automatic mix, see above.
