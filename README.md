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
- **360°** panning on eMo IEM buses, left / right on stereo buses, no panning on mono buses.
  A small picture on every channel shows its place, a tap on it moves the channel.
- **Saved mixes** per person, on any aux. Channels are found by name, then by number. The own vocal
  and ME channel are swapped when the person stands on another position. A preview shows what
  changes, and every load can be undone.
- **Copy** the current mix of any other in-ear, saved or not, or a saved mix of another musician. The own voice is swapped or stays as it is.
- **Output**: volume and mute of the aux master, EQ with the curve as LV1 draws it (including Q and low / high cut).
  Bands are moved in the picture or with faders, have a Q slider and can be switched off. A double tap resets a band.
- **Engineer view** (PIN): positions with their vocal and ME channel, groups, people, devices, who
  is on which aux, locks, QR codes for the phones.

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

Before the first service: open *Technik* (engineer) → *Vocal-Plätze* (positions), check the
suggested vocal and ME channels and accept them.

**Keep the address the same.** The phones are recognised by a cookie that belongs to the address. Give
the computer a fixed IP or use the `.local` name, and always hand out the same one.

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
- The Windows build compiles but has not been started on Windows yet.
- The left / right direction of the 360° view has not been checked by ear. If the sides are swapped, there is a switch in the engineer view.
- Behaviour when a scene is recalled in LV1 is only tested with the demo desk.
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
