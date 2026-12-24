# Contributing

Bug reports, test results and pull requests are all welcome. For a large change,
open an issue first, so we can agree on the approach before you spend time on it.

## Set up

Follow [Run it](README.md#run-it), then check that the tests pass:

```sh
cargo test
```

## Tests

| Command | What it checks | Needs |
|---------|----------------|-------|
| `cargo test` | Mixing, resampling, settings, feedback rules | Nothing |
| `cargo test tone_comes -- --ignored` | A tone goes into the virtual microphone and is recorded back | The virtual microphone |
| `cargo test records_only -- --ignored` | Recording a single app on macOS | macOS, and permission for your terminal to record system audio |
| `./scripts/test-macos-driver.sh` | The macOS driver, without installing it | macOS |

The second one records from the virtual microphone, so macOS may ask for
microphone access for your terminal.

## Before you open a pull request

```sh
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test
```

CI runs the same commands on macOS, Linux and Windows.

- Keep one topic per pull request, and say how you tested it.
- Write code, texts and commit messages in English.
- Do not add comments to the code. Use clear names, and put explanations in the
  README of the folder.
- Never allocate, lock or do I/O in an audio callback. See
  [src/README.md](src/README.md#the-audio-thread).
- Do not edit `driver/BlackHole.c`. See [driver/README.md](driver/README.md).

By contributing you agree that your work is licensed under GPL-3.0-or-later.

## Ideas for a first change

- Try the app on your Linux or Windows machine and report what happens
- Recording single apps on Linux and Windows: `list_apps` and `record_app` in
  `src/platform/`
- A global shortcut that mutes everything
- An icon in the menu bar or system tray
- Playing sound files as a source
- Noise suppression for microphones
- Installers for each system
