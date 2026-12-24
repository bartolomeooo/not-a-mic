<img src="assets/logo.svg" width="112" alt="Not a Mic logo: a ghost with a sound wave for a mouth">

# Not a Mic

A virtual microphone that carries whatever you put into it. Mix your real
microphones with the sound of single apps, such as Spotify, or of the whole
computer, then choose **Not a Mic** as the
microphone in Zoom, Discord, OBS or any other app.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshot-dark.png">
  <img src="docs/screenshot-light.png" width="460" alt="The Not a Mic window with three sources">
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

## Run it

1. Install [Rust](https://rustup.rs): 1.87 or newer, or 1.88 on Linux.
2. On Debian or Ubuntu, also run `sudo apt install libasound2-dev pkg-config pulseaudio-utils`.
   On macOS, run `xcode-select --install` if you do not have the command line tools.
3. In the project folder, start the app:

   ```sh
   cargo run --release
   ```

   On macOS, build the app bundle instead, so that macOS asks for microphone access
   in the app's own name:

   ```sh
   ./scripts/bundle-macos.sh
   open "dist/Not a Mic.app"
   ```

4. If the app says "One step left", follow it. On macOS, click **Add microphone**.

## Try it

1. Click **Add source** and pick **Test tone**.
2. Open any app that can record or show a microphone level, and choose
   **Not a Mic** there. You should hear a steady tone.
3. Remove the tone and add your real microphone or an app that plays sound. macOS
   asks for permission the first time.

If an app stays silent on macOS, allow Not a Mic in System Settings > Privacy &
Security > Screen & System Audio Recording.

To hear the mix yourself, pick your headphones next to **Listen**.

If something does not work, include the output of `cargo run -- --list-devices` in
your [bug report](../../issues/new/choose).

To remove the microphone from your system, run `cargo run -- --uninstall-mic`.

## Contribute

Reports from Linux and Windows are the most useful help right now. To change the
code, start here:

- [CONTRIBUTING.md](CONTRIBUTING.md): tests, rules and ideas for a first change
- [src/README.md](src/README.md): how the code is organized
- [driver/README.md](driver/README.md): the macOS driver

## License

[GPL-3.0-or-later](LICENSE). The macOS driver is based on
[BlackHole](https://github.com/ExistentialAudio/BlackHole) (GPL-3.0), the font is
[Inter](https://github.com/rsms/inter) ([OFL](assets/Inter-LICENSE.txt)).
