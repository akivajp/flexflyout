//! Platform-independent parts of FlexFlyout.
//!
//! This crate depends neither on an OS API nor on egui, so that every host
//! (Windows with eframe, Linux with layer-shell, and later GNOME) shares the
//! same model and the same timing rules, and so that they can be tested
//! anywhere.

use std::fmt;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub mod config;
pub mod layout;
mod timer;
pub mod update;

pub use config::{Appearance, Config, DesktopColors, NewTrackShow, Theme};
pub use timer::{FlyoutTimer, Timing};

/// Playback state reported by the media player.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PlaybackStatus {
    /// Nothing is playing (or the player does not say).
    #[default]
    Stopped,
    /// A track is playing.
    Playing,
    /// A track is paused.
    Paused,
}

/// What is playing right now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NowPlaying {
    /// Track title.
    pub title: String,
    /// Artist (may be empty, e.g. for videos).
    pub artist: String,
    /// Whether the track is playing or paused.
    pub status: PlaybackStatus,
    /// Cover art, if the player provides one. Shared, because the pixels
    /// travel from the media thread to the window with every update.
    pub cover: Option<Arc<Cover>>,
    /// Position and length of the track, if the player tells them.
    pub timeline: Option<Timeline>,
    /// The repeat mode, or `None` if the player cannot change it.
    pub repeat: Option<RepeatMode>,
    /// Whether shuffle is on, or `None` if the player cannot change it.
    pub shuffle: Option<bool>,
    /// Which playback controls the player accepts now.
    pub accepts: Accepts,
}

/// Which playback controls the player accepts now: a video on a web page
/// often has no next one, say. All of them unless the player says
/// otherwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Accepts {
    /// [`Command::Previous`].
    pub previous: bool,
    /// [`Command::TogglePlayPause`].
    pub play_pause: bool,
    /// [`Command::Next`].
    pub next: bool,
}

impl Default for Accepts {
    fn default() -> Self {
        Self {
            previous: true,
            play_pause: true,
            next: true,
        }
    }
}

impl NowPlaying {
    /// Whether `other` is the same track (title and artist), whatever its
    /// playback state and cover art: a different track is a reason to show
    /// the flyout, a paused one or a late cover art is not.
    pub fn same_track(&self, other: &NowPlaying) -> bool {
        self.title == other.title && self.artist == other.artist
    }

    /// The track in one line, "Title — Artist" (just the title without an
    /// artist), for a tooltip; `None` while the player tells no title.
    pub fn summary(&self) -> Option<String> {
        let title = self.title.trim();
        let artist = self.artist.trim();
        match (title.is_empty(), artist.is_empty()) {
            (true, _) => None,
            (false, true) => Some(title.to_owned()),
            (false, false) => Some(format!("{title} — {artist}")),
        }
    }

    /// Where playback is at `now`: the position the player last reported,
    /// moved on by the time since then while playing, at the player's speed
    /// (players report it only now and then). `None` without a timeline.
    pub fn position_at(&self, now: Instant) -> Option<Duration> {
        let timeline = self.timeline?;
        let position = if self.status == PlaybackStatus::Playing {
            let since = now.saturating_duration_since(timeline.updated);
            timeline.position + since.mul_f32(timeline.rate)
        } else {
            timeline.position
        };
        Some(position.min(timeline.length))
    }
}

/// What changed between two reports of the current track.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// A different, named track (a reason to show the flyout).
    NewTrack,
    /// The same track started or paused (a reason to show, if the settings
    /// say so).
    PlayPause,
    /// Anything else: the position, a late cover art, the repeat mode, the
    /// player closing.
    Other,
}

impl Change {
    /// What changed from `old` to `new` (`None`: no player).
    pub fn between(old: Option<&NowPlaying>, new: Option<&NowPlaying>) -> Self {
        match (old, new) {
            (_, Some(new)) if new.title.is_empty() => Self::Other,
            (Some(old), Some(new)) if old.same_track(new) => {
                if old.status != new.status {
                    Self::PlayPause
                } else {
                    Self::Other
                }
            }
            (_, Some(_)) => Self::NewTrack,
            (_, None) => Self::Other,
        }
    }
}

/// [`Change::between`] for a stream of reports, which leaves out what is
/// not news: when the followed player changes to one that is not playing
/// (the one before was closed, say), its track is an old one. It counts as
/// new only once it plays. Nor is a track that comes back after a moment
/// in which the player told none (some empty their data between updates, or
/// answer too late).
#[derive(Debug, Default)]
pub struct Changes {
    /// The title and the artist of the last track that was no news any
    /// more, while its player is there.
    last: Option<(String, String)>,
    /// Whether the track shown has not been announced for that reason.
    held_back: bool,
}

impl Changes {
    /// What changed from `old` to `new`; `switched` when they come from
    /// different players.
    pub fn next(
        &mut self,
        old: Option<&NowPlaying>,
        new: Option<&NowPlaying>,
        switched: bool,
    ) -> Change {
        let playing = new.is_some_and(|track| track.status == PlaybackStatus::Playing);
        let named = |track: &&NowPlaying| !track.title.is_empty();
        match old.filter(named) {
            Some(old) if !self.held_back => {
                self.last = Some((old.title.clone(), old.artist.clone()));
            }
            Some(_) => {}
            None => {
                if let (Some(new), Some((title, artist))) = (new, &self.last)
                    && !switched
                    && new.title == *title
                    && new.artist == *artist
                {
                    return Change::Other;
                }
            }
        }
        // Its player is gone: the same track is news when it starts again.
        if switched && new.is_none() {
            self.last = None;
        }
        match Change::between(old, new) {
            Change::NewTrack if switched && !playing => {
                self.held_back = true;
                Change::Other
            }
            Change::NewTrack => {
                self.held_back = false;
                Change::NewTrack
            }
            Change::PlayPause if self.held_back && playing => {
                self.held_back = false;
                Change::NewTrack
            }
            change => change,
        }
    }
}

/// Position and length of the current track.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timeline {
    /// The position the player reported.
    pub position: Duration,
    /// When the position was right (the player's report can be older than
    /// the moment it arrives).
    pub updated: Instant,
    /// Length of the track (more than zero).
    pub length: Duration,
    /// Whether the player accepts [`Command::Seek`].
    pub seekable: bool,
    /// How fast it plays: 1.0 is the normal speed (see [`playback_rate`]).
    pub rate: f32,
}

/// Longest track taken as one with an end. Some players give a live stream
/// the largest number there is as its length.
pub const MAX_TRACK_LENGTH: Duration = Duration::from_secs(30 * 24 * 3600);

/// The speed a player reports, or the normal one when it reports none or
/// one that makes no sense for a playing track (zero while paused, say).
pub fn playback_rate(reported: Option<f64>) -> f32 {
    reported
        .filter(|rate| rate.is_finite() && *rate > 0.0 && *rate <= 100.0)
        .map_or(1.0, |rate| rate as f32)
}

/// What the player repeats.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RepeatMode {
    /// Nothing: playback stops at the end of the list.
    #[default]
    Off,
    /// The current track.
    Track,
    /// The whole list.
    List,
}

impl RepeatMode {
    /// The mode after this one when the repeat button is clicked: off, the
    /// list, the track, off again (the order most players use).
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::List,
            Self::List => Self::Track,
            Self::Track => Self::Off,
        }
    }
}

/// Cover art: RGBA pixels with premultiplied alpha, row by row, already
/// scaled down to about the size it is shown at.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Cover {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `width * height * 4` bytes.
    pub rgba: Vec<u8>,
}

impl fmt::Debug for Cover {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The pixels would flood the log.
        write!(f, "Cover({}x{})", self.width, self.height)
    }
}

/// A media player the system knows of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Player {
    /// What identifies it across runs (the setting `general.player`):
    /// the app's ID on Windows, the MPRIS name without its instance on
    /// Linux.
    pub id: String,
    /// Its name as people know it ("Spotify", "Google Chrome").
    pub name: String,
}

/// Volume of the default output device.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Volume {
    /// Level from 0.0 to 1.0 (the scalar the OS reports); on Linux it can
    /// be over 1.0.
    pub level: f32,
    /// Whether the output is muted (the level is kept while muted).
    pub muted: bool,
}

impl Volume {
    /// Level as a whole percentage, rounded like the OS shows it. Over 100
    /// where the desktop lets the volume go there (Linux).
    pub fn percent(&self) -> u8 {
        // Converting to `u8` keeps it within 0 to 255.
        (self.level * 100.0).round() as u8
    }
}

/// An action the user asks for from the flyout's controls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    /// Go to the previous track.
    Previous,
    /// Play when paused, pause when playing.
    TogglePlayPause,
    /// Go to the next track.
    Next,
    /// Go to this position of the track.
    Seek(Duration),
    /// Use this repeat mode.
    SetRepeat(RepeatMode),
    /// Turn shuffle on or off.
    SetShuffle(bool),
    /// Set the volume (0.0 to 1.0).
    SetVolume(f32),
    /// Mute when not muted, and the other way round.
    ToggleMute,
    /// Keep the flyout shown until it is unpinned (`true`), or let it fade
    /// out again (`false`).
    Pin(bool),
    /// Hide the flyout now (and unpin it).
    Close,
    /// Start moving the (pinned) flyout with the mouse: the pointer was
    /// pressed on its background and is being dragged.
    StartMove,
    /// Open the settings window.
    OpenSettings,
    /// Follow this player (its index in the list the flyout was drawn
    /// with), or whichever plays (`None`).
    ChoosePlayer(Option<usize>),
    /// Show the whole flyout instead of the small panel of a new track.
    Expand,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_rounds_and_clamps() {
        let percent = |level| {
            Volume {
                level,
                muted: false,
            }
            .percent()
        };
        assert_eq!(percent(0.0), 0);
        assert_eq!(percent(0.444), 44);
        assert_eq!(percent(0.445), 45);
        assert_eq!(percent(1.0), 100);
        // Out-of-range values from a driver must not wrap around.
        assert_eq!(percent(-0.1), 0);
        assert_eq!(percent(1.0001), 100);
        assert_eq!(percent(1.2), 120);
        assert_eq!(percent(9.0), 255);
    }

    #[test]
    fn position_moves_on_only_while_playing() {
        let updated = Instant::now();
        let mut track = NowPlaying {
            status: PlaybackStatus::Playing,
            timeline: Some(Timeline {
                position: Duration::from_secs(10),
                updated,
                length: Duration::from_secs(60),
                seekable: true,
                rate: 1.0,
            }),
            ..NowPlaying::default()
        };
        let later = updated + Duration::from_secs(5);
        assert_eq!(track.position_at(later), Some(Duration::from_secs(15)));
        // Never past the end, even if the player reports late.
        let much_later = updated + Duration::from_secs(600);
        assert_eq!(track.position_at(much_later), Some(Duration::from_secs(60)));
        track.status = PlaybackStatus::Paused;
        assert_eq!(track.position_at(later), Some(Duration::from_secs(10)));
        track.timeline = None;
        assert_eq!(track.position_at(later), None);
    }

    #[test]
    fn changes_are_told_apart() {
        let track = |title: &str, status| NowPlaying {
            title: title.into(),
            status,
            ..NowPlaying::default()
        };
        let playing = track("A", PlaybackStatus::Playing);
        let paused = track("A", PlaybackStatus::Paused);
        let other = track("B", PlaybackStatus::Playing);
        let untitled = track("", PlaybackStatus::Playing);
        assert_eq!(Change::between(None, Some(&playing)), Change::NewTrack);
        assert_eq!(
            Change::between(Some(&playing), Some(&other)),
            Change::NewTrack
        );
        assert_eq!(
            Change::between(Some(&playing), Some(&paused)),
            Change::PlayPause
        );
        assert_eq!(
            Change::between(Some(&playing), Some(&playing)),
            Change::Other
        );
        assert_eq!(Change::between(Some(&playing), None), Change::Other);
        // A player that has not told the title yet.
        assert_eq!(Change::between(None, Some(&untitled)), Change::Other);
    }

    #[test]
    fn the_summary_names_the_track_and_the_artist() {
        let track = |title: &str, artist: &str| NowPlaying {
            title: title.into(),
            artist: artist.into(),
            ..NowPlaying::default()
        };
        assert_eq!(
            track("Song", "Band").summary().as_deref(),
            Some("Song — Band")
        );
        // A video without an artist, and a player that has told nothing.
        assert_eq!(track(" Video ", "").summary().as_deref(), Some("Video"));
        assert_eq!(track("", "Band").summary(), None);
    }

    #[test]
    fn repeat_cycles_through_every_mode() {
        let mut mode = RepeatMode::Off;
        let mut seen = Vec::new();
        for _ in 0..3 {
            mode = mode.next();
            seen.push(mode);
        }
        assert_eq!(seen, [RepeatMode::List, RepeatMode::Track, RepeatMode::Off]);
    }

    #[test]
    fn the_position_moves_at_the_players_speed() {
        let start = Instant::now();
        let mut track = NowPlaying {
            status: PlaybackStatus::Playing,
            timeline: Some(Timeline {
                position: Duration::from_secs(10),
                updated: start,
                length: Duration::from_secs(100),
                seekable: true,
                rate: 2.0,
            }),
            ..NowPlaying::default()
        };
        let later = start + Duration::from_secs(5);
        assert_eq!(track.position_at(later), Some(Duration::from_secs(20)));
        track.status = PlaybackStatus::Paused;
        assert_eq!(track.position_at(later), Some(Duration::from_secs(10)));
    }

    #[test]
    fn a_speed_that_makes_no_sense_is_the_normal_one() {
        assert_eq!(playback_rate(Some(1.5)), 1.5);
        for bad in [None, Some(0.0), Some(-1.0), Some(f64::NAN), Some(1e9)] {
            assert_eq!(playback_rate(bad), 1.0, "{bad:?}");
        }
    }

    #[test]
    fn a_track_that_was_gone_for_a_moment_is_no_news() {
        let track = |title: &str| NowPlaying {
            title: title.into(),
            status: PlaybackStatus::Playing,
            ..NowPlaying::default()
        };
        let (first, second, empty) = (track("A"), track("B"), track(""));
        let mut changes = Changes::default();
        let mut next = |old: Option<&NowPlaying>, new: Option<&NowPlaying>, switched| {
            changes.next(old, new, switched)
        };
        // The player told no title, then nothing at all.
        for gap in [Some(&empty), None] {
            assert_eq!(next(Some(&first), gap, false), Change::Other);
            assert_eq!(next(gap, Some(&first), false), Change::Other);
        }
        // Another track after the gap is news, and so is the first one
        // when it comes again after that.
        assert_eq!(next(Some(&first), None, false), Change::Other);
        assert_eq!(next(None, Some(&second), false), Change::NewTrack);
        assert_eq!(next(Some(&second), Some(&first), false), Change::NewTrack);
        // The player quit, and plays the same track when it is back.
        assert_eq!(next(Some(&first), None, true), Change::Other);
        assert_eq!(next(None, Some(&first), true), Change::NewTrack);
    }

    #[test]
    fn a_paused_track_of_another_player_is_news_once_it_plays() {
        let track = |title: &str, status| NowPlaying {
            title: title.into(),
            status,
            ..NowPlaying::default()
        };
        use PlaybackStatus::{Paused, Playing};
        let (first, idle) = (track("A", Playing), track("B", Paused));
        let mut changes = Changes::default();
        // The player closed; another one has a paused track.
        assert_eq!(changes.next(Some(&first), Some(&idle), true), Change::Other);
        let resumed = track("B", Playing);
        assert_eq!(
            changes.next(Some(&idle), Some(&resumed), false),
            Change::NewTrack
        );
        // Announced once: pausing and resuming it is no news.
        assert_eq!(
            changes.next(Some(&resumed), Some(&idle), false),
            Change::PlayPause
        );
        assert_eq!(
            changes.next(Some(&idle), Some(&resumed), false),
            Change::PlayPause
        );
        // Another player that plays, and the next track of the same one
        // (paused or not), are news at once.
        assert_eq!(
            changes.next(Some(&resumed), Some(&first), true),
            Change::NewTrack
        );
        assert_eq!(
            changes.next(Some(&first), Some(&idle), false),
            Change::NewTrack
        );
    }
}
