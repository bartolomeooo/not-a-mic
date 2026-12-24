# Releasing

Only the maintainer can release. One command does it:

```sh
./scripts/release.sh patch
```

Use `minor` for new features and `major` for changes that break people's setup. The
script raises the version in `Cargo.toml` and opens a pull request. When it is merged,
`.github/workflows/release.yml`:

1. sees that the version has no release yet,
2. runs all of CI again,
3. builds macOS (Apple and Intel in one app), Windows and Linux,
4. publishes the files with checksums, proof of where they were built, and notes made
   from the titles of merged pull requests.

People who already have the app see the new version within a day. The install commands
in the README always fetch the latest one.

## Checking a file

```sh
gh attestation verify not-a-mic-macos-universal.zip --repo bartolomeooo/not-a-mic
```

## Signatures

The macOS app is signed without an Apple developer account. Because of that, macOS
asks for the recording permission again after each update. An Apple Developer ID would
fix this and the warning for files downloaded with a browser. A Windows certificate
would do the same for SmartScreen.
