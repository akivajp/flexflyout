# Changelog

All notable changes to FlexFlyout are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/) (before 1.0, minor versions may
include breaking changes).

## [Unreleased]

## [0.14.1] - 2026-12-27

### Fixed
- The settings file is no longer cut short, and its settings lost, when the
  flyout and the settings window save at the same moment.
- Linux: dragging the position bar to its very end is no longer ignored with
  some tracks.
- A title with a line break in it shows as one line also while it scrolls.
- Opening the settings window no longer changes values that were set by hand
  in the file beyond what the window offers, or between its steps (a scale of
  1.33 became 1.35, a display time over ten minutes was cut to that).
- The settings window takes in a change made elsewhere at the same time (the
  flyout dragged, say), and reads a file again that another program held for a
  moment.
- Linux (KDE Plasma): with the chosen monitor unplugged, the flyout shows on
  the primary one, as on Windows.
- Linux: **Start at login** works for a program or settings file whose path
  has a `$`, `"`, `\` or backtick in it.
- Linux: the cover art changes with the track also with players that write it
  to the same file every time, and shows once a file named early is there.
- Linux: a title with a `&` or a `<` in it shows as it is in the tray icon's
  tooltip (Plasma took `<b>` for formatting; Xfce and Waybar showed no
  tooltip).
- Linux: a player that does not tell its name yet as it starts is asked again,
  instead of being listed by its ID for as long as it runs.
- The player chosen on the flyout and the place it was dragged to are saved
  also when another program (a virus scanner, a sync tool) holds the settings
  file at that moment: writing it is tried again for up to a minute.
- A power cut right after a change of the settings no longer risks an empty
  settings file: it is on the disk before it replaces the old one. The
  settings window does not wait for that.

## [0.14.0] - 2026-12-24

### Added
- Titles and artists too long for the panel scroll while the mouse pointer
  is on it.
- `extra_width` (Appearance → Extra width) widens the flyout and the small
  panel of a new track.
- Screen readers can read the settings window, and on Windows the flyout
  too, with a name for every control.
- Linux: the flyout's controls take touches.

### Changed
- The settings window picks the position on a small picture of the screen.
- Previous, play and next are grayed out when the player does not accept
  them (a video without a next one, say).
- Windows: FlexFlyout draws with DirectX 12 on the power-saving GPU
  (`WGPU_BACKEND` and `WGPU_POWER_PREF` override that).
- The log no longer contains the title of the window in front.

### Fixed
- FlexFlyout starts itself again when the graphics device is lost (a
  driver update, say) or, on Linux, when the compositor crashed and is
  back, instead of ending.
- A track no longer shows as new again when its player told nothing for a
  moment.
- A number out of range in the settings file is corrected, instead of the
  whole file being ignored; a file that cannot be read for a moment is
  read again.
- Windows: a pinned flyout keeps its place and gets the right size when
  the monitor's scaling changes.
- Windows: the volume is followed again once an output device is back, the
  keys and the players also after Windows dropped them, and a player that
  does not answer no longer holds up the others.
- Linux: the flyout no longer draws all the time while it is shown, only
  when something on it changes.
- Linux, where OpenGL draws the flyout (no Vulkan): unplugging the screen
  it was on no longer freezes FlexFlyout.
- Linux: a dragged flyout stays in place when the mouse is disconnected.
- Linux: sharp text at fractional scales (125%, 150%).
- Linux: a video in a browser with Plasma Browser Integration shows once
  instead of twice, and playerctld is no longer taken for a player.
- Linux: cover art that could not be downloaded is tried again.
- Linux: the wheel over the volume bar steps down from above 100% instead
  of jumping to 100%.
- Linux: a dragged flyout stays where it is dropped also when the saved
  offsets are larger than the screen.
- Linux: "Start at login" in the tray menu shows the current state.

## [0.13.0] - 2026-12-23

### Added
- The settings window can undo "Restore the defaults", and says so when the
  settings or the start at login cannot be saved.
- The position bar follows the playback speed (a video at 2x, say).
- Volumes above 100% (Linux) show as such.
- Linux: the mouse pointer over the flyout takes the shape of what is
  under it, on compositors with cursor-shape.

### Changed
- The settings window is tidier: aligned columns, clearer headings and
  labels, the opacity under Appearance, and a height that fits small
  screens. Many of its texts are clearer, the Japanese ones above all.
- Moving the volume bar, or the wheel over it, unmutes.
- Choosing another player no longer shows the flyout as a preview.

### Fixed
- The buttons and the volume row line up with the flyout's right edge, and
  the times of tracks of an hour or more no longer run into the bar.
- A paused track of another player no longer shows as a new track when the
  player that was playing quits.
- The settings window no longer loses a change made just before closing it,
  replaces a settings file that is a symbolic link, or drops keys of inline
  tables.
- A dragged flyout comes back on screen when its monitor goes away.
- Windows: FlexFlyout started from a terminal keeps running when the
  terminal closes, and says what is wrong with a wrong option.
- Windows: the volume and the players are followed again after an error.
- Windows: a hidden volume indicator comes back at sign-out too.
- Linux: a player that does not answer no longer holds up the others.
- Linux: Plasma's volume popup, when hidden, comes back when the compositor
  goes away, and one the user had turned off stays off.

## [0.12.1] - 2026-12-20

### Added
- Debian packages for Linux (`flexflyout_<version>-1_amd64.deb` and
  `_arm64.deb`) in the releases, with the menu entry and the icon.

## [0.12.0] - 2026-11-23

### Added
- On KDE Plasma, the theme that follows the system ("Same as the system")
  now takes the color scheme's own colors (from `kdeglobals`), so the flyout
  matches Plasma's popups, and follows a change of the color scheme at once.
- `appearance.accent = "system"` (the settings window's "The system's"
  check box): the accent color of Windows (in the shade Windows' own flyouts
  use on a dark or light panel) or of the Linux desktop.

### Fixed
- The settings window showed a generic "W" icon on Wayland desktops such as
  KDE Plasma; it now shows FlexFlyout's icon.

## [0.11.0] - 2026-11-13

### Added
- ARM64 builds: Windows on Arm (the zip, and a native package on the
  Microsoft Store) and Linux (`aarch64-unknown-linux-gnu`). The CI builds
  them on ARM64 machines and starts the demo there; they have not been
  tried on real ARM64 hardware yet.

## [0.10.0] - 2026-11-10

### Added
- FlexFlyout is on the Microsoft Store
  (https://apps.microsoft.com/detail/9p6kdqx7jzs4), from an MSIX package
  that the release workflow builds (`packaging/msix/`). Installed from
  it, FlexFlyout keeps its settings and logs in the package's folder,
  starts with Windows through the package's startup task, and leaves new
  versions to the Store.
- Starting FlexFlyout shows the flyout once (it lives in the tray, so
  starting it otherwise seemed to do nothing), also at sign-in; the very
  first start opens the settings window too. Starting it again while it
  runs still opens the settings window only.

## [0.9.0] - 2026-11-09

### Added
- The settings window has − and + buttons next to its numbers (the
  offsets, the size, the opacity, the corners and the times), for fine
  adjustments without typing; held, they keep going.

## [0.8.0] - 2026-11-08

### Added
- Choose the player to follow (`general.player`): from the new player
  button on the flyout, which lists "Auto" and the players there are, or
  in the settings window. With one chosen, the flyout shows and controls
  that player only, and only its new tracks show.
- A new track shows a small panel with its cover art, title and artist
  (`[new_track]`); a click on it opens the whole flyout. The panel can
  have a place, a size and a display time of its own, or a new track can
  show the whole flyout, or nothing.

### Changed
- Starting or pausing playback no longer shows the flyout by default
  (`general.show_on_play_pause = false`; a settings file that says `true`
  keeps it). The media keys still show it.

## [0.7.0] - 2026-11-08

### Added
- Titles in scripts the flyout's own fonts lack (Korean, Chinese, Thai…)
  show in the system's fonts instead of as empty boxes.
- The mouse wheel over the volume bar changes the volume (2% a notch).
- The tray icon's tooltip shows the playing track.
- `appearance.theme = "system"` ("Same as the system" in the settings
  window) follows the system's light or dark mode, also when it changes.
- `general.show_over_fullscreen` (on by default): turned off, the flyout
  no longer comes up by itself over a full-screen game or video on its
  monitor.
- KDE Plasma: the volume and media keys show the flyout, also at 0% and
  100% volume.

### Changed
- The previous run's log is kept as `flexflyout-previous.log`. A log that
  cannot be written no longer stops FlexFlyout from starting.
- Linux: when FlexFlyout cannot start (GNOME, X11), it says why in a
  notification.

### Fixed
- Starting FlexFlyout again while it runs opens the settings window
  instead of starting a second copy.
- The tray icon no longer goes missing when FlexFlyout starts before the
  taskbar or the panel (at login).
- KDE Plasma: `monitor = "primary"` (the default) now uses Plasma's
  primary screen; it used the screen under the mouse pointer.
- Linux: the volume is followed again after PipeWire or PulseAudio
  restarts.
- Linux: the volume bar keeps the balance between left and right.
- Linux: cover art from the web (Spotify) no longer delays the flyout of
  a new track.
- Linux: Plasma's volume popup, when hidden, comes back also when
  FlexFlyout is ended by a signal (at logout, `kill`, Ctrl+C).
- Windows: a track that Media Player is still setting up no longer shows
  as "nothing playing" first.
- The update check tries again within an hour when it gets no answer.

## [0.6.0] - 2026-11-05

### Added
- Appearance settings (`[appearance]`, and a new section in the settings
  window): a dark or light theme, the accent color of the bars and of the
  buttons that are on, the roundness of the corners (0 for square), and
  whether to show the cover art, the position bar, the shuffle and repeat
  buttons and the volume. The flyout gets smaller without them.
- Update check: once a day FlexFlyout asks GitHub for the latest release,
  and when a newer one is out, offers its page at the top of the tray menu
  and says so once with a notification (on Windows, clicking it opens the
  page). Nothing is downloaded or installed. `general.check_updates =
  false` (or the setting in the window) turns it off.

## [0.5.0] - 2026-11-05

### Added
- A settings button (a gear) at the right end of the flyout's volume row
  opens the settings window, as Settings… in the tray menu does.

## [0.4.0] - 2026-11-05

### Added
- KDE Plasma: the `native_osd` setting now applies to Plasma's own volume
  popup. "avoid" (the default) keeps the flyout clear of where KWin puts
  it (centered, two thirds down the screen); "hide" turns plasma-pa's
  volume and mute popups off while FlexFlyout runs (brightness and the
  others stay) and puts them back as they were when it quits, or at its
  next start if it was killed. The settings window shows the option on
  KDE Plasma.

## [0.3.2] - 2026-11-02

### Fixed
- Linux: the centered anchors (top, left, center, right, bottom) put the
  flyout in the wrong place on KDE Plasma, with its controls on top of
  each other. The flyout was anchored to both edges of a centered axis,
  which KWin sized differently; it is now placed from the start edge,
  centered on the output by its size.

## [0.3.1] - 2026-11-02

### Fixed
- Linux: changing the size, or an anchor other than the top right (on KDE
  Plasma), ended FlexFlyout as soon as the flyout showed. A frame was
  drawn at the size asked for while the surface still had the size the
  compositor had given it; the frames now follow the compositor's size,
  and a graphics error loses a frame (logged) instead of ending the app.

## [0.3.0] - 2026-11-02

### Added
- Linux: FlexFlyout runs on Wayland desktops with layer-shell — KDE
  Plasma, sway, Hyprland and other wlroots ones (not GNOME, not X11). It
  follows MPRIS players and the PipeWire or PulseAudio volume, with the
  same flyout, controls, pinning and dragging, tray menu (StatusNotifier-
  Item), settings window and "Start at login" (an XDG autostart entry).
  Cover art comes from files, data: URLs, or the web address a player
  gives (Spotify) — the only network access.
- Linux release archive (`x86_64-unknown-linux-gnu`, glibc 2.35 or newer)
  with a desktop entry and the icon, and a PKGBUILD for Arch Linux and
  derivatives.
- The settings window shows the version, with links to the website and to
  supporting the development.

### Changed
- The playback buttons are grayed out while no player is there.
- egui's bundled fonts are no longer built in (their licence is not an OSI
  one): on Windows the flyout uses the Windows fonts (Segoe UI and Yu
  Gothic, or Arial and Meiryo where they are missing), as before, and on
  Linux the desktop's (through fontconfig). The executable is about
  0.8 MB smaller.

## [0.2.0] - 2026-11-02

### Added
- The flyout slides in from the nearest edge of the screen while it fades
  in, and back out while it fades out. `timing.animation = "fade"` (or
  "Fade only" in the settings window) keeps it in place.

## [0.1.0] - 2026-11-02

The first release, for Windows 11.

### Added
- A flyout with the current track (cover art, title, artist), its position,
  the playback controls (previous, play / pause, next, shuffle, repeat) and
  the volume, shown when the volume changes, a volume or media key is
  pressed, a new track starts, or playback starts or pauses. Works with any
  player that shows up in the Windows media controls (SMTC), such as
  Spotify, browsers and Media Player.
- Click or drag the position bar to seek, and the volume bar to set the
  volume; a mute button.
- Pin the flyout to keep it on screen, and drag it anywhere while pinned
  (optionally as its new place); close it at once with the close button.
  It also stays while the mouse pointer is on it.
- Placement: the primary monitor, the one with the mouse pointer, or a
  numbered one; nine anchor points with offsets; size, display time, fades
  and background opacity.
- The Windows volume indicator: stay clear of it (the default), hide it, or
  ignore it.
- A settings window (`flexflyout --settings`, or Settings… in the tray
  menu). The settings are kept in `%APPDATA%\flexflyout\config.toml`, which
  can also be edited by hand and is applied within a second of saving.
- A tray icon: show the flyout, open the settings, start with Windows, quit.
- English and Japanese.
- `flexflyout --demo` shows sample tracks.

[Unreleased]: https://github.com/akivajp/flexflyout/compare/v0.14.1...HEAD
[0.14.1]: https://github.com/akivajp/flexflyout/compare/v0.14.0...v0.14.1
[0.14.0]: https://github.com/akivajp/flexflyout/compare/v0.13.0...v0.14.0
[0.13.0]: https://github.com/akivajp/flexflyout/compare/v0.12.1...v0.13.0
[0.12.1]: https://github.com/akivajp/flexflyout/compare/v0.12.0...v0.12.1
[0.12.0]: https://github.com/akivajp/flexflyout/compare/v0.11.0...v0.12.0
[0.11.0]: https://github.com/akivajp/flexflyout/compare/v0.10.0...v0.11.0
[0.10.0]: https://github.com/akivajp/flexflyout/compare/v0.9.0...v0.10.0
[0.9.0]: https://github.com/akivajp/flexflyout/compare/v0.8.0...v0.9.0
[0.8.0]: https://github.com/akivajp/flexflyout/compare/v0.7.0...v0.8.0
[0.7.0]: https://github.com/akivajp/flexflyout/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/akivajp/flexflyout/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/akivajp/flexflyout/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/akivajp/flexflyout/compare/v0.3.2...v0.4.0
[0.3.2]: https://github.com/akivajp/flexflyout/compare/v0.3.1...v0.3.2
[0.3.1]: https://github.com/akivajp/flexflyout/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/akivajp/flexflyout/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/akivajp/flexflyout/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/akivajp/flexflyout/releases/tag/v0.1.0
