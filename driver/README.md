# macOS driver

`BlackHole.c` is an unmodified copy from
[BlackHole](https://github.com/ExistentialAudio/BlackHole) v0.7.3, (C) Existential
Audio Inc., GPL-3.0. `build.rs` compiles it with our own names and options:

- the visible device, "PatchMic", is only a microphone
- a hidden twin device is where the app plays the mix
- one sample rate (48 kHz) and no volume control, so other apps cannot change either
