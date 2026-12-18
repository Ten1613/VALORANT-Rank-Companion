# vRY Desktop — Pure Rust Native Dark Translucent HUD (`eframe` / `egui`)

## Architecture
- **100% Pure Rust**: `eframe 0.30` (`glow` GPU renderer) + `egui 0.30` + `tokio` + `reqwest` + `global-hotkey`.
- Zero Node.js, zero npm, zero HTML/JS/CSS, zero WebView2.
- CJK typography loads `C:\Windows\Fonts\msjh.ttc` (fallback `msyh.ttc`), Korean `malgun.ttf`/`malgunbd.ttf`, Japanese `YuGothM.ttc`, and `seguisym.ttf` into `egui::FontDefinitions`.

## Visual system
- The shell uses graphite `#151517` and the panels use `#222226`. The display menu adjusts opacity from 45% to 96%.
- Primary text uses `#F2F0F3` and secondary text uses `#C5C2D0`. Muted text uses `#A7A5AE`.
- Lavender `#A9B9FC` and rose `#EFADB3` identify the teams. A lavender edge marks the local player and an underline marks the active tab.

## Window modes
- **Dashboard** opens at 1220 × 780 and supports a minimum of 760 × 480. Compact rows fit a full 5v5 at both sizes. Drag a window edge or the bottom-right grip to resize. Detailed rows add skin rarity and allow scrolling. The shared table shows current RR with the previous competitive match change underneath, alongside the peak rank and its act when available. Account level stays in the player tooltip. Select a player for the loadout drawer and press Esc to close it.
- **Overlay** opens at 460 × 580 and can shrink to 380 × 360 with scrolling. Click a row to show its tracked skin and weapon list. The gear menu adjusts opacity and overlay font size. Pinning only affects the overlay.
- **Keyboard** uses F5 to refresh and Alt+Shift+V to show or hide the app. During mouse passthrough the first Alt+Shift+V restores interaction. Passthrough requires a registered hotkey and resets on restart.
- **Preferences** persist in `desktop_hud` within the existing JSON settings. `detailed_rows` selects density and `overlay_font_adjust` offsets the default 12-point font by −1 to +3.
- **Preview** uses a separate in-memory demo account list. Run `cargo run --release -- --demo` or open the gear menu. Use `--overlay` for the overlay or `--tab accounts` for the account gallery.

## Account Vault & Auto-Login
- Credentials and per-account `RiotGamesPrivateSettings.yaml` session snapshots are encrypted locally with Windows DPAPI (`CryptProtectData` / `CryptUnprotectData`) under `%LOCALAPPDATA%\vry-desktop\`.
- Switching launches `RiotClientServices.exe` via session-first restore or Win32 Unicode `SendInput` autofill fallback with optional 2FA pause/resume.
- The gallery can filter and sort accounts by alias or recent use. The optional `lastUsedAt` timestamp records when the app detects an active account. Missing timestamps remain unknown.
- Both removal actions require confirmation with the account name. Cancel or press Esc to keep the account. Confirming removes the local record and its saved session.
