# FlexFlyout

<img src="crates/flexflyout/assets/flexflyout.svg" alt="FlexFlyout icon" width="96" align="right">

[![CI](https://github.com/akivajp/flexflyout/actions/workflows/ci.yml/badge.svg)](https://github.com/akivajp/flexflyout/actions/workflows/ci.yml) [![Release](https://img.shields.io/github/v/release/akivajp/flexflyout)](https://github.com/akivajp/flexflyout/releases/latest)

[日本語](README.ja.md)

> **Early development.** Works on Windows 11 and KDE Plasma (Wayland); GNOME is planned.

A media flyout for Windows and Linux: when you change the volume or press a media key, it shows what is playing in a corner of the screen. Its place, size and look are yours to adjust.

- The flyout shows the cover art, title and artist, a seek bar, the playback controls (with shuffle and repeat) and the volume, and fades away after a few seconds.
- A new track shows a small panel with just its cover art, title and artist; click it for the whole flyout.
- Click or drag the bars to seek or set the volume, or turn the mouse wheel over the volume bar.
- Titles too long for the panel scroll while the mouse pointer is on it.
- Pin the flyout to keep it on screen, and drag it wherever you like — optionally as its new usual place.

<p align="center"><img src="docs/images/demo-en.gif" alt="The flyout in action: it slides in as the volume goes up, the mouse wheel over the volume bar raises it further, the player button lists Auto, mpv and Radio and mpv is chosen; then a new track shows the small panel, and a click on it opens the whole flyout" width="460"></p>

Screen sizes and monitor setups differ from desk to desk, so you can adjust:

- **Size** — scale the whole flyout
- **Position** — nine anchor points plus pixel offsets
- **Monitor** — the primary one, the one under the cursor, or a specific one
- **Display time** and **opacity**
- **Look** — dark or light colors (or the system's: its light or dark mode, and on KDE Plasma the color scheme's own colors), the accent color (or the system's), the roundness of the corners, the width (more room for long titles), and which parts to show (cover art, position bar, shuffle and repeat, volume) for a smaller flyout
- **The system's own volume indicator** (Windows, KDE Plasma) — keep it and place the flyout clear of it, or hide it
- **Full-screen apps** — show the flyout over a full-screen game or video, or keep it off the monitor that has one
- **Player** — follow whichever player plays, or only the one you choose (Spotify, say), from the flyout's player button or the settings
- **New tracks** — a small panel (with its own place, size and display time, or the flyout's), the whole flyout, or nothing

<p align="center"><img src="docs/images/settings-en.png" alt="The settings window, and the flyout showing the changes" width="640"></p>

<sub>Screenshots and the animation taken on Linux with sample tracks; the flyout looks the same on Windows 11.</sub>

## Platforms

| Platform | Status |
|---|---|
| Windows 11 | Available (x86_64 and ARM64) |
| Linux — KDE Plasma (Wayland) | Available (x86_64 and ARM64); also sway, Hyprland and other compositors with layer-shell |
| Linux — GNOME (Wayland) | Planned, as a small GNOME Shell extension that draws what FlexFlyout sends |
| macOS | Maybe later |

The CI builds the ARM64 versions on ARM64 machines and checks that the demo starts and draws. They have not been tried on an ARM64 PC yet: reports are welcome.

## Installation (Windows 11)

From the [Microsoft Store](https://apps.microsoft.com/detail/9p6kdqx7jzs4): signed, no SmartScreen warning, and the Store keeps it up to date. Installed from the Store, FlexFlyout keeps its settings and log in its own folder (`%LOCALAPPDATA%\Packages\C2B504BA.FlexFlyout_1raghr5p0ryyw\LocalState`), which uninstalling removes.

The Store version also installs from the command line with winget:

```powershell
winget install flexflyout
```

Or with [Scoop](https://scoop.sh), from the [akivajp bucket](https://github.com/akivajp/scoop-bucket), which also adds FlexFlyout to the Start menu (`scoop update flexflyout` updates it; quit FlexFlyout from its tray icon first):

```powershell
scoop bucket add akivajp https://github.com/akivajp/scoop-bucket
scoop install akivajp/flexflyout
```

If you installed it from the manifest URL before, switch to the bucket as its README explains, so that updates keep coming.

Or download `flexflyout-<version>-x86_64-pc-windows-msvc.zip` (`aarch64-pc-windows-msvc` for Windows on Arm) from the [Releases](https://github.com/akivajp/flexflyout/releases) page, extract it anywhere and run `flexflyout.exe` (`SHA256SUMS` lists the checksum). The release is not code-signed yet, so Windows SmartScreen may warn the first time: choose **More info** → **Run anyway**.

FlexFlyout runs in the notification area (the tray); its icon's tooltip shows the track that plays. Its menu shows the flyout, opens the settings window, turns **Start with Windows** on or off, and quits. Starting FlexFlyout shows the flyout once, and the very first start opens the settings window too; starting it again while it runs opens the settings window. The settings are saved in `%APPDATA%\flexflyout\config.toml`, which can also be edited by hand (it is applied within a second of saving). `flexflyout --help` lists the command-line options; `flexflyout --demo` shows sample tracks.

### Uninstall

1. Turn **Start with Windows** off in the tray menu and quit FlexFlyout (Scoop turns it off for you).
2. Remove it: uninstall it like any app from the Store (or `winget uninstall flexflyout`), `scoop uninstall flexflyout`, or delete the folder you extracted the zip to.
3. Delete the settings and the log, if you like: `%APPDATA%\flexflyout` and `%LOCALAPPDATA%\flexflyout`.

If you hid the Windows volume indicator, it comes back when FlexFlyout quits.

## Installation (Linux)

FlexFlyout runs on Wayland desktops whose compositor offers layer-shell — KDE Plasma, sway, Hyprland and other wlroots ones (not GNOME, and not X11). It follows any player with MPRIS (Spotify, browsers, VLC, mpv with mpv-mpris, Elisa…) and the volume through PipeWire or PulseAudio. The volume keys show it through the volume change they cause; on KDE Plasma, where they are Plasma's shortcuts, the volume and media keys show it themselves, also at 0% and 100%.

On Arch Linux and derivatives (CachyOS, EndeavourOS, Manjaro), [`packaging/aur/flexflyout-bin/PKGBUILD`](packaging/aur/flexflyout-bin/PKGBUILD) installs the release binary with a menu entry:

```sh
git clone https://github.com/akivajp/flexflyout.git
cd flexflyout/packaging/aur/flexflyout-bin && makepkg -si
```

On Debian, Ubuntu and derivatives (Kubuntu, KDE neon…), download `flexflyout_<version>-1_amd64.deb` (`arm64` for ARM64) from the [Releases](https://github.com/akivajp/flexflyout/releases) page and install it with a menu entry:

```sh
sudo apt install ./flexflyout_*_amd64.deb
```

Elsewhere (glibc 2.35 or newer), download `flexflyout-<version>-x86_64-unknown-linux-gnu.tar.gz` (`aarch64-unknown-linux-gnu` for ARM64) from the [Releases](https://github.com/akivajp/flexflyout/releases) page and put `flexflyout` on your `PATH`; `flexflyout.desktop` and `flexflyout.png` go to `~/.local/share/applications` and `~/.local/share/icons/hicolor/256x256/apps` for a menu entry.

Start it from the menu or with `flexflyout`; starting it again while it runs opens the settings window. The tray icon (on KDE Plasma) has the same menu and tooltip as on Windows, with **Start at login** instead. The settings are in `~/.config/flexflyout/config.toml` and the log in `~/.local/state/flexflyout/`. As on Windows, FlexFlyout stays clear of KDE Plasma's own volume popup, or hides it (the volume popup only; Plasma's brightness and other popups stay) while it runs.

To remove it: turn **Start at login** off (or delete `~/.config/autostart/flexflyout.desktop`), uninstall the package (`sudo pacman -R flexflyout-bin`, `sudo apt remove flexflyout`) or delete the files, and delete `~/.config/flexflyout` and `~/.local/state/flexflyout` if you like.

## How it works

- **Now playing and playback controls**: the System Media Transport Controls (SMTC) on Windows, MPRIS on Linux
- **Volume**: Core Audio on Windows, PipeWire / PulseAudio on Linux
- **UI**: Rust and [egui](https://github.com/emilk/egui), with the system's fonts: titles in any script it has fonts for (Korean, Chinese, Thai…) show in them
- **Languages**: English and Japanese; the texts are in [Fluent](https://projectfluent.org) files, so more can be added

## Building from source

With [Rust](https://rustup.rs) (1.95 or newer; on Windows, with the Visual Studio C++ build tools it asks for):

```sh
git clone https://github.com/akivajp/flexflyout.git
cd flexflyout
cargo build --release
```

The program is `target/release/flexflyout` (`.exe` on Windows). On Linux it builds without any development packages. `flexflyout --demo` shows sample tracks, without a player.

## Reporting a problem

Please open an [issue](https://github.com/akivajp/flexflyout/issues) with the version (at the bottom of the settings window), your system and what happened. The log helps: `%LOCALAPPDATA%\flexflyout\flexflyout.log` on Windows (in the `LocalState` folder above for the Store version), `~/.local/state/flexflyout/flexflyout.log` on Linux. It contains the titles and artists played, so remove what you would rather not share.

## Background

On Windows 10, the volume flyout also showed the current track with playback controls. Windows 11 dropped that part. The third-party replacements either stopped working on recent Windows 11 builds or give little control over size and placement, and none of them run on Linux desktops. FlexFlyout is a flyout you can size and place freely, on both.

## Code signing policy

Code signing of the Windows releases through the [SignPath Foundation](https://signpath.org) is planned; until it is in place, releases are unsigned. Once approved: free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org).

- **What is signed**: `flexflyout.exe` in the Windows release zip, built by GitHub Actions ([`release.yml`](.github/workflows/release.yml)) from the tagged source of this repository. Nothing built elsewhere is signed, and every signing request is approved by hand.
- **Team**: [Akiva Miura (@akivajp)](https://github.com/akivajp) is the author, reviewer and approver. Changes from others come as pull requests and are reviewed before they are merged.

### Privacy

FlexFlyout collects no telemetry. It reads what the media players report to the system (the track, its cover art and position) and the volume, and watches the volume and media keys only to know when to show the flyout — on Windows through a keyboard hook, on KDE Plasma through the announcements of those two kinds of Plasma's shortcuts (no other key is recorded or kept). Its settings and its log stay on your machine.

Network access:

- **The update check**: once a day, FlexFlyout asks GitHub (`api.github.com`) for the latest release, and says so in the tray menu and with a notification when a newer one is out. Nothing is downloaded or installed, and nothing about you is sent besides what any web request shows (your IP address and the app's version). Turn it off with `check_updates = false`, or "Check for new versions" in the settings window.
- **Cover art** (Linux): when a player gives its cover art as a web address (Spotify does), FlexFlyout downloads that image from that address.

Installed from the Microsoft Store, FlexFlyout does not check for updates (the Store brings them), so on Windows it makes no network connections at all.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.
