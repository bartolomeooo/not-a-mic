<img src="assets/logo.svg" width="112" alt="Not a Mic logo: a ghost with a sound wave for a mouth">

# Not a Mic

[![CI](https://github.com/bartolomeooo/not-a-mic/actions/workflows/ci.yml/badge.svg?branch=master)](https://github.com/bartolomeooo/not-a-mic/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/bartolomeooo/not-a-mic)](https://github.com/bartolomeooo/not-a-mic/releases/latest)

A virtual microphone that carries whatever you put into it. Mix your real
microphones with the sound of single apps, such as Spotify, or of the whole
computer, then choose **Not a Mic** as the microphone in Zoom, Discord, OBS or any other app.

It is free and open source, and on macOS it is an alternative to Loopback.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/demo-dark.gif">
  <img src="docs/demo-light.gif" width="460" alt="Adding Spotify next to a microphone in Not a Mic, then turning Spotify down to 60%">
</picture>

## How it works

```
your microphone ──┐
second microphone ┼─► Not a Mic app ─► "Not a Mic" microphone ─► Zoom, Discord, OBS
Spotify, browser ─┘    (volume, mute,
                        mix, limiter)
```

The app records every source you add, mixes them, and plays the result into a
virtual microphone. Other apps see it as an ordinary microphone.

| System | Where the microphone comes from | State |
|--------|---------------------------------|-------|
| macOS 14.2+ | Our own [driver](driver/README.md), added with one click | Tested, needs more real use |
| Linux | PipeWire or PulseAudio, created automatically | Needs testers |
| Windows | [VB-CABLE](https://vb-audio.com/Cable/), a free driver you install yourself; it appears as "CABLE Output" | Needs testers |

Single apps can be added on macOS only for now. The sound of the whole computer
needs macOS 14.6 or newer; on Linux it is the microphone called "Monitor of ...".

## Install

**macOS and Linux**

```sh
curl -fsSL https://raw.githubusercontent.com/bartolomeooo/not-a-mic/master/install.sh | sh
```

**Windows**, in PowerShell. Install [VB-CABLE](https://vb-audio.com/Cable/) too.

```powershell
irm https://raw.githubusercontent.com/bartolomeooo/not-a-mic/master/install.ps1 | iex
```

If the app says "One step left", follow it. On macOS, click **Add microphone**.

The app looks for a new version once a day and offers it at the top of the window.
Checking contacts GitHub and sends nothing about you or your sound.

You can also download the files from [Releases](../../releases/latest). The app has
no paid Apple or Microsoft signature yet, so your system warns about a file
downloaded with a browser. The commands above check the file's checksum instead.

## Try it

1. Click **Add source** and pick **Test tone**.
2. Open any app that can record or show a microphone level, and choose
   **Not a Mic** there. You should hear a steady tone.
3. Remove the tone and add your real microphone or an app that plays sound. macOS
   asks for permission the first time.

If an app stays silent on macOS, allow Not a Mic in System Settings > Privacy &
Security > Screen & System Audio Recording.

To hear the mix yourself, pick your headphones next to **Hear the mix**.

If something does not work, please open a [bug report](../../issues/new/choose).

## Build it yourself

1. Install [Rust](https://rustup.rs). It picks the right version for this project
   on its own.
2. On Debian or Ubuntu, also run `sudo apt install libasound2-dev pkg-config pulseaudio-utils`.
   On macOS, run `xcode-select --install` if you do not have the command line tools.
3. In the project folder:

   ```sh
   cargo run --release
   ```

   On macOS, build the app bundle instead, so that macOS asks for permissions in the
   app's own name:

   ```sh
   ./scripts/bundle-macos.sh
   open "dist/Not a Mic.app"
   ```

4. Check that everything passes with `./scripts/check.sh`.

## Remove it

Remove the microphone first, then delete the app:

| System | Remove the microphone | Delete |
|--------|-----------------------|--------|
| macOS | `"/Applications/Not a Mic.app/Contents/MacOS/not-a-mic" --uninstall-mic` | `/Applications/Not a Mic.app` |
| Linux | `~/.local/bin/not-a-mic --uninstall-mic` | `~/.local/bin/not-a-mic` |
| Windows | Uninstall VB-CABLE in the settings | `%LOCALAPPDATA%\Programs\Not a Mic` |

## Contribute

Reports from Linux and Windows are the most useful help right now. To change the
code, start here:

- [CONTRIBUTING.md](CONTRIBUTING.md): how to test and send a change
- [src/README.md](src/README.md): how the code is organized
- [driver/README.md](driver/README.md): the macOS driver
- [docs/releasing.md](docs/releasing.md): how a new version reaches people

## License

[GPL-3.0-or-later](LICENSE), because the macOS driver built into the app is
[BlackHole](https://github.com/ExistentialAudio/BlackHole), which requires it. The
font is [Inter](https://github.com/rsms/inter) ([OFL](assets/Inter-LICENSE.txt)).
