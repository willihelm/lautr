# Development

A server in Rust (`server/`: axum, SQLite) with the web app (`web/`: Svelte 5, Vite) built into one program.

- [IDEA.md](IDEA.md): the problem, the concept and the roadmap
- [PROTOCOL.md](PROTOCOL.md): what we know about the LV1 MyRemote protocol

## Build

Needs Node.js 23.6+ and Rust. The Windows build on a Mac also needs `cargo install cargo-xwin` and
`rustup target add x86_64-pc-windows-msvc`.

```sh
npm run build           # dist/lautr
npm run build:app       # Mac: dist/lautr.app and dist/lautr.dmg
npm run build:windows   # dist/lautr.exe
```

It is one program with or without a window ([desktop.rs](../server/src/desktop.rs)): with one inside the `.app`, after a double click on
Windows and with `--window`; without one in a terminal and with `--terminal`. The icon of the `.exe` needs `llvm-rc` when built on a Mac
(`brew install llvm`, and its `bin` in the PATH).

On Windows itself: `npm --prefix web ci`, `npm --prefix web run build`, then
`cargo build --release --manifest-path server/Cargo.toml`.

## Work on it

After `npm --prefix web ci`:

```sh
npm run dev             # http://localhost:5173, rebuilds on every change, with a pretend desk
npm run dev -- --desk   # the same with the real desk and a database of its own
npm run deploy          # Mac: tests, release build, restart of the server on port 8080
```

`deploy` leaves the running server alone when a test or the build fails, and goes back to the old version
when the new one does not start. The phones lose the connection for a moment.

Tests: `cargo test` in `server/`, `npm test` and `npm run check` in `web/`.

## Pictures of the README

```sh
npm ci && npm --prefix web ci         # once
npm run screenshots                   # all pictures, about a minute
npm run screenshots -- recall eq      # only these
npm run screenshots -- --show         # with a visible browser
```

[tools/screenshots.ts](../tools/screenshots.ts) starts the app with the pretend desk and a throwaway database, moves a finger over the
screen and writes the animations to `docs/images/`. Run it when the app looks different. What each picture shows is a few lines under
`STORIES`. It finds buttons by their English text: if one was renamed, it says which one it is waiting for. It uses the Chromium of
Playwright (`npx playwright install chromium`) or else the installed Chrome.

## The video

```sh
npm run video                         # everything, about three minutes
npm run video -- save recall          # only these scenes again, the others from last time
```

[tools/video.ts](../tools/video.ts) films all functions in the same way, with text and music, and writes `dist/lautr-video.mp4`. What it
shows and says is under `SCENES`. The music is public domain, from the closed site FreePD.com; it is downloaded from the Internet Archive
once and compared with a checksum. What both tools share (the pretend desk, the band) is in [tools/band.ts](../tools/band.ts).

The video is not in the repository, every new version would stay in its history. To show it in the README, upload it to GitHub:
edit the README on github.com, drag the file into the editor, and put the address it inserts
(`https://github.com/user-attachments/assets/…`) on a line of its own in place of the old one. GitHub takes at most 10 MB; the tool stays
below that.

## Release

Set the version in `server/Cargo.toml` (and run `cargo check`, for `Cargo.lock`), commit it, then
`git tag v1.2.3 && git push origin main v1.2.3`. GitHub builds, signs and publishes both programs; the notes are the `feat`, `fix` and
`perf` commits since the last tag
([tools/changelog.ts](../tools/changelog.ts)). The engineer sees them before an update, for all versions since the installed one, and
later under Settings → What's new. `node tools/try-update.ts` plays an update through on this computer.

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
