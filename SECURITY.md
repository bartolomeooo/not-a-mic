# Security

Please report security problems privately, through
[GitHub's private reporting](https://github.com/bartolomeooo/not-a-mic/security/advisories/new),
not in a public issue. Only the latest version gets fixes.

What matters most here:

- The app records microphones and the sound of other apps. That sound must never
  leave the computer.
- The macOS driver is installed with administrator rights.
- The updater downloads and replaces the app. It only accepts files from this
  repository's releases, over HTTPS, whose SHA-256 checksum matches the one GitHub
  reports.
