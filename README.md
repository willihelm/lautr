<h1 align="center">lautr</h1>

<p align="center">
  <strong>Your in-ear mix on your phone. And next week it is still there, whichever aux you get.</strong><br>
  Personal monitor mixing for bands on Waves eMotion LV1.
</p>

<p align="center">
  <a href="#install"><strong>Install</strong></a> ·
  <a href="#try-it-without-a-desk">Try it without a desk</a> ·
  <a href="#for-musicians">For musicians</a> ·
  <a href="#for-the-engineer">For the engineer</a> ·
  <a href="docs/DEVELOPMENT.md">Development</a>
</p>

<p align="center">
  <img src="docs/images/hero.webp" width="820" alt="Three phones: the 360° view, the faders and the saved mixes">
</p>

See how it works, in three minutes:

https://github.com/user-attachments/assets/33d9b0bb-6481-480c-9194-7978046461c4

Every musician opens a web page on their phone, picks today's in-ear and mixes. No app store, no account: one small program runs on the
desk computer, the phones scan a QR code. The app remembers who they are and brings their mix back, even if they are on another aux and
the channels have moved.

> **Status: prototype.** Tested against eMotion LV1 v17.6 on a Mac and against a pretend desk, not yet used in a service.
> See [Limits](#limits).

## What it does

<table>
  <tr>
    <td width="50%" valign="top" align="center">
      <img src="docs/images/recall.webp" width="300" alt="Choosing an in-ear and loading a saved mix onto it">
      <h3>Your mix comes along</h3>
      <p>Save your mix under your name and load it onto any aux. Channels are found by name, your own vocal is swapped to today's position. You see what changes before it happens, and one tap undoes it.</p>
    </td>
    <td width="50%" valign="top" align="center">
      <img src="docs/images/more-me.webp" width="300" alt="Pulling up the own fader, then plus turns everything else down">
      <h3>More me</h3>
      <p>Swipe anywhere on a channel. At 0 dB the fader stops, and from there <strong>+</strong> turns everything else down: you hear yourself better without the whole mix getting louder.</p>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top" align="center">
      <img src="docs/images/around.webp" width="300" alt="Dragging channels around the head in the 360° view">
      <h3>All around your head</h3>
      <p>Pull a dot closer and it gets louder, pull it around and it comes from somewhere else. The full circle on eMo IEM buses, the front half on stereo buses.</p>
    </td>
    <td width="50%" valign="top" align="center">
      <img src="docs/images/groups.webp" width="300" alt="Opening the drums group, then holding a name to hear only that channel">
      <h3>Groups, and hear only this</h3>
      <p>Channels are grouped by their LV1 colors. Tap a name to open the group. Hold a name and you hear only that, until you let go.</p>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top" align="center">
      <img src="docs/images/build.webp" width="300" alt="Building a mix from silence, one source after the other">
      <h3>Built step by step</h3>
      <p>No mix yet? Start from silence: first you, then one group after the other, each pulled closer until it is right. Or copy the mix of someone else.</p>
    </td>
    <td width="50%" valign="top" align="center">
      <img src="docs/images/eq.webp" width="300" alt="Moving EQ bands in the curve">
      <h3>Volume and EQ</h3>
      <p>The overall volume of your in-ear and its EQ, with the curve as LV1 draws it. Drag the bands, a double tap resets one.</p>
    </td>
  </tr>
</table>

### And the engineer sees everybody

<p align="center">
  <img src="docs/images/engineer.webp" width="820" alt="All monitors as tiles, a tap opens the mix of one musician">
</p>

A tile for every monitor: who is there, signal, level and mute. One tap opens that mix to help, one tap leads back.

## Install

Download the newest version from the [releases](https://github.com/willihelm/lautr/releases/latest):

- **Mac** (Apple Silicon): `…_macos-arm64.dmg`. Open it and drag the app to *Applications*. The app is not known to Apple, so macOS
  blocks it at first: allow it under *System Settings* → *Privacy & Security*. When it asks for the local network, allow that too.
- **Windows**: `…_windows-x64.exe`, into a folder of its own where this user may write (not *Programs*), best renamed to
  `lautr.exe`. If SmartScreen warns: *More info* → *Run anyway*.

### Try it without a desk

Start the app and switch on *Demo without a desk*. The pretend desk has a whole band, moving meters and a database of its own.

### First start

1. **Start the app** with a double click, on the desk computer or any other computer in its network, before or after eMotion. It finds
   the desk by itself. Its window shows the QR code for the phones and, only this once, the **admin PIN**: you need it for the engineer
   area on other devices. If it gets lost, *New PIN* sets another one.
2. **The engineer area** opens in a window of its own, on this computer without the PIN.
3. **Check the vocals** under *Settings* → *Vocal positions*: which vocal and which ME channel belong to which aux. Accept the suggestions
   if they are right. The app needs this to swap the own voice of a singer.
4. **Hide buses** musicians should not see, under *Settings*.
5. **Hand out the QR code** from the window or from *Settings*. Phones have to be in the same network.

> [!IMPORTANT]
> - **Keep the address the same.** Phones are recognised by a cookie that belongs to the address. Give the computer a fixed IP or use
>   the `.local` name, and always hand out the same one.
> - **Use the network of the band, not the guest Wi-Fi.** There is no encryption (plain HTTP).

## For musicians

1. Scan the QR code, type your name and pick your in-ear.
2. Pull up what you need, or build your mix step by step.
3. Sounds good? Save it under *My mixes*. Next time the app offers it to you.

Good to know:

- **You cannot break anything.** The arrows at the top undo and redo every step.
- **Forgot to save?** If you changed something in the app, it keeps one state per day by itself, the last ten of them.
- **Make it yours:** mark favorites, hide channels you do not need and build groups of your own. Tap a channel name or look under *More*.
- **Which one is me?** Play a note and see which channel lights up. That one stays pinned to the left.
- **Only the direction:** the lock beside the circle keeps the volumes as they are while you drag. The small ring on every fader moves that
  channel, too.
- **Start over:** *Reset* sets every channel to −∞ and to the center. One tap on undo brings the mix back.
- **Screen lock:** *More* → *Lock screen* against accidental taps on stage.
- **Icon on the home screen:** the app shows the steps for iPhone, iPad and Android, later also under *More*. It stays a web page: Android
  opens it in the normal browser.

## For the engineer

- **Limits and locks:** the highest level of the faders and of the overall volume (at first 0 dB for the overall volume), and a lock for mixing or
  loading, for everybody or for one device.
- **Hidden in eMotion, hidden here:** inputs you have hidden for MyMon do not appear in the app either.
- **On your headphones:** if you like, the desk solos the mix you open (*Settings* → *General*). The desk has to be set to *Cue*, not to
  *Solo in Place*.
- **Start with the computer:** a switch in the window and under *Settings* → *General*. The server then starts with its current options as
  soon as this user logs in, with the window minimized; for a computer nobody touches, also turn on automatic login. Switch it off and on
  again after moving the program or changing its options.
- **Closing the window** asks first whether the server should stop or go on minimized.

### Options and the terminal

In a terminal the same program runs without a window. On a Mac it is inside the app:
`"/Applications/lautr.app/Contents/MacOS/lautr" --terminal`.

| Option | |
| ------ | - |
| `--demo` | pretend desk, to try everything without LV1 (own database) |
| `--port 8080` | port of the web page |
| `--admin-pin 1234` | sets a new PIN |
| `--desk-host 192.168.1.20` | desk on another computer, if there is more than one |
| `--name lautr` | announces `http://lautr.local` in the network |
| `--data-dir <folder>` | where the database `mixes.db` lives |
| `--window`, `--terminal` | always or never with a window |
| `--background` | starts with the window minimized |

### Backup

*Settings* → *General* → *Backup*: choose a folder on the server computer that Google Drive, iCloud or Dropbox uploads (or a USB stick).
After changes, at most once an hour and when it stops, the server puts a copy of all people, mixes and settings there: one file for each
day, the last 30 days stay. The PIN and the devices are not in it. *Restore* brings one of the copies back, also on a new computer:
choose the same folder there first. The server only sees the folder, not whether the upload worked.

Do not put the database itself (`--data-dir`) into such a folder: it can be damaged there.

### Updates

The server looks for a new version when it starts and every six hours. The engineer view then
shows what is new and installs it with one tap, never by itself. The server restarts, the phones are disconnected for a few seconds
and load the new page on their own; the mixes on the desk go on. Only programs signed with our key are accepted. The version before stays
beside the new one as `lautr.old` (Windows: `lautr.exe.old`, Mac app: in `Contents/Resources`), to go back by hand. Without internet nothing happens. The
server only downloads from GitHub, it sends nothing about you or your mixes.

## Limits

- Phones and tablets need at least iOS 12 (Safari 12). That version has only been simulated so far.
- The Windows program, its window and its automatic start have not been tried on a real computer yet. Without Microsoft's WebView2
  (part of Windows 11) it runs in the console window.
- Loading another show file in LV1 is only tested with the demo desk.
- Meters (signal of each channel and of the own in-ear) are built from recorded messages without signal and have only been seen with the demo desk. Without signal from the desk the app shows none.

## Credits

The protocol code is a condensed port of the
[Companion module for Waves LV1](https://github.com/bitfocus/companion-module-waves-lv1)
by Miguel Lourenço (MIT, see `THIRD_PARTY_LICENSE-companion-module-waves-lv1.txt`).

Not affiliated with Waves Audio.
