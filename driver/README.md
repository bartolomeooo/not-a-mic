# macOS driver

macOS only shows a virtual microphone if a driver provides it. This one is
[BlackHole](https://github.com/ExistentialAudio/BlackHole), built with our own name
and options.

## Two devices

| Device | Visible | Role |
|--------|---------|------|
| Not a Mic | Yes | The microphone other apps record from |
| Not a Mic Playback | No | Where the app plays the mix |

Both share one buffer, so what goes into the second comes out of the first. The
driver runs at 48 kHz only and has no volume control, so other apps cannot change
either.

## Files

| File | Contents |
|------|----------|
| `BlackHole.c` | Unmodified copy from BlackHole v0.7.3, (C) Existential Audio Inc., [GPL-3.0](LICENSE) |
| `Info.plist` | Our bundle description |
| `smoke_test.c` | Loads the driver and passes a signal through it |

`build.rs` in the main folder sets the options, compiles the driver and signs it.
The app contains the result and copies it to `/Library/Audio/Plug-Ins/HAL` when the
user clicks **Add microphone**.

## Test

```sh
./scripts/test-macos-driver.sh
```

This does not install anything.

## Install and remove by hand

```sh
cargo run -- --install-mic
cargo run -- --uninstall-mic
```

Both ask for an administrator password and restart the audio service, which stops
all sound for a moment.

## Update BlackHole

Replace `BlackHole.c` with the file from a newer release, change the version in this
README, and run the test. Keep the file unmodified: options belong in `build.rs`.

## Signing

Local builds are signed ad hoc, which is enough on your own Mac. For a release, set
`NOT_A_MIC_SIGN_IDENTITY` to a Developer ID certificate and have Apple notarize the
app.
