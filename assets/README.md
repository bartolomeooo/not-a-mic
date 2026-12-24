# Assets

| File | Use |
|------|-----|
| `logo.svg` | The logo. Edit this one, then export the images below |
| `icon.png` | macOS app icon: 1024 px, with the logo at 824 px in the middle of a transparent canvas |
| `window-icon.png` | Window icon on Windows and Linux: 256 px, edge to edge |
| `ghost.png`, `ghost-muted.png` | The ghost alone, 128 px, for the main button. When muted, its mouth is a flat line |
| `Inter-*.ttf` | The interface font, under the [SIL Open Font License](Inter-LICENSE.txt) |

`scripts/bundle-macos.sh` turns `icon.png` into the `.icns` file.

## Colors

| Color | Value | Use |
|-------|-------|-----|
| Honey | `#F2B544` | The lead color. In the app, only for things that are on: the live microphone, the waveform, Solo and Mono |
| Cream | `#FBF6EC` | The ghost |
| Ink | `#201F1D` | The face, and text on honey |

Everything else in the app stays a warm neutral gray, except errors and mute,
which are brick red. The app's colors live in `src/ui/theme.rs`.
