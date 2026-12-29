# LV1 MyRemote protocol: what we know

Notes on the protocol between eMotion LV1 and the MyFOH / MyMon apps, as far as this project
needs it. Most of the connection details come from the
[Companion module for LV1](https://github.com/bitfocus/companion-module-waves-lv1); the send
table below we verified ourselves.

Marked **verified** = seen on a real desk, with the eMotion version and date.

## Connection

- **Discovery**: eMotion announces itself with an OSC message `/zDNS` on UDP multicast
  `225.1.1.1:13337`, service `_waveslv113._tcp`, with host name, control port and all IPv4
  addresses. The control port changes on every eMotion start and mixer-mode change.
- **Transport**: TCP. Every frame is `[u32 BE payload length][8 bytes 00 00 00 02 00 00 00 00][OSC message]`.
- **Keepalive**: the desk sends `/ping h i` about once a second; answer `/pong` with the same
  arguments or the desk drops the link after about 5 s.
- **Handshake (MyFOH style)**: in ONE TCP write `/handshake i:1 i:-1 i:1` and
  `/device_name s:<name> s:<uuid>`; the desk answers `/handshake i:1`.
  MyMon style: see `src/protocol/client.ts`.
- The desk echoes changes to every client, also to the one that made them, but it skips
  intermediate values when they come fast. The last value always arrives.
- **MyMon style** gets less: after `/Set/AuxId i:<aux>` the desk answers with `/Aux/Info`,
  `/Aux/Channels`, the EQ bands, the send table and, last, `/Notify/Track/Out/Gain` and `…/Mute` of
  the aux master. We use a short second connection like that to read master and EQ. On a MyFOH
  connection `/Set/AuxId` only makes the desk send its whole state again, so avoid it there.
- One MyFOH connection sees the send changes of **all** auxes.
- **macOS**: programs without a signature do not seem to get the multicast (a signed Node.js does,
  our Rust binary did not). On the same computer the service therefore looks up the port the eMotion
  process listens on; multicast is only used for a desk in the network.

**Verified** (eMotion LV1 v.17.6.26.456, 2026-12-17): discovery, MyFOH handshake, ping/pong.
Right after the handshake the desk sends the session state on its own: `/Aux/Tracks`,
`/Channels`, scenes, layers, user keys and per-channel input data.

## Tracks and aux buses

- A track is addressed as (group, index), both 0-based. Groups seen: `0` inputs, `1` groups,
  `2` FX buses, `8` talkback, `25` monitor buses (v17+), `13` mute groups (in mute messages).
- `/Aux/Tracks i:count (i index, i group, s name) × count`: all aux buses in **combined** order,
  FX first, then monitors. The position in this list is the aux number used by all send
  messages. Example from our session: 24 auxes, combined 0–7 are group 2 (DrumVerb … Khang IE),
  combined 8–23 are group 25 index 0–15 (Drum IE … Light IE).
- `/Channels i:count` then 19 arguments per track, also sent after every change of a name or color:

  | # | Meaning |
  | - | ------- |
  | 0, 1, 2 | name, group, index |
  | 3, 4 | fader in dB, pan |
  | 5 | solo, 1 = on (**verified** 2026-12-29) |
  | 6 | mute, 1 = muted (**verified** 2026-12-24) |
  | 16 | channels of the source: 1 mono, 2 stereo |
  | 17 | bit mask (64 bit): bits 0–15 = member of link DCA 1–16 (tracks `12.0`…`12.15`), higher bits = mute groups and others |

## Three kinds of aux bus: mono, stereo and Nx

**Verified** (v.17.6.26.456, 2026-12-17). The session has three formats of aux bus, and they use
different pan messages. `/Notify/StemFormatForSource i:group i:index i:format i:legs` tells
which one an aux is; the desk sends it with every send table.

| Format | Legs | Seen on | Pan | Width | Extra |
| ------ | ---- | ------- | --- | ----- | ----- |
| `100` mono (2026-12-24) | 1 | Stage Center | none: the table has only level, `On` and `ChainPos` | none | |
| `101` stereo | 2 | Light IE | `Pan`, **-45 … +45** (hard left … hard right, 0 = center) | `Width` | `Pos` |
| `103` Nx (eMo IEM 360° panning) | 4 | Anna IE, Keys IE, Jerry IE, Khang IE | `PanNX`, an angle in degrees, seen -21.4 … 179.9 | `WidthNX` | |

Center comes back as `5.55e-17` (floating point), so treat |pan| < 0.05 as 0.

## Reading the mix of one aux: `/Get/Sends`

**Verified** (v.17.6.26.456, 2026-12-17, Anna IE and Light IE).

Request: `/Get/Sends i:<combined aux index>`. The desk also sends the same table on its own
whenever an aux is selected in eMotion.

The answer is a batch of messages. Each starts with `i:<aux> i:<count>`, followed by `count`
records, one per source that can send into this aux. The number of sources differs per aux
(Anna IE 88, Light IE 95–96: 64 inputs, 8 groups, 8 FX buses, talkback, and monitor buses).

| Message | Record | Meaning |
| ------- | ------ | ------- |
| `/Notify/StemFormatForSource` | `i group, i index, i format, i legs` | format of the aux, see above |
| `/Notify/Sends` | `i group, i index, d dB` | send level, `-144` = -inf, one decimal |
| `/Notify/Sends/On` | `i group, i index, T/F` | send on |
| `/Notify/Sends/ChainPos` | `i group, i index, i pos` | tap point; seen `1` on inputs, `3` on most bus sources |
| `/Notify/Sends/Pan` (stereo) or `/Notify/Sends/PanNX` (Nx) | `i group, i index, T/F, d pan` | flag was always `T` |
| `/Notify/Sends/Width` or `/Notify/Sends/WidthNX` | `i group, i index, d width` | seen `0`, `1`, `-0.02` |
| `/Notify/Sends/Pos` (stereo only) | `i group, i index, d` | always `0` so far |

## Live changes made in eMotion

**Verified** (v.17.6.26.456, 2026-12-17). Every change made in eMotion arrives immediately, at
about 60 messages per second while a control is moving:

| Message | Arguments |
| ------- | --------- |
| `/Notify/Aux/Send/Gain` | `i group, i index, i aux, d dB, T` |
| `/Notify/Aux/Send/On` | `i group, i index, i aux, T/F, T`, followed by `/Notify/InternalAssign`, `…/Pan`, `…/Pos`, `…/Width`, `/Notify/Send/ChainPos` |
| `/Notify/Aux/Send/Pan` / `/Notify/Aux/Send/PanNX` | `i group, i index, i aux, d pan, T` |
| `/Notify/Aux/Send/Pos`, `/Notify/Aux/Send/Width` | `i group, i index, i aux, d, T/F` |

Double-click to reset a pan sends one message with the center value.

## Loading a scene

**Verified** (v.17.6.26.456, 2026-12-24, "CE26" and a copy of it, five loads):

- `/Notify/Scene/Name s:<name>` and `/Notify/CurSceneIndex i:<index>` come three times within about
  0.25 s. In between and after them the desk sends its whole state on its own (`/Aux/Tracks`,
  `/Channels`, all send tables); the last tables arrive about 1.2 s after the first message.
- Both messages also come when the scene **list** changes (a scene is copied) and nothing is loaded.
- The app followed: the first load changed 120 values of "Khang IE", afterwards all sends in the app were
  those of the desk (except Talk Back, see below). With 16 phones open, all had the mix again about
  1.0 to 1.2 s after the scene. The later loads did not change any send.
- Not tested: loading another **show file**, and a scene that changes aux masters.

**Talk Back comes and goes**: when a MyMon-style client focuses an aux, the MyFOH connection also gets the
table of this aux, but without Talk Back (`8.0`). The service does that itself whenever a phone opens an
aux, takes the source for removed, and so Talk Back is missing in the app and in mixes saved then, until
the next full table. Known bug, not fixed yet.

## Channels hidden for MyMon

**Read on the real desk** (v.17.6.26.456, 2026-12-24). In eMotion the engineer can hide channels in
MyMon. The desk sends this as `/CP/UpdateHiddenChannels i:0 b:<528 bytes>`, as part of the answer to
`/Set/AuxId`, right after the mute of the aux master. It is **not** in what a MyFOH connection gets on
its own, and `/Aux/Channels` still lists the hidden channels: the client has to leave them out.

- The bytes are 33 rows of 16 bytes (128 bits), lowest bit first. Bit n of a row = input n (0-based).
- Row 0 counts for every aux. Row 1 + n belongs to aux n (combined order) and **turns row 0 around**
  for that aux: hidden = row 0 XOR row of the aux.
- How we know: in our session row 0 has the four "Voc n ME" channels, Zoom, Spotify, Host 1 + 2 …; the
  row of "Lia IE" has "Lia", "Amy", "Gino" and "Voc 2 ME". Exactly those three are off in her mix and
  the ME channel is on. The same holds for all eight singers. Not checked by switching it in eMotion.
- Not known: the bits after the inputs (83–85 and 103–118 are set in our session; groups, FX buses and
  others must be there), so only inputs are used. Also the first argument, always 0 so far.

## EQ of an aux

**Verified** (v.17.6.26.456, 2026-12-24, "Anna IE" and "Joao IE").

- The answer to `/Set/AuxId` has `/Notify/EQ/Band/Freq`, `…/Gain`, `…/Q` and `…/On` for the bands 1 to 4:
  `i group, i index, i band, value, T/F`. The last flag is `F` when the aux has no EQ (Light IE).
- Changes of an EQ reach **every** connection, also MyFOH ones and also when nobody has focused the aux. All
  were made through the protocol; changes with the mouse in eMotion were not tried.
- Limits of the desk: 16 to 21357 Hz (whole Hz), -18 to +18 dB (one decimal).
- **Q is reported in another unit than it is written**: written as the real Q (0.8), reported as 0 to 1000 on
  a log scale, `Q = 0.05 * 130^(v / 1000)`. 569.6 is Q 0.8; Q stops at 6.5.
- A band nobody has touched (Anna IE): 92, 351, 2890 and 10992 Hz, 0 dB, Q 0.8, on. The app resets a band to this.
- `/Notify/EQ/Graphs i:4` and then 4 × `i group, i index, i which, i points, b` is the finished curve, sent
  several times with every change. Which: 0 and 1 the EQ (left, right), 2 and 3 the low / high cut. The bytes are
  pairs of 16 bit little endian (x, y): x 0 to 1000 = 16 to 21357 Hz on a log scale, y 0 to 1000 = -18 to
  +18 dB (the cuts go below 0). 100 points, or a single one when the curve is flat.
- The app draws these curves instead of calculating its own, so Q and the cuts set at the desk are right.

## Solo: the headphones of the engineer

**Verified** (v.17.6.26.456, 2026-12-29, "Light IE" and "Khang IE", desk in cue mode). `/Set/Solo` is known from the Companion module.

- `/Set/Solo i group, i index, i 0/1` is the solo button of a track. The desk answers everybody with `/Notify/Solo i group, i index, i 0/1, i 1`,
  also when nothing changes. A new connection finds the buttons in `/Channels`, see above.
- 4 to 8 ms later `/Notify/InternalAssign i group, i index, i 7, i 0, i 0/1, i 1` tells what is on the cue bus (group 7), once for each
  change. Without any solo the desk puts its other source there, `6.5` ("Com FOH") in our session. It does not say after connecting
  what is on the cue bus.
- **Several solos add up** in our session ("latch"; the manual also knows "single"). To go from one aux to the next: the new one on, the old
  one off, in one go. The desk then never plays its other source in between.
- **Cue or Solo in Place** is a setting of the desk. In place, a solo mutes all other tracks (Waves manual, chapter Channel, Cue Section). No
  message we know of tells which one is set. The service expects the message about the cue bus within 200 ms and otherwise takes the solo
  back. Not tried: whether a desk with Solo in Place really leaves this message out.
- Where the signal is taken from (input, PFL, AFL) is also set at the desk. According to the manual a muted aux is heard all the same.

## Meters

**Read from our logs** (v.17.6.26.456, 2026-12-24), always silent, no audio device was connected.
`/Notify/Meters i:count (i group, i index, i side, f dB) × count` comes on a MyFOH connection without asking.

- One record per side: mono tracks only side 0, stereo ones 0 and 1. This fits the channel count in `/Channels` for all
  109 tracks (164 records): inputs, groups, FX buses, talkback, monitor buses and others.
- Silence is `-144.437`. We take 0 for full scale.
- Without signal they come rarely and irregularly (41 in four logs), so probably only when something changes or audio runs.
- To check with a signal: `node tools/sniff.ts` writes all of them to `logs/`, nothing has to be typed. Look at how often they
  come, and whether a value moves with the fader of the channel (after the fader) or not (before).
- The service holds peaks (they fall 24 dB per second) and sends whole dB about 8 times a second, only those that changed.
  After 2 s without a message the meters go to zero.

## Writing

**Verified** (v.17.6.26.456, 2026-12-17): written by this tool, confirmed by the desk with the
matching `/Notify/Aux/Send/*` message and by reading the table again. Unlike what the Companion
module notes for other messages, the desk **does** echo send changes back to the sender.

| Message | Arguments | Verified |
| ------- | --------- | -------- |
| `/Set/Aux/Send/Gain` | `i group, i index, i aux, d dB` | ✅ stereo aux |
| `/Set/Aux/Send/Pan` | `i group, i index, i aux, d -45…45` | ✅ stereo aux; **ignored on an Nx aux** |
| `/Set/Aux/Send/PanNX` | `i group, i index, i aux, d degrees` | ✅ Nx aux |
| `/Set/Aux/Send/On` | `i group, i index, i aux, T/F` | ✅ both kinds (2026-12-24) |
| `/Set/Aux/Send/Width` / `…/WidthNX` | `i group, i index, i aux, d -1…1` | ✅ stereo / Nx aux (2026-12-24); only means something for stereo sources |
| `/Set/Track/Out/Gain` | `i group, i index, d dB` | ✅ aux master (2026-12-24) |
| `/Set/Track/Out/Mute` | `i group, i index, T/F` | ✅ aux master (2026-12-24) |
| `/Set/EQ/Band/Freq`, `…/Gain`, `…/Q` | `i group, i index, i band (1-4), d` | ✅ eMo IEM aux (2026-12-24), see EQ |
| `/Set/EQ/Band/On` | `i group, i index, i band, T/F` | ✅ eMo IEM aux (2026-12-24) |
| `/Set/Solo` | `i group, i index, i 0/1` | ✅ stereo and eMo IEM aux (2026-12-29), see Solo |
| `/Set/AuxId` | `i aux` (-1 = none), the aux a MyMon client works on | see Connection |

What we learned while writing (2026-12-24):

- A level written to a send that is off at -inf **switches it on**. At a finite level it stays off.
  To load a mix without surprises: write `On` after the level.
- A positive `PanNX` is on the **right**: +90 is shown to the right of the head in eMotion (**verified**
  2026-12-24, Anna IE).
- `PanNX` wraps: writing 200 gives -160, writing -179.94 gives 180.
- **On and off changes the routing inside the desk, a level does not**: after every `On` the desk also sends
  `/Notify/InternalAssign i group, i index, i 25, i 15, i 0/1, i 1` (source, aux, assigned), one source after the other: 14 of them
  took 26 ms for off and 57 ms for on (2026-12-27). Levels never cause it, not even hundreds in a row.
- **-120 dB is the way to silence a send for a moment** (**verified** 2026-12-29, Light IE, 17 sends): the desk takes it, reports
  exactly -120, leaves the send on and only answers with `Gain`, down and up. From **-144** it also comes back, but
  then the desk sends an `On` for every send, even if it was on. Each write is confirmed within a few ms, also when down and up
  follow each other at once.
- A whole mix (60 changed sources, 137 values) is written and confirmed in about 0.8 s, and undoing
  it restored all 576 values of the table exactly.

## Open questions

1. Does the desk send the EQ again on its own after a scene? The app asks again on the page that shows it.
2. What does the desk send when another show file is loaded? The service reads everything again after
   `/Channels`, tested only with the demo desk. Scenes work, see above.
3. Meters: never seen with a signal, see above. How often do they come, are they before or after the fader, does it need a subscription?
4. What is `Pos`, and does it matter?
5. Does the desk send `/CP/UpdateHiddenChannels` to a MyFOH connection when the engineer changes it? If
   not, the service only notices when a phone opens an aux or a scene is loaded.
6. How long is the gap when a send is switched? The user knows from the desk that switching makes it compensate the latency of the
   plugins anew and mute for a moment (it fits `InternalAssign`, see above), we have not heard or measured it. Hear only this
   does not switch any more, mute and loading a mix still do.
