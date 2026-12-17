# LV1 Mon Recall

Save and recall in-ear monitor mixes on Waves eMotion LV1, per musician: store the mix of an aux
bus under a person's name and load it onto whatever aux that person has today.

**Status:** protocol spike. Reading a whole aux mix and writing send level and pan work
(verified on eMotion LV1 v17.6); the CLI prototype is next.

- [docs/IDEA.md](docs/IDEA.md): the problem, the concept and the roadmap
- [docs/PROTOCOL.md](docs/PROTOCOL.md): what we know about the LV1 MyRemote protocol

## Requirements

- Node.js 23.6 or newer (runs the TypeScript directly)
- eMotion LV1 running on this computer or in the same network

```sh
npm install
```

## Sniffer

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
