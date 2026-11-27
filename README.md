> [!CAUTION]
> The only official place to download Nebula is the [Releases page][releases] of this repository. Copies hosted anywhere else may be modified, and no genuine build will ever ask for your password or `.ROBLOSECURITY` cookie outside the Accounts page.

<div align="center">

![Nebula][banner-light]
![Nebula][banner-dark]

[![License][badge-license]][license]
[![Builds][badge-build]][actions]
[![Downloads][badge-downloads]][releases]
[![Latest release][badge-release]][release-latest]
[![Stars][badge-stars]][stargazers]

</div>

**Nebula** is a fast, native Roblox launcher written in Rust. It installs and updates the Roblox client straight from Roblox's own servers, then layers your settings on top: FastFlags, an FPS unlocker, custom crosshairs and cursors, fonts, multiple accounts, multiple clients, Discord Rich Presence, and crash-safe rollback when something goes wrong.

Found a bug or have an idea? [Open an issue][issues].

> [!NOTE]
> Nebula runs on **Windows 10 and 11** (64-bit). Roblox itself only ships a Windows desktop client, so other platforms are not supported.

## Features

- **Performance and networking**
  - FastFlag manager with a searchable catalog. Every flag shows whether Roblox's [local allowlist][allowlist] honors it, so you never chase settings the client ignores.
  - Rendering API (Direct3D 11, Vulkan, OpenGL), anti-aliasing, texture quality, level-of-detail and grass distance, voxel lighting and sky toggles.
  - FPS unlocker with presets matched to your monitor's refresh rate. It turns off cleanly and puts back your original cap.
  - Hardware tuning: CPU priority, a logical-processor limit (affinity), engine thread and dynamic-resolution budgets.
  - Server browser with a matchmaker that ranks servers by ping, server FPS and lobby fill, then joins the best one in one click.
- **Look and feel**
  - Crosshair designer with a live preview (cross, dot, circle, T-shape, outline, any color).
  - Custom mouse cursors, either designed in the app or loaded from any image.
  - Swap the in-game font for any `.ttf` or `.otf` file.
  - Dark and light themes, six accent colors, a dynamic accent sampled from your wallpaper, and per-monitor DPI scaling.
  - Graphics extension packs such as ReShade and RiShade, toggled per profile.
- **Accounts and utilities**
  - Multi-account switcher. Sessions are encrypted with Windows DPAPI and never leave your PC except to talk to roblox.com.
  - Run several Roblox clients at once.
  - Session profiles: each one has its own flags, performance and customization. Switch with <kbd>Ctrl</kbd>+<kbd>1</kbd>–<kbd>9</kbd> and launch with <kbd>Ctrl</kbd>+<kbd>Enter</kbd>.
  - Discord Rich Presence with the game, server region and a "Join server" button.
  - Play-time history: daily chart, streaks and your most played experiences.
- **Maintenance**
  - Cache cleaner, one-click client repair (checksum-verified reinstall), and restore-original-files.
  - Crash-safe boot: if Roblox closes right after starting, Nebula restores the last configuration that launched successfully.
  - Configuration snapshots you can roll back to at any time.
  - Update channels for the launcher: **Stable**, **Preview** and **Nightly**.

## Installation

1. Download `nebula.exe` from the [latest release][release-latest].
2. Put it in a folder of your choice and run it. No installer is needed.
3. Press **Play**. On first launch Nebula downloads the Roblox client into `%LOCALAPPDATA%\Nebula\Versions`.
4. Optional: in **Settings**, turn on *Open Roblox links with Nebula* so the Play buttons on roblox.com go through Nebula too.

To uninstall, turn that setting off again (it restores Roblox's own handler), then delete `nebula.exe` and `%LOCALAPPDATA%\Nebula`.

### Building from source

```bash
cargo build --release
```

The binary is written to `target/release/nebula.exe`. Building needs a recent stable Rust toolchain.

## FAQ

**Will this get me banned?**
Nebula only does what the official client allows: it writes the client's documented settings files, places files in the client folder, and starts the unmodified Roblox executable. It never injects into the game. Graphics extensions are the exception to be careful with: Roblox only accepts extensions it trusts, such as official signed ReShade builds.

**Why are some FastFlags marked "Ignored by Roblox"?**
Since September 2025, Roblox only applies locally overridden flags that are on its allowlist. Nebula still writes the others (they can matter on other channels) but labels them honestly.

**Where is my data stored?**
Everything lives in `%LOCALAPPDATA%\Nebula`: settings, profiles, encrypted accounts, play history, snapshots and logs.

**Roblox won't start after I changed something.**
If automatic rollback is on, Nebula has already restored your last working configuration. Otherwise go to **Maintenance → Crash-safe boot** and restore a snapshot, or use **Repair install**.

## Special thanks

- The open-source Roblox launcher community, whose bootstrapper research documented the client's package layout.
- [Phosphor Icons][phosphor], and the [Russo One][russo] and [Chakra Petch][chakra] typefaces (SIL Open Font License).
- Everyone who reports bugs and suggests features.

<div align="center">

![Nebula home screen][showcase-home]

</div>

## License

Nebula is released under the [MIT License][license]. Nebula is an independent project and is not affiliated with or endorsed by Roblox Corporation. Roblox is a trademark of Roblox Corporation.

[banner-light]: docs/banner-light.png#gh-light-mode-only
[banner-dark]: docs/banner-dark.png#gh-dark-mode-only
[showcase-home]: docs/showcase-home.png

[badge-license]: https://img.shields.io/github/license/KCarnage1/nebula-launcher?style=flat-square
[badge-build]: https://img.shields.io/github/actions/workflow/status/KCarnage1/nebula-launcher/ci-release.yml?branch=main&style=flat-square&label=builds
[badge-downloads]: https://img.shields.io/github/downloads/KCarnage1/nebula-launcher/total?style=flat-square&color=7c3aed
[badge-release]: https://img.shields.io/github/v/release/KCarnage1/nebula-launcher?style=flat-square&color=f43f5e
[badge-stars]: https://img.shields.io/github/stars/KCarnage1/nebula-launcher?style=flat-square&color=dd9900

[license]: LICENSE
[actions]: https://github.com/KCarnage1/nebula-launcher/actions
[releases]: https://github.com/KCarnage1/nebula-launcher/releases
[release-latest]: https://github.com/KCarnage1/nebula-launcher/releases/latest
[stargazers]: https://github.com/KCarnage1/nebula-launcher/stargazers
[issues]: https://github.com/KCarnage1/nebula-launcher/issues
[allowlist]: https://devforum.roblox.com/t/allowlist-for-local-client-configuration-via-fast-flags/3966569
[phosphor]: https://phosphoricons.com
[russo]: https://fonts.google.com/specimen/Russo+One
[chakra]: https://fonts.google.com/specimen/Chakra+Petch
