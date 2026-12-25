//! The settings file (TOML): what it contains, its defaults, and reading it.
//!
//! Every key is optional; a missing key takes its default, so an old file
//! keeps working when new keys arrive. Keys the program does not know (a typo
//! or a key from a newer version) are not an error but are reported, so that
//! the host can log them. Values out of their range are clamped, also with a
//! warning, so a bad number never stops the flyout.
//!
//! Settings changed in a window are written back with [`update_text`] and
//! [`Config::save`], which change only those values and keep the user's
//! comments and layout.

use std::fmt;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use serde::de::{self, Deserializer, Visitor};
use serde::{Deserialize, Serialize};

use crate::Timing;

/// The settings file written on the first start: the defaults, with a
/// comment for every key.
pub const DEFAULT_FILE: &str = include_str!("../default-config.toml");

/// Allowed range of [`Display::scale`].
pub const SCALE_RANGE: (f32, f32) = (0.25, 4.0);

/// Longest allowed duration of a fade (the hold has no upper limit).
pub const MAX_FADE_MS: u64 = 10_000;

/// Largest offset, in either direction: far beyond any desktop, and small
/// enough to calculate with.
const MAX_OFFSET: i64 = 100_000;

/// All settings.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Config {
    /// Settings that are not about the look.
    pub general: General,
    /// Where the flyout appears and how it looks.
    pub display: Display,
    /// How long the flyout stays and how it fades.
    pub timing: TimingConfig,
    /// The panel's colors, shape and parts.
    pub appearance: Appearance,
    /// What a new track shows.
    pub new_track: NewTrack,
}

/// What a new track shows: a small panel with its cover art, title and
/// artist, the whole flyout, or nothing. The small panel can have a place
/// and a size of its own.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct NewTrack {
    /// What shows.
    pub show: NewTrackShow,
    /// How long the small panel stays, in milliseconds (it fades like the
    /// flyout).
    pub hold_ms: u64,
    /// Whether the small panel goes where the flyout goes, at its size
    /// (the `[display]` settings), rather than by the settings below.
    pub same_place: bool,
    /// The small panel's own monitor, anchor, offsets and size, as in
    /// `[display]`.
    pub monitor: Monitor,
    pub anchor: Anchor,
    pub offset_x: i32,
    pub offset_y: i32,
    pub scale: f32,
}

impl Default for NewTrack {
    fn default() -> Self {
        let display = Display::default();
        Self {
            show: NewTrackShow::default(),
            hold_ms: 2500,
            same_place: true,
            monitor: display.monitor,
            anchor: display.anchor,
            offset_x: display.offset_x,
            offset_y: display.offset_y,
            scale: display.scale,
        }
    }
}

impl NewTrack {
    /// Where the small panel goes: the flyout's placement (`flyout`), or
    /// that with this section's own monitor, anchor, offsets and size.
    pub fn display(&self, flyout: &Display) -> Display {
        if self.same_place {
            return flyout.clone();
        }
        Display {
            monitor: self.monitor,
            anchor: self.anchor,
            offset_x: self.offset_x,
            offset_y: self.offset_y,
            scale: self.scale,
            ..flyout.clone()
        }
    }

    /// The durations of the small panel's appearance: the flyout's fades,
    /// with its own hold.
    pub fn timing(&self, flyout: &TimingConfig) -> Timing {
        Timing {
            hold: Duration::from_millis(self.hold_ms),
            ..flyout.timing()
        }
    }
}

/// What a new track shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum NewTrackShow {
    /// A small panel with the cover art, the title and the artist.
    #[default]
    Compact,
    /// The whole flyout.
    Flyout,
    /// Nothing (the volume, the keys and the tray icon still show the
    /// flyout).
    Nothing,
}

/// Largest corner radius, in points (the panel is 164 points tall at most).
pub const MAX_CORNER_RADIUS: u8 = 32;

/// Most the panels can be widened, in points.
pub const MAX_EXTRA_WIDTH: u16 = 300;

/// The panel's colors, shape and parts.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Appearance {
    /// Dark or light colors.
    pub theme: Theme,
    /// Color of the bars and of the buttons that are on, as `#rrggbb`, or
    /// [`SYSTEM_ACCENT`] for the desktop's accent color.
    pub accent: String,
    /// Roundness of the panel's corners, in points (0 = square).
    pub corner_radius: u8,
    /// Extra width of the panels, in points, for longer titles.
    pub extra_width: u16,
    /// Whether to show the cover art.
    pub show_cover_art: bool,
    /// Whether to show the position in the track (the seek bar).
    pub show_position: bool,
    /// Whether to show the shuffle and repeat buttons.
    pub show_shuffle_repeat: bool,
    /// Whether to show the volume bar and the mute button.
    pub show_volume: bool,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            theme: Theme::default(),
            accent: DEFAULT_ACCENT.to_owned(),
            corner_radius: 14,
            extra_width: 0,
            show_cover_art: true,
            show_position: true,
            show_shuffle_repeat: true,
            show_volume: true,
        }
    }
}

/// The default accent color.
pub const DEFAULT_ACCENT: &str = "#5aa0ff";

/// The accent setting that follows the desktop's accent color (where the
/// desktop tells it; elsewhere the default color is used).
pub const SYSTEM_ACCENT: &str = "system";

impl Appearance {
    /// The accent color's red, green and blue (the default one if the
    /// setting cannot be read, or follows the desktop).
    pub fn accent_rgb(&self) -> (u8, u8, u8) {
        parse_rgb(&self.accent)
            .or_else(|| parse_rgb(DEFAULT_ACCENT))
            .unwrap_or((90, 160, 255))
    }

    /// Whether the accent color is the desktop's.
    pub fn accent_follows_system(&self) -> bool {
        self.accent.trim().eq_ignore_ascii_case(SYSTEM_ACCENT)
    }

    /// The accent color to draw with on a `theme` panel (dark or light):
    /// the desktop's when the setting follows it and the desktop tells it,
    /// else [`Self::accent_rgb`].
    pub fn accent_with(&self, desktop: &DesktopColors, theme: Theme) -> (u8, u8, u8) {
        match desktop.accent_for(theme) {
            Some(accent) if self.accent_follows_system() => accent,
            _ => self.accent_rgb(),
        }
    }
}

/// A color's red, green and blue.
pub type Rgb = (u8, u8, u8);

/// Colors the desktop tells, for the theme and the accent that follow the
/// system (all `None` where it tells nothing).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DesktopColors {
    /// The windows' background (KDE's color scheme).
    pub background: Option<Rgb>,
    /// The windows' text (KDE's color scheme).
    pub text: Option<Rgb>,
    /// The accent color.
    pub accent: Option<Rgb>,
    /// The accent color for a light panel, where the desktop has a darker
    /// shade of its own for it (Windows); else [`Self::accent`] is used.
    pub accent_on_light: Option<Rgb>,
}

impl DesktopColors {
    /// The panel's background and text when the theme follows the
    /// desktop and it tells both.
    pub fn panel(&self) -> Option<(Rgb, Rgb)> {
        Some((self.background?, self.text?))
    }

    /// The accent color for a `theme` panel (dark or light).
    pub fn accent_for(&self, theme: Theme) -> Option<Rgb> {
        match theme {
            Theme::Light => self.accent_on_light.or(self.accent),
            Theme::Dark | Theme::System => self.accent,
        }
    }
}

/// Whether a color is light (its relative luminance is over half).
pub fn is_light((r, g, b): Rgb) -> bool {
    let luminance = 0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b);
    luminance > 127.5
}

/// Reads `#rrggbb` (the `#` may be left out).
pub fn parse_rgb(text: &str) -> Option<(u8, u8, u8)> {
    let hex = text.trim().trim_start_matches('#');
    if hex.len() != 6 || !hex.is_ascii() {
        return None;
    }
    let part = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some((part(0)?, part(2)?, part(4)?))
}

/// Dark or light colors.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Theme {
    /// Light text on a dark panel.
    #[default]
    Dark,
    /// Dark text on a light panel.
    Light,
    /// Dark or light as the system is set: Windows' mode, or the desktop's
    /// color scheme on Linux (on KDE Plasma, its very colors).
    System,
}

impl Theme {
    /// The colors to draw in: these, or for [`Theme::System`] the system's
    /// (`system`, dark unless it is light).
    pub fn resolved(self, system: Theme) -> Theme {
        match self {
            Self::System if system == Self::Light => Self::Light,
            Self::System => Self::Dark,
            theme => theme,
        }
    }
}

/// Settings that are not about the look.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct General {
    /// Language of the texts: `"auto"` (the system's) or a code such as
    /// `"en"` or `"ja"`.
    pub language: String,
    /// What to do with the operating system's own volume indicator.
    pub native_osd: NativeOsd,
    /// Whether the flyout also shows when the player starts or pauses
    /// (besides a new track, a volume change and the keys).
    pub show_on_play_pause: bool,
    /// The player to follow: `"auto"` (the one the system names, or the
    /// one that last started playing) or a player's ID, such as
    /// `"Spotify.exe"` on Windows or `"spotify"` on Linux.
    pub player: String,
    /// Whether to ask GitHub once a day for a newer release (and say so in
    /// the tray menu and with a notification).
    pub check_updates: bool,
    /// Whether the flyout also shows over a full-screen app (a game, a
    /// video) on its monitor. Without, the volume, the keys and the track
    /// do not bring it up there.
    pub show_over_fullscreen: bool,
}

impl Default for General {
    fn default() -> Self {
        Self {
            language: "auto".to_owned(),
            native_osd: NativeOsd::default(),
            show_on_play_pause: false,
            player: "auto".to_owned(),
            check_updates: true,
            show_over_fullscreen: true,
        }
    }
}

impl General {
    /// The language code to use, or `None` to follow the system.
    pub fn language(&self) -> Option<&str> {
        let lang = self.language.trim();
        (!lang.is_empty() && !lang.eq_ignore_ascii_case("auto")).then_some(lang)
    }

    /// The ID of the player to follow, or `None` for whichever plays.
    pub fn player(&self) -> Option<&str> {
        let player = self.player.trim();
        (!player.is_empty() && !player.eq_ignore_ascii_case("auto")).then_some(player)
    }
}

/// What to do with the operating system's own volume indicator.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum NativeOsd {
    /// Leave it, and place the flyout so that the two do not overlap.
    #[default]
    Avoid,
    /// Hide it (only the volume one where the system allows that).
    Hide,
    /// Leave it and ignore it (the two may overlap).
    Keep,
}

/// Where the flyout appears and how it looks.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Display {
    /// The monitor to show the flyout on.
    pub monitor: Monitor,
    /// The point of the monitor's work area the flyout is placed at.
    pub anchor: Anchor,
    /// Horizontal distance from the anchor in pixels (at 100% scaling of
    /// the monitor). At a left or right anchor it is measured inwards from
    /// that edge; at a centered one, positive moves right.
    pub offset_x: i32,
    /// Vertical distance from the anchor, like `offset_x`: inwards from the
    /// top or bottom edge, or downwards at a centered anchor.
    pub offset_y: i32,
    /// Size of the flyout relative to its normal size (on top of the
    /// monitor's own scaling).
    pub scale: f32,
    /// Opacity of the panel's background, from 0.0 (invisible) to 1.0.
    /// The text and the buttons stay opaque.
    pub opacity: f32,
    /// Whether dragging a pinned flyout sets where it appears from then on
    /// (the monitor, anchor and offsets above are rewritten), rather than
    /// moving it until it hides.
    pub remember_drag: bool,
}

impl Default for Display {
    fn default() -> Self {
        Self {
            monitor: Monitor::default(),
            anchor: Anchor::default(),
            offset_x: 24,
            offset_y: 24,
            scale: 1.0,
            opacity: 0.92,
            remember_drag: false,
        }
    }
}

/// The monitor to show the flyout on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Monitor {
    /// The primary monitor (the one with the taskbar's clock on Windows).
    #[default]
    Primary,
    /// The monitor the mouse pointer is on.
    Cursor,
    /// A monitor by number, from 1, in the order the system lists them.
    /// If it does not exist, the primary monitor is used.
    Number(u32),
}

impl Serialize for Monitor {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Primary => serializer.serialize_str("primary"),
            Self::Cursor => serializer.serialize_str("cursor"),
            Self::Number(n) => serializer.serialize_u32(*n),
        }
    }
}

impl<'de> Deserialize<'de> for Monitor {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        /// Accepts `"primary"`, `"cursor"` or a number from 1.
        struct MonitorVisitor;

        impl Visitor<'_> for MonitorVisitor {
            type Value = Monitor;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(r#""primary", "cursor" or a monitor number from 1"#)
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<Monitor, E> {
                match value {
                    "primary" => Ok(Monitor::Primary),
                    "cursor" => Ok(Monitor::Cursor),
                    _ => Err(E::invalid_value(de::Unexpected::Str(value), &self)),
                }
            }

            fn visit_i64<E: de::Error>(self, value: i64) -> Result<Monitor, E> {
                // TOML integers arrive as i64.
                u32::try_from(value)
                    .ok()
                    .filter(|&n| n >= 1)
                    .map(Monitor::Number)
                    .ok_or_else(|| E::invalid_value(de::Unexpected::Signed(value), &self))
            }

            fn visit_u64<E: de::Error>(self, value: u64) -> Result<Monitor, E> {
                self.visit_i64(i64::try_from(value).unwrap_or(-1))
            }
        }

        deserializer.deserialize_any(MonitorVisitor)
    }
}

/// One of nine points of a monitor's work area: the corners, the middles of
/// the edges and the center.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Anchor {
    /// The top-left corner.
    TopLeft,
    /// The middle of the top edge.
    Top,
    /// The top-right corner.
    #[default]
    TopRight,
    /// The middle of the left edge.
    Left,
    /// The center.
    Center,
    /// The middle of the right edge.
    Right,
    /// The bottom-left corner.
    BottomLeft,
    /// The middle of the bottom edge.
    Bottom,
    /// The bottom-right corner.
    BottomRight,
}

/// How long the flyout stays and how it fades, in milliseconds.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct TimingConfig {
    /// From invisible to fully opaque (0 = appear at once).
    pub fade_in_ms: u64,
    /// How long the flyout stays fully opaque after the last trigger.
    pub hold_ms: u64,
    /// From fully opaque to invisible (0 = vanish at once).
    pub fade_out_ms: u64,
    /// How the flyout comes and goes, besides fading.
    pub animation: Animation,
}

/// How the flyout comes and goes, besides fading.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Animation {
    /// It slides in from the nearest edge of the screen while fading in,
    /// and back out while fading out.
    #[default]
    Slide,
    /// It only fades, in place.
    Fade,
}

impl Default for TimingConfig {
    fn default() -> Self {
        let timing = Timing::default();
        Self {
            fade_in_ms: timing.fade_in.as_millis() as u64,
            hold_ms: timing.hold.as_millis() as u64,
            fade_out_ms: timing.fade_out.as_millis() as u64,
            animation: Animation::default(),
        }
    }
}

impl TimingConfig {
    /// The durations for [`crate::FlyoutTimer`].
    pub fn timing(&self) -> Timing {
        Timing {
            fade_in: Duration::from_millis(self.fade_in_ms),
            hold: Duration::from_millis(self.hold_ms),
            fade_out: Duration::from_millis(self.fade_out_ms),
        }
    }
}

/// Settings read from a file, and what was wrong with them but did not stop
/// them from being used.
#[derive(Clone, Debug, PartialEq)]
pub struct Loaded {
    /// The settings, with every problem below already corrected.
    pub config: Config,
    /// Unknown keys and clamped values, one sentence each, for the log.
    pub warnings: Vec<String>,
}

/// Why the settings could not be read. The host keeps the settings it has.
#[derive(Debug)]
pub enum Error {
    /// The file could not be read.
    Io(std::io::Error),
    /// The file is not valid TOML, or a value has the wrong type or an
    /// unknown name (the message says where).
    Parse(toml::de::Error),
    /// The file could not be written.
    Write(std::io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "cannot read the settings: {err}"),
            Self::Parse(err) => write!(f, "invalid settings: {err}"),
            Self::Write(err) => write!(f, "cannot write the settings: {err}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) | Self::Write(err) => Some(err),
            Self::Parse(err) => Some(err),
        }
    }
}

impl Config {
    /// Reads settings from the text of a TOML file.
    pub fn parse(text: &str) -> Result<Loaded, Error> {
        let mut warnings = Vec::new();
        let mut table: toml::Table = toml::from_str(text).map_err(Error::Parse)?;
        let clamped = clamp_integers(&mut table, &mut warnings);
        // serde_ignored reports every key that the types above skip.
        let unknown = |path: serde_ignored::Path<'_>| {
            warnings.push(format!("unknown setting `{path}` (ignored)"));
        };
        let config = if clamped {
            serde_ignored::deserialize(table, unknown)
        } else {
            // From the text, whose errors say where they are.
            toml::Deserializer::parse(text)
                .and_then(|deserializer| serde_ignored::deserialize(deserializer, unknown))
        };
        let mut config: Config = config.map_err(Error::Parse)?;
        config.clamp(&mut warnings);
        Ok(Loaded { config, warnings })
    }

    /// Reads settings from a file.
    pub fn load(path: &Path) -> Result<Loaded, Error> {
        let text = std::fs::read_to_string(path).map_err(Error::Io)?;
        Self::parse(&text)
    }

    /// Writes [`DEFAULT_FILE`] to `path`, creating its folder, unless the
    /// file exists. Returns whether it was written.
    pub fn write_default_if_missing(path: &Path) -> std::io::Result<bool> {
        if path.exists() {
            return Ok(false);
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // `create_new` so that a file made in the meantime is never replaced.
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
        {
            Ok(mut file) => {
                use std::io::Write as _;
                file.write_all(DEFAULT_FILE.as_bytes())?;
                Ok(true)
            }
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
            Err(err) => Err(err),
        }
    }

    /// Writes the values that differ between `before` and `self` into the
    /// file at `path` (see [`update_text`]), or into a new file with the
    /// commented defaults if there is none. The file is replaced in one
    /// step, so that a reader never sees half of it. A symbolic link (to a
    /// folder of dotfiles, say) stays one: the file it leads to is replaced.
    ///
    /// Waits until the new contents are on the disk, which may take a while:
    /// not for a thread that draws.
    pub fn save(&self, path: &Path, before: &Config) -> Result<(), Error> {
        // Fails for a file that does not exist yet: then it is made here.
        // (Only for a link: Windows would turn any path into its \\?\ form.)
        let target = std::fs::symlink_metadata(path)
            .is_ok_and(|metadata| metadata.is_symlink())
            .then(|| std::fs::canonicalize(path).ok())
            .flatten();
        let path = target.as_deref().unwrap_or(path);
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => DEFAULT_FILE.to_owned(),
            Err(err) => return Err(Error::Io(err)),
        };
        let text = update_text(&text, before, self)?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(Error::Write)?;
        }
        // A name of its own for every write: the flyout and the settings
        // window may save at the same time, and one must not put the
        // other's half-written file in place.
        static WRITES: AtomicU32 = AtomicU32::new(0);
        let mut temporary = path.as_os_str().to_owned();
        temporary.push(format!(
            ".{}-{}.tmp",
            std::process::id(),
            WRITES.fetch_add(1, Ordering::Relaxed)
        ));
        let write = || {
            use std::io::Write as _;
            let mut file = std::fs::File::create(&temporary)?;
            file.write_all(text.as_bytes())?;
            // On the disk before it takes the old one's place: after a power
            // cut, the name could otherwise lead to an empty file.
            file.sync_all()
        };
        let written = write().and_then(|()| {
            // The new file keeps the old one's permissions, where they can
            // be set.
            if let Ok(metadata) = std::fs::metadata(path) {
                let _ = std::fs::set_permissions(&temporary, metadata.permissions());
            }
            std::fs::rename(&temporary, path)
        });
        written.map_err(|err| {
            // Nothing else would clean it up.
            let _ = std::fs::remove_file(&temporary);
            Error::Write(err)
        })
    }

    /// Brings every value into its range, with a warning for each change.
    fn clamp(&mut self, warnings: &mut Vec<String>) {
        let appearance = &mut self.appearance;
        if parse_rgb(&appearance.accent).is_none() && !appearance.accent_follows_system() {
            warnings.push(format!(
                "`appearance.accent` = {:?} is not a color like \"#5aa0ff\" or \"system\"; using {DEFAULT_ACCENT}",
                appearance.accent
            ));
            appearance.accent = DEFAULT_ACCENT.to_owned();
        }
        clamp_f32(
            "new_track.scale",
            &mut self.new_track.scale,
            SCALE_RANGE,
            NewTrack::default().scale,
            warnings,
        );
        let display = &mut self.display;
        clamp_f32(
            "display.scale",
            &mut display.scale,
            SCALE_RANGE,
            Display::default().scale,
            warnings,
        );
        clamp_f32(
            "display.opacity",
            &mut display.opacity,
            (0.0, 1.0),
            Display::default().opacity,
            warnings,
        );
    }
}

/// The whole numbers of the settings, by section and key, with the range
/// each must be in.
const INTEGERS: [(&str, &str, i64, i64); 10] = [
    ("appearance", "corner_radius", 0, MAX_CORNER_RADIUS as i64),
    ("appearance", "extra_width", 0, MAX_EXTRA_WIDTH as i64),
    ("timing", "fade_in_ms", 0, MAX_FADE_MS as i64),
    ("timing", "hold_ms", 0, i64::MAX),
    ("timing", "fade_out_ms", 0, MAX_FADE_MS as i64),
    ("new_track", "hold_ms", 0, i64::MAX),
    ("display", "offset_x", -MAX_OFFSET, MAX_OFFSET),
    ("display", "offset_y", -MAX_OFFSET, MAX_OFFSET),
    ("new_track", "offset_x", -MAX_OFFSET, MAX_OFFSET),
    ("new_track", "offset_y", -MAX_OFFSET, MAX_OFFSET),
];

/// Brings the whole numbers of a settings file into their ranges, with a
/// warning for each change. Done before the file is taken apart: a number
/// too large for its type would make the whole file unusable. Returns
/// whether any was changed.
fn clamp_integers(table: &mut toml::Table, warnings: &mut Vec<String>) -> bool {
    let mut changed = false;
    for (section, key, min, max) in INTEGERS {
        let Some(toml::Value::Integer(value)) = table
            .get_mut(section)
            .and_then(|section| section.get_mut(key))
        else {
            continue;
        };
        let clamped = (*value).clamp(min, max);
        if clamped != *value {
            let side = if *value > max { "more" } else { "less" };
            warnings.push(format!(
                "`{section}.{key}` = {value} is {side} than {clamped}; using {clamped}"
            ));
            *value = clamped;
            changed = true;
        }
    }
    changed
}

/// Writes the values that differ between `before` and `after` into `text`
/// (the contents of a settings file) and returns the new text.
///
/// Only those values change: comments, the order of the keys and every
/// other value (also ones edited elsewhere since `before` was read) stay as
/// they are. A key missing from the text is added to its section.
pub fn update_text(text: &str, before: &Config, after: &Config) -> Result<String, Error> {
    let mut document: toml_edit::DocumentMut =
        text.parse().map_err(|err: toml_edit::TomlError| {
            // Report it the way reading the file would.
            match toml::from_str::<toml::Table>(text) {
                Err(parse) => Error::Parse(parse),
                Ok(_) => Error::Write(std::io::Error::other(err.to_string())),
            }
        })?;
    let tables = |config: &Config| -> toml::Table {
        // Plain data: serializing it cannot fail.
        toml::Table::try_from(config).unwrap_or_default()
    };
    let (before, after) = (tables(before), tables(after));
    for (section, keys) in &after {
        let Some(keys) = keys.as_table() else {
            continue;
        };
        for (key, value) in keys {
            let old = before.get(section).and_then(|keys| keys.get(key));
            if old == Some(value) {
                continue;
            }
            // Written as `[section]` or as an inline table; anything else
            // would not have been read as settings.
            if document
                .get(section)
                .is_none_or(|item| !item.is_table_like())
            {
                document[section] = toml_edit::table();
            }
            let new = edit_value(value);
            match document[section]
                .get_mut(key)
                .and_then(|item| item.as_value_mut())
            {
                // Keep the spaces and the comment around the old value.
                Some(old) => {
                    let decor = old.decor().clone();
                    *old = new;
                    *old.decor_mut() = decor;
                }
                None => document[section][key] = toml_edit::value(new),
            }
        }
    }
    Ok(document.to_string())
}

/// A settings value as `toml_edit` writes it. Every number with a fraction
/// in the settings is an `f32`: written as the shortest decimal that reads
/// back as the same `f32` (0.92 rather than 0.9200000166893005).
fn edit_value(value: &toml::Value) -> toml_edit::Value {
    match value {
        toml::Value::String(text) => text.as_str().into(),
        toml::Value::Integer(number) => (*number).into(),
        toml::Value::Float(number) => {
            let shortest = (*number as f32).to_string();
            shortest.parse::<f64>().unwrap_or(*number).into()
        }
        toml::Value::Boolean(flag) => (*flag).into(),
        // Not used by the settings; written as TOML would.
        other => other
            .to_string()
            .parse()
            .unwrap_or_else(|_| other.to_string().into()),
    }
}

/// Clamps `value` into `(min, max)`; a value that is not a number at all
/// (NaN, which TOML allows as `nan`) takes `default`.
fn clamp_f32(
    name: &str,
    value: &mut f32,
    (min, max): (f32, f32),
    default: f32,
    warnings: &mut Vec<String>,
) {
    let fixed = if value.is_nan() {
        default
    } else {
        value.clamp(min, max)
    };
    // Compare the bits so that a NaN, which equals nothing, also counts.
    if fixed.to_bits() != value.to_bits() {
        warnings.push(format!(
            "`{name}` = {value} is outside {min}..={max}; using {fixed}"
        ));
        *value = fixed;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_file_has_the_default_values() {
        let loaded = Config::parse(DEFAULT_FILE).unwrap();
        assert_eq!(loaded.config, Config::default());
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    }

    #[test]
    fn every_key_of_the_default_config_is_in_the_default_file() {
        // The default file is written by hand; serializing the defaults
        // and parsing the file must give the same set of keys, so that no
        // setting goes undocumented.
        let keys = |value: toml::Value| -> Vec<String> {
            let mut keys = Vec::new();
            for (section, table) in value.as_table().unwrap() {
                for key in table.as_table().unwrap().keys() {
                    keys.push(format!("{section}.{key}"));
                }
            }
            keys.sort();
            keys
        };
        let documented: toml::Value = toml::from_str(DEFAULT_FILE).unwrap();
        let defaults = toml::Value::try_from(Config::default()).unwrap();
        assert_eq!(keys(documented), keys(defaults));
    }

    #[test]
    fn missing_keys_take_their_defaults() {
        let loaded = Config::parse("[display]\nanchor = \"bottom-left\"\n").unwrap();
        let expected = Config {
            display: Display {
                anchor: Anchor::BottomLeft,
                ..Display::default()
            },
            ..Config::default()
        };
        assert_eq!(loaded.config, expected);
        assert!(loaded.warnings.is_empty());
        assert_eq!(Config::parse("").unwrap().config, Config::default());
    }

    #[test]
    fn unknown_keys_are_reported_but_not_fatal() {
        let loaded = Config::parse(
            "[display]\nopactiy = 0.5\n[sound]\nbeep = true\n[timing]\nhold_ms = 5000\n",
        )
        .unwrap();
        assert_eq!(loaded.config.timing.hold_ms, 5000);
        assert_eq!(loaded.config.display.opacity, Display::default().opacity);
        assert_eq!(
            loaded.warnings,
            [
                "unknown setting `display.opactiy` (ignored)",
                "unknown setting `sound` (ignored)",
            ]
        );
    }

    #[test]
    fn monitors_by_name_and_by_number() {
        let monitor = |value: &str| {
            Config::parse(&format!("[display]\nmonitor = {value}\n"))
                .map(|loaded| loaded.config.display.monitor)
        };
        assert_eq!(monitor(r#""primary""#).unwrap(), Monitor::Primary);
        assert_eq!(monitor(r#""cursor""#).unwrap(), Monitor::Cursor);
        assert_eq!(monitor("2").unwrap(), Monitor::Number(2));
        // Numbers start at 1, as people count monitors.
        assert!(monitor("0").is_err());
        assert!(monitor("-1").is_err());
        assert!(monitor(r#""second""#).is_err());
        assert!(monitor("1.5").is_err());
    }

    #[test]
    fn wrong_values_are_errors_that_say_where() {
        let err = Config::parse("[display]\nanchor = \"top-middle\"\n").unwrap_err();
        let message = err.to_string();
        assert!(message.contains("top-middle"), "{message}");
        assert!(message.contains("line 2"), "{message}");
        assert!(Config::parse("[timing]\nhold_ms = \"long\"\n").is_err());
        assert!(Config::parse("[display\n").is_err());
    }

    #[test]
    fn out_of_range_values_are_clamped() {
        let loaded =
            Config::parse("[display]\nscale = 10.0\nopacity = nan\n[timing]\nfade_in_ms = 60000\n")
                .unwrap();
        let config = loaded.config;
        assert_eq!(config.display.scale, SCALE_RANGE.1);
        assert_eq!(config.display.opacity, Display::default().opacity);
        assert_eq!(config.timing.fade_in_ms, MAX_FADE_MS);
        assert_eq!(loaded.warnings.len(), 3, "{:?}", loaded.warnings);
        // A value inside its range is left alone.
        let loaded = Config::parse("[display]\nopacity = 0.0\n").unwrap();
        assert_eq!(loaded.config.display.opacity, 0.0);
        assert!(loaded.warnings.is_empty());
    }

    #[test]
    fn a_whole_number_out_of_range_does_not_spoil_the_file() {
        let loaded = Config::parse(
            "[general]\nlanguage = \"ja\"\ntypo = 1\n[appearance]\ncorner_radius = 300\n\
             [timing]\nhold_ms = -1\n[display]\noffset_x = 99999999999\n",
        )
        .unwrap();
        let config = loaded.config;
        assert_eq!(config.general.language, "ja");
        assert_eq!(config.appearance.corner_radius, MAX_CORNER_RADIUS);
        assert_eq!(config.timing.hold_ms, 0);
        assert_eq!(i64::from(config.display.offset_x), MAX_OFFSET);
        // The three numbers and the unknown key.
        assert_eq!(loaded.warnings.len(), 4, "{:?}", loaded.warnings);
    }

    #[test]
    fn language_auto_means_the_system() {
        let lang = |language: &str| {
            General {
                language: language.to_owned(),
                ..General::default()
            }
            .language()
            .map(str::to_owned)
        };
        assert_eq!(lang("auto"), None);
        assert_eq!(lang("Auto"), None);
        assert_eq!(lang(""), None);
        assert_eq!(lang(" ja "), Some("ja".to_owned()));
    }

    #[test]
    fn updating_keeps_the_comments_and_the_other_values() {
        let text = "# My settings.\n[display]\nscale = 1.0 # bigger later\nanchor = \"top\"\n\n[timing]\nhold_ms = 5000\n";
        let before = Config::parse(text).unwrap().config;
        let mut after = before.clone();
        after.display.scale = 1.25;
        after.display.opacity = 0.8;
        after.general.native_osd = NativeOsd::Hide;
        // Someone changed the hold time in the file meanwhile; the window
        // did not touch it, so it stays.
        let edited = text.replace("hold_ms = 5000", "hold_ms = 7000");
        let updated = update_text(&edited, &before, &after).unwrap();
        assert!(updated.starts_with("# My settings.\n"), "{updated}");
        assert!(
            updated.contains("scale = 1.25 # bigger later\n"),
            "{updated}"
        );
        assert!(updated.contains("opacity = 0.8\n"), "{updated}");
        assert!(updated.contains("anchor = \"top\"\n"), "{updated}");
        assert!(updated.contains("hold_ms = 7000"), "{updated}");
        let config = Config::parse(&updated).unwrap().config;
        assert_eq!(config.display.scale, 1.25);
        assert_eq!(config.display.opacity, 0.8);
        assert_eq!(config.general.native_osd, NativeOsd::Hide);
        assert_eq!(config.timing.hold_ms, 7000);
        // Nothing changed, nothing written.
        assert_eq!(update_text(text, &before, &before).unwrap(), text);
    }

    #[test]
    fn saving_writes_the_default_file_with_the_changes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("flexflyout").join("config.toml");
        let mut config = Config::default();
        config.display.monitor = Monitor::Number(2);
        config.save(&path, &Config::default()).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        // The commented file, with the one change.
        assert!(text.starts_with("# FlexFlyout settings."), "{text}");
        assert!(text.contains("monitor = 2\n"), "{text}");
        assert_eq!(Config::load(&path).unwrap().config, config);
        // A broken file is left alone.
        std::fs::write(&path, "[display\n").unwrap();
        assert!(matches!(
            Config::default().save(&path, &config),
            Err(Error::Parse(_))
        ));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "[display\n");
    }

    // On Unix, where replacing a file never fails because another program
    // has it open.
    #[cfg(unix)]
    #[test]
    fn saving_at_the_same_time_never_breaks_the_file() {
        // The flyout and the settings window, each writing its own value.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        Config::write_default_if_missing(&path).unwrap();
        let write = |change: fn(&mut Config, i32)| {
            let path = path.clone();
            std::thread::spawn(move || {
                let before = Config::default();
                for i in 1..500 {
                    let mut after = before.clone();
                    change(&mut after, i);
                    after.save(&path, &before).unwrap();
                    let text = std::fs::read_to_string(&path).unwrap();
                    // Whole: the comments and the last key are there.
                    assert!(text.starts_with("# FlexFlyout settings."), "{text}");
                    assert!(text.trim_end().ends_with("scale = 1.0"), "{text}");
                }
            })
        };
        let writers = [
            write(|config, i| config.display.offset_x = 24 + i),
            write(|config, i| config.general.player = "p".repeat(i as usize)),
        ];
        for writer in writers {
            writer.join().unwrap();
        }
        // Nothing is left over.
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn accent_colors_are_read_or_replaced() {
        assert_eq!(parse_rgb("#5aa0ff"), Some((0x5a, 0xa0, 0xff)));
        assert_eq!(parse_rgb("FF8800"), Some((255, 136, 0)));
        assert_eq!(parse_rgb("#fff"), None);
        assert_eq!(parse_rgb("#ggggg0"), None);
        let loaded = Config::parse(
            "[appearance]\naccent = \"blue\"\ncorner_radius = 99\ntheme = \"light\"\n",
        )
        .unwrap();
        assert_eq!(loaded.config.appearance.accent, DEFAULT_ACCENT);
        assert_eq!(loaded.config.appearance.corner_radius, MAX_CORNER_RADIUS);
        assert_eq!(loaded.config.appearance.theme, Theme::Light);
        assert_eq!(loaded.warnings.len(), 2, "{:?}", loaded.warnings);
    }

    #[test]
    fn the_accent_can_follow_the_desktop() {
        let loaded = Config::parse("[appearance]\naccent = \"System\"\n").unwrap();
        let appearance = &loaded.config.appearance;
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        assert!(appearance.accent_follows_system());
        // The desktop's color when it tells one, else the default.
        let desktop = DesktopColors {
            accent: Some((61, 174, 233)),
            ..DesktopColors::default()
        };
        assert_eq!(
            appearance.accent_with(&desktop, Theme::Dark),
            (61, 174, 233)
        );
        assert_eq!(
            appearance.accent_with(&DesktopColors::default(), Theme::Dark),
            parse_rgb(DEFAULT_ACCENT).unwrap()
        );
        // A color of its own is kept even where the desktop tells one.
        assert_eq!(
            Appearance::default().accent_with(&desktop, Theme::Dark),
            parse_rgb(DEFAULT_ACCENT).unwrap()
        );
        // A shade for light panels, where the desktop has one (Windows).
        assert_eq!(
            appearance.accent_with(&desktop, Theme::Light),
            (61, 174, 233)
        );
        let shades = DesktopColors {
            accent_on_light: Some((0, 103, 192)),
            ..desktop
        };
        assert_eq!(appearance.accent_with(&shades, Theme::Light), (0, 103, 192));
        assert_eq!(appearance.accent_with(&shades, Theme::Dark), (61, 174, 233));
    }

    #[test]
    fn desktop_colors_tell_light_from_dark() {
        assert!(is_light((239, 240, 241)));
        assert!(!is_light((32, 35, 38)));
        let half = DesktopColors {
            background: Some((32, 35, 38)),
            ..DesktopColors::default()
        };
        assert_eq!(half.panel(), None);
    }

    #[test]
    fn the_new_track_panel_goes_where_its_settings_say() {
        let flyout = Display {
            anchor: Anchor::BottomRight,
            scale: 1.5,
            opacity: 0.5,
            ..Display::default()
        };
        let mut new_track = NewTrack::default();
        assert_eq!(new_track.display(&flyout), flyout);
        new_track.same_place = false;
        new_track.anchor = Anchor::Top;
        new_track.scale = 0.75;
        let own = new_track.display(&flyout);
        assert_eq!((own.anchor, own.scale), (Anchor::Top, 0.75));
        // The look stays the flyout's.
        assert_eq!(own.opacity, 0.5);
        let timing = new_track.timing(&TimingConfig::default());
        assert_eq!(timing.hold, Duration::from_millis(2500));
        assert_eq!(timing.fade_in, TimingConfig::default().timing().fade_in);
        let loaded = Config::parse("[new_track]\nshow = \"nothing\"\nscale = 9.0\n").unwrap();
        assert_eq!(loaded.config.new_track.show, NewTrackShow::Nothing);
        assert_eq!(loaded.config.new_track.scale, SCALE_RANGE.1);
    }

    #[test]
    fn the_player_auto_means_any() {
        let player = |player: &str| {
            General {
                player: player.to_owned(),
                ..General::default()
            }
            .player()
            .map(str::to_owned)
        };
        assert_eq!(player("auto"), None);
        assert_eq!(player(""), None);
        assert_eq!(player("Spotify.exe"), Some("Spotify.exe".to_owned()));
    }

    #[test]
    fn the_system_theme_takes_the_system_colors() {
        assert_eq!(Theme::System.resolved(Theme::Light), Theme::Light);
        assert_eq!(Theme::System.resolved(Theme::Dark), Theme::Dark);
        // Nothing known about the system: the default colors.
        assert_eq!(Theme::System.resolved(Theme::System), Theme::Dark);
        // A theme of its own ignores the system.
        assert_eq!(Theme::Dark.resolved(Theme::Light), Theme::Dark);
        assert_eq!(Theme::Light.resolved(Theme::Dark), Theme::Light);
        let loaded = Config::parse("[appearance]\ntheme = \"system\"\n").unwrap();
        assert_eq!(loaded.config.appearance.theme, Theme::System);
    }

    #[test]
    fn the_default_file_is_written_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("new folder").join("config.toml");
        assert!(Config::write_default_if_missing(&path).unwrap());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), DEFAULT_FILE);
        // The user's own file is never replaced.
        std::fs::write(&path, "[timing]\nhold_ms = 1000\n").unwrap();
        assert!(!Config::write_default_if_missing(&path).unwrap());
        assert_eq!(Config::load(&path).unwrap().config.timing.hold_ms, 1000);
    }

    #[test]
    fn an_inline_section_keeps_its_other_keys() {
        let text = "display = { scale = 1.5, anchor = \"top\" }\n";
        let before: Config = toml::from_str(text).unwrap();
        let mut after = before.clone();
        after.display.offset_x = 7;
        let new = update_text(text, &before, &after).unwrap();
        assert_eq!(toml::from_str::<Config>(&new).unwrap(), after, "{new}");
        assert!(new.contains("scale = 1.5"), "{new}");
    }

    #[cfg(unix)]
    #[test]
    fn saving_through_a_link_keeps_the_link() {
        let dir = std::env::temp_dir().join(format!("flexflyout-link-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (file, link) = (dir.join("dotfile.toml"), dir.join("config.toml"));
        std::fs::write(&file, DEFAULT_FILE).unwrap();
        std::os::unix::fs::symlink(&file, &link).unwrap();
        let before = Config::default();
        let mut after = before.clone();
        after.display.offset_x = 7;
        after.save(&link, &before).unwrap();
        assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(Config::load(&file).unwrap().config, after);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
