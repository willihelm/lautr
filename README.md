# LV1 Mon Recall

Save and recall in-ear monitor mixes on Waves eMotion LV1, per musician: store the mix of an aux
bus under a person's name and load it onto whatever aux that person has today.

Musicians open a web page on their phone, pick today's aux and mix themselves. The app knows the
phone again next week and loads the mix of that person, on any aux.

**Status:** prototype. Tested against eMotion LV1 v17.6 on a Mac and against a demo desk, not yet
used in a service. What is not verified yet is listed under [Limits](#limits).

- [docs/IDEA.md](docs/IDEA.md): the problem, the concept and the roadmap
- [docs/PROTOCOL.md](docs/PROTOCOL.md): what we know about the LV1 MyRemote protocol

## What it does

- **Mix**: a fader per channel or group in the colors of the LV1 session, with **+** on top. From
  0 dB on **+** turns everything else down instead; the fader itself can go higher, but coming from
  below it stops at 0 dB first. Groups follow the channel colors, a tap on the
  name opens ("spills") the group. Musicians can add groups of their own, hide channels
  and mark favorites, which get a fader of their own in the overview.
  Inputs the engineer has hidden for MyMon in eMotion do not appear here either.
- **360°**: every channel or group is a dot around the head. Pulled closer it gets louder, pulled around it
  comes from somewhere else, pushed over the edge it is out of the mix. Dots glow with the signal. eMo IEM
  buses use the full circle, stereo buses the front half, mono buses have no such view. A switch under
  *Mehr* (more) brings back the plain ring where only the direction counts.
  The lock beside the circle keeps the volumes as they are while dragging, so only the direction changes.
  A small picture on every channel shows its place, a tap on it moves the channel.
- **Hear only this**: hold a name or a dot and everything else is silent until the finger lets go. The server
  brings the mix back by itself when the phone is gone.
- **Undo and redo** for every step, and a history to go back to any moment.
- **Reset**: every channel to −∞ and to the center after a confirmation. It is one step of the history, so one tap brings the mix back. Talkback, aux master and EQ stay.
- **Step by step**: builds a mix from silence, the own channel (or group, for example the drums) first, then one group after the other. Who does not
  know their channel plays a note and sees which one lights up.
- **Saved mixes** per person, on any aux. Channels are found by name, then by number. The own vocal
  and ME channel are swapped when the person stands on another position. A preview shows what
  changes, and every load can be undone. Whoever changes something in the app also gets one automatic state per day, the last ten are
  kept. What others do on the same monitor later that day never ends up in it.
- **Copy** the current mix of any other in-ear, saved or not, or a saved mix of another musician. The own voice is swapped or stays as it is.
- **Output**: volume (up to 0 dB, the engineer can change this limit) and mute of the aux master, EQ with the curve as LV1 draws it (including Q and low / high cut).
  Bands are moved in the picture or with faders, have a Q slider and can be switched off. A double tap resets a band.
- **Engineer view** (PIN): a tile for every monitor with who is there, signal, level and mute. A tap opens the mix of that
  person to help, one more tap (or the back gesture of the phone) leads back to the tiles. If you like, the desk solos the open mix
  for your headphones (*Einstellungen* → *Allgemein*, the desk has to be in cue mode, not in Solo in Place). Behind *Einstellungen* (settings): locks,
  limits, people, devices, QR codes for the phones (musicians find one under *Mehr*, too), positions with their vocal
  and ME channel, groups.
  Musicians see every bus until it is hidden here, the FX buses at the end of the list.

## Run

One program without an installer, for the desk computer or any other computer in its network:
`lv1-mon-recall` (Mac) or `lv1-mon-recall.exe` (Windows). Start it with a double click or in a
terminal, before or after eMotion. It prints the address for the phones and, on the first start,
the **admin PIN**.

| Option | |
| ------ | - |
| `--demo` | pretend desk, to try everything without LV1 (own database) |
| `--port 8080` | port of the web page |
| `--admin-pin 1234` | sets a new PIN |
| `--desk-host 192.168.1.20` | desk on another computer, if there is more than one |
| `--name monmix` | announces `http://monmix.local` in the network |
| `--data-dir <folder>` | where the database `mixes.db` lives |

Before the first service: open *Technik* (engineer) → *Einstellungen* (settings) → *Vocal-Plätze* (positions), check the
suggested vocal and ME channels and accept them.

**Start with the computer:** a switch in the engineer view (*Einstellungen* → *Allgemein*), for Mac and Windows. The
server then starts with the options it is running with at that moment, as soon as this user logs in; for a
computer that nobody touches, also turn on automatic login. Switch it off and on again after moving the
program or changing its options. On a Mac there is no window then, the messages are in `server.log` in the
data folder, and macOS may ask once whether the program may use the local network: allow it.

**Keep the address the same.** The phones are recognised by a cookie that belongs to the address. Give
the computer a fixed IP or use the `.local` name, and always hand out the same one.

**Icon on the home screen.** No browser lets a page put it there by itself, so the app shows the steps for
iPhone / iPad or Android once after the name was chosen, and later under *Mehr* (more). A phone that came by
IP is sent to the `.local` name first, if it can reach it, because the icon keeps the address it was made at.
Android opens the icon in the normal browser: a real web app would need HTTPS there.

There is no encryption (plain HTTP): run it in the network of the band, not in the guest Wi-Fi.

## Build

Needs Node.js 23.6+ and Rust. The Windows build on a Mac also needs `cargo install cargo-xwin` and
`rustup target add x86_64-pc-windows-msvc`.

```sh
npm run build           # dist/lv1-mon-recall
npm run build:windows   # dist/lv1-mon-recall.exe
```

On Windows itself: `npm --prefix web ci`, `npm --prefix web run build`, then
`cargo build --release --manifest-path server/Cargo.toml`.

Development, after `npm --prefix web ci`:

```sh
npm run dev             # http://localhost:5173, rebuilds on every change, with a pretend desk
npm run dev -- --desk   # the same with the real desk and a database of its own
npm run deploy          # Mac: tests, release build, restart of the server on port 8080
```

`deploy` leaves the running server alone when a test or the build fails, and goes back to the old version
when the new one does not start. The phones lose the connection for a moment.
Tests: `cargo test` in `server/`, `npm test` and `npm run check` in `web/`.

## Limits

- Phones and tablets need at least iOS 12 (Safari 12). That version has only been simulated so far.
- The Windows build compiles but has not been started on Windows yet, and neither has the automatic start there.
- Loading another show file in LV1 is only tested with the demo desk.
- Meters (signal of each channel and of the own in-ear) are built from recorded messages without signal and have only been seen with the demo desk. Without signal from the desk the app shows none.

## Sniffer

A tool to look at the protocol. Needs `npm install`.

Connects to eMotion LV1 like Waves' MyFOH app, prints what the desk sends and writes everything
to `logs/<time>.jsonl`.

```sh
npm run sniff                     # find the desk and listen
npm run sniff -- --aux 16         # also read all sends of aux 16
npm run sniff -- --style mymon    # register as MyMon instead of MyFOH
npm run sniff -- --host 192.168.1.20 --port 63111   # skip discovery
```

While it runs, type commands (`help` lists them). Numbers are 1-based like in eMotion, the aux
number is the position in the aux list the sniffer prints at the start.

| Command | Does |
| ------- | ---- |
| `mark <text>` | writes a marker into the log, e.g. before you move something in eMotion |
| `sends <aux>` | reads all sends of an aux |
| `gain <ch> <aux> <dB>`, `pan <ch> <aux> <value>`, `on <ch> <aux> <0\|1>` | change a send (**changes the desk!**) |
| `raw /Address i:1 d:-10 s:text T F` | send any message |
| `quit` | |

The ping/meter noise is hidden on screen (`--all` shows it) but always written to the log.

## Credits

The protocol code is a condensed port of the
[Companion module for Waves LV1](https://github.com/bitfocus/companion-module-waves-lv1)
by Miguel Lourenço (MIT, see `THIRD_PARTY_LICENSE-companion-module-waves-lv1.txt`).

Not affiliated with Waves Audio.
