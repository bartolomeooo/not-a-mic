# Code

| Path | Contents |
|------|----------|
| `main.rs` | Command line options, window and headless mode |
| `ui/` | The window: `mod.rs` layout, `widgets.rs` controls, `theme.rs` colors and fonts |
| `engine.rs` | Sources, reconnecting, protection against feedback |
| `audio.rs` | Opening devices with [cpal](https://github.com/RustAudio/cpal) |
| `dsp.rs` | Mixer, resampler and limiter, with no device access |
| `platform/` | The virtual microphone on each system |
| `config.rs` | Saved settings |

## How sound flows

```
source callback ─► ring buffer ─► Reader ─► volume ─┐
source callback ─► ring buffer ─► Reader ─► volume ─┴► Mixer ─► limiter ─► virtual microphone
                                                                   └─► ring buffer ─► headphones
```

The virtual microphone asks for the next block of audio, and that call runs the
`Mixer`. Its clock drives everything else.

## Clocks

Two audio devices never run at exactly the same speed, even when both say 48 kHz.
Without a correction, a buffer between them slowly fills up or runs dry. `Reader`
converts the sample rate and changes its speed by up to 0.5% to hold the buffer at
its target. After a dropout it aims for a larger buffer, up to 150 ms.

## The audio thread

Audio callbacks must finish within a few milliseconds, so they never allocate, free,
lock or do I/O:

- Settings, meters and the waveform are atomics, in `ChannelParams` and `MasterParams`.
- Adding and removing sources goes through a queue of `Command`.
- Removed objects return through a queue of `Trash` and are freed by the UI thread.

The one exception is a stream that fails: its error callback stores a message.

## Failed devices

`Engine::tick` runs every two seconds with a fresh list of devices. It reopens
streams that reported an error, and streams whose callback has gone quiet, for
example after the computer wakes up.

## Adding a system

Create a file in `platform/` with the functions listed in `platform/mod.rs`:

| Item | Purpose |
|------|---------|
| `MIC_NAME` | Name other apps show |
| `SETUP` | What the window says when the microphone is missing |
| `is_own_device` | Hides our own devices from the lists and prevents feedback |
| `prepare_mic` | Creates the microphone if that needs no permission |
| `mic_present` | Whether the microphone is there |
| `install_mic`, `uninstall_mic` | Add or remove it with the user's permission |
| `open_mic` | Starts playing the mix into it |
| `list_apps` | Apps that use audio, each with its processes |
| `record_app` | Records only those processes |
| `app_icon` | The app's icon as pixels |

`no_apps.rs` stands in for the last three where they are not written yet.

## Recording one app

On macOS, `platform/macos/apps.rs` asks the system for a process tap and wraps it in
a private aggregate device. Browsers and similar apps play sound from helper
processes, so all processes inside the same `.app` count as one app. When that set
changes, `Engine::tick` opens the tap again.

## Saved state

The app saves within seconds of a change, so it survives a crash too. Both files
are in the user's config folder, under `not-a-mic`:

- `config.json`: sources with their volume, mute, Solo and Mono, the main mute
  and the listening device. A file that cannot be read is kept as
  `config.json.broken`, and the app starts with defaults.
- `window.ron`: the position and size of the window.
