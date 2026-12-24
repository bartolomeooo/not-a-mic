# Contributing

Bug reports, test results and pull requests are all welcome. For a large change,
open an issue first, so we can agree on the approach before you spend time on it.

## Set up

Fork the repository, clone your fork, and follow
[Build it yourself](README.md#build-it-yourself).

## Tests

| Command | What it checks | Needs |
|---------|----------------|-------|
| `cargo test` | Mixing, resampling, speed, settings, updates, feedback rules | Nothing |
| `cargo test tone_comes -- --ignored` | A tone goes into the virtual microphone and is recorded back | The virtual microphone |
| `cargo test records_only -- --ignored` | Recording a single app on macOS | macOS, and permission for your terminal to record system audio |
| `./scripts/test-macos-driver.sh` | The macOS driver, without installing it | macOS |

The second one records from the virtual microphone, so macOS may ask for
microphone access for your terminal.

## Send a change

1. Create a branch in your fork.
2. Make the change and run `./scripts/check.sh`.
3. Open a pull request to `master` and say how you tested it.

CI runs the same checks on macOS, Linux and Windows, and also checks the licenses
and known security problems of dependencies. Your first pull request waits until the
maintainer starts CI. Only the maintainer merges, and each pull request becomes one
commit on `master`.

## Rules for the code

CI enforces most of these:

- No comments. Use clear names, and put explanations in the README of the folder.
- No `unwrap`, `expect` or `panic` outside tests. Return an error with a message the
  user can act on.
- `unsafe` only in `src/platform/macos/`.
- Files stay under 500 lines.
- Never allocate, lock or do I/O in an audio callback. A test counts allocations. See
  [src/README.md](src/README.md#the-audio-thread).
- Make wrong states impossible: a checked type such as `Volume` or `ChannelId`
  instead of a bare number, private fields, and system differences only behind the
  `Platform` trait.
- Keep one topic per pull request, and write everything in English.
- Do not edit `driver/BlackHole.c`. See [driver/README.md](driver/README.md).

By contributing you agree that your work is licensed under GPL-3.0-or-later.

## Ideas for a first change

- Try the app on your Linux or Windows machine and report what happens
- Recording single apps on Linux and Windows: `list_apps` and `record_app` of the
  `Platform` trait
- A global shortcut that mutes everything
- An icon in the menu bar or system tray
- Playing sound files as a source
- Noise suppression for microphones
- Packages for Homebrew, winget or Flathub
