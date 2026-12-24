# PatchMic

Mix any audio inputs into one virtual microphone. Pick the sources, set their
levels, and choose that microphone in Zoom, Discord, OBS or any other app.

![PatchMic window](docs/screenshot.png)

- Several microphones and interfaces at once, plus system audio
- Gain, mute, solo, mono and a level meter for each source
- One button that mutes everything
- A limiter, so a loud mix never clips
- Monitoring on headphones
- Reconnects devices that were unplugged

## Status

Early version.

| System  | Virtual microphone comes from | State |
|---------|-------------------------------|-------|
| macOS 14.2+ | [BlackHole](https://github.com/ExistentialAudio/BlackHole), installed separately | Tested end to end |
| Linux   | PipeWire or PulseAudio, created automatically | Compiles, not tried on a real desktop yet |
| Windows | [VB-CABLE](https://vb-audio.com/Cable/), installed separately (not open source) | Compiles, not tried yet |

System audio needs macOS 14.6 or newer. On Linux it is listed among the inputs as
"Monitor of ...".

## Run

You need [Rust](https://rustup.rs) 1.87 or newer. On Linux also install
`libasound2-dev` and `pulseaudio-utils`.

```sh
cargo run --release
```

On macOS, build an app bundle instead, so the microphone permission belongs to
PatchMic and not to your terminal:

```sh
./scripts/bundle-macos.sh && open dist/PatchMic.app
```

`patchmic --headless` runs the saved mix without a window, and
`patchmic --list-devices` prints what the system sees.

## How it works

```
mic 1 ────────► ring buffer ► resampler ► gain ─┐
mic 2 ────────► ring buffer ► resampler ► gain ─┼► mix ► limiter ► virtual cable ► other apps
system audio ─► ring buffer ► resampler ► gain ─┘                └► headphones
```

Every device has its own clock, and no two run at exactly the same speed. Each
source therefore has its own buffer and a resampler that follows the drift. The
virtual cable's clock drives the mix.

| File | Contents |
|------|----------|
| `src/dsp.rs` | Mixer, resampler, limiter. No I/O, no locks, no allocation |
| `src/engine.rs` | Audio streams, reconnecting, feedback checks |
| `src/platform.rs` | Differences between systems |
| `src/app.rs` | Window |

## Tests

```sh
cargo test
cargo test -- --ignored
```

The first command needs no audio devices. The second plays a tone through the
virtual microphone and records it back.

## License

[GPL-3.0-or-later](LICENSE)
