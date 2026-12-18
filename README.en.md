<p align="center">
  <img src="assets/vrc-icon.png" alt="VRC Logo" width="110" height="110" />
</p>

<h1 align="center">VRC — VALORANT Rank Companion</h1>

<p align="center">
  <a href="README.md">繁體中文</a> | <a href="README.en.md">English</a>
</p>

<p align="center">
  A lightweight, native desktop companion for VALORANT match stats, skins, and account switching.
</p>

---

## Features

- **Live Match Tracker**: Automatically detects lobby, agent select, and in-game states, showing ranks, RR, peak rank, win rate, K/D, and headshot %.
- **Weapon Skin Preview**: Displays weapon skin icons directly in the scoreboard, with a full loadout drawer on click.
- **Overlay Mode**: Compact always-on-top overlay with opacity control and click-through support.
- **Account Manager**: Locally encrypted multi-account storage, quick switching, one-click credential sharing, and clipboard auto-fill prompt.
- **Auto Updater**: Checks for new GitHub releases on startup and updates with one click.

---

## Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Alt + Shift + V` | Show / Hide window (or exit click-through mode) |
| `F5` | Manual refresh |

---

## Download & Build

1. Download the latest `vrc.exe` from [Releases](https://github.com/Ten1613/VALORANT-Rank-Companion/releases).
2. Run `vrc.exe`.

### Build from Source (Windows)

Requires [Rust](https://rustup.rs/):

```powershell
cargo build --release
```

The binary will be built at `target\release\vrc.exe`.

---

## License & Acknowledgements

- Based on [zayKenyon/VALORANT-rank-yoinker](https://github.com/zayKenyon/VALORANT-rank-yoinker), rebuilt as a native Rust desktop app.
- Licensed under the **ISC License** — see [LICENSE](LICENSE) for details.

---

## Disclaimer

THIS PROJECT IS NOT ASSOCIATED OR ENDORSED BY RIOT GAMES. Riot Games, and all associated properties are trademarks or registered trademarks of Riot Games, Inc.

Whilst effort has been made to abide by Riot's API rules; you acknowledge that use of this software is done so at your own risk.
