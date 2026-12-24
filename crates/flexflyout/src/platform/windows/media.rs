//! SMTC (System Media Transport Controls): what the current player plays,
//! where it is in the track, and the playback controls.
//!
//! WinRT calls the event handlers on its own threads. They only post a
//! request to the media thread, which does all the reading (title, artist,
//! cover art) and the button commands in order. Players often send several
//! events for one change (the title, then the cover art), so requests that
//! arrive close together are handled once.
//!
//! The player followed is the one Windows names as current, or the one the
//! settings choose (`general.player`, the app's ID): then only that one.
//! The list of players is reported for the flyout's player button.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::Context as _;
use flexflyout_core::{
    Accepts, Change, Changes, Command, Cover, MAX_TRACK_LENGTH, NowPlaying, PlaybackStatus, Player,
    RepeatMode, Timeline, playback_rate,
};
use windows::ApplicationModel::AppInfo;
use windows::Foundation::{DateTime, TypedEventHandler};
use windows::Graphics::Imaging::{
    BitmapAlphaMode, BitmapDecoder, BitmapInterpolationMode, BitmapPixelFormat, BitmapTransform,
    ColorManagementMode, ExifOrientationMode,
};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as SessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackInfo as PlaybackInfo,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as SmtcStatus,
};
use windows::Media::MediaPlaybackAutoRepeatMode as SmtcRepeat;
use windows::Storage::Streams::IRandomAccessStreamReference;
use windows::Win32::Foundation::ERROR_TIMEOUT;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::RuntimeType;
use windows_future::{AsyncOperationCompletedHandler, IAsyncOperation};

/// How long to wait for more events after the first one.
const SETTLE: Duration = Duration::from_millis(120);
/// The longest to wait for more of them in all.
const MAX_SETTLE: Duration = Duration::from_millis(500);

/// How long to wait before trying again when the players cannot be
/// followed: twice as long each time, up to the maximum.
const RECONNECT_MIN: Duration = Duration::from_secs(1);
const RECONNECT_MAX: Duration = Duration::from_secs(30);

/// How long to wait before reading a track again that could not be read
/// (a player still setting up a new track answers "not ready"), and how
/// many times to try.
const RETRY: Duration = Duration::from_millis(500);
const RETRIES: u32 = 3;

/// The longest to wait for an answer from a player: one that hangs must not
/// hold up the others, nor the flyout's buttons.
const ANSWER_TIME: Duration = Duration::from_secs(2);

/// How often to check that the players can still be followed while nothing
/// happens.
const SERVICE_CHECK: Duration = Duration::from_secs(60);

/// Longest side of the cover art kept in memory, in pixels: the panel shows
/// it at 96 points, so this is enough up to about 3× (scale and display
/// scaling together).
const MAX_COVER_SIDE: u32 = 320;

/// WinRT times count 100 ns ticks; dates count them from 1601.
const TICKS_PER_SECOND: i64 = 10_000_000;
/// Seconds from 1601-01-01 to 1970-01-01 (the Unix epoch).
const SECONDS_1601_TO_1970: i64 = 11_644_473_600;

/// Receives the current track (`None` when no player reports one) and
/// what changed.
type Sink = Box<dyn Fn(Option<NowPlaying>, Change) + Send>;

/// Receives the players there are and the ID of the one followed.
type PlayersSink = Box<dyn Fn(Vec<Player>, Option<String>) + Send>;

/// What the media thread is asked to do.
#[derive(Debug)]
enum Request {
    /// Another player became the current one (or the last one closed).
    SessionChanged,
    /// A player came or went.
    SessionsChanged,
    /// Follow this player (its ID), or Windows' current one (`None`).
    Choose(Option<String>),
    /// The track's title, artist or cover art changed.
    PropertiesChanged,
    /// The player started, paused or stopped, or changed its repeat or
    /// shuffle mode.
    PlaybackChanged,
    /// The position in the track changed other than by playing on (a seek),
    /// or the player reported it again.
    TimelineChanged,
    /// A button of the flyout was clicked.
    Command(Command),
}

/// Sends the flyout's buttons to the current player.
#[derive(Clone, Debug)]
pub struct Media {
    requests: Sender<Request>,
}

impl Media {
    /// Asks the current player to do `command`.
    pub fn command(&self, command: Command) {
        let _ = self.requests.send(Request::Command(command));
    }

    /// Follows the player `choice` (its ID), or Windows' current one.
    pub fn choose(&self, choice: Option<String>) {
        let _ = self.requests.send(Request::Choose(choice));
    }
}

/// Starts following the player `choice` (its ID), or Windows' current one.
pub fn spawn(
    choice: Option<String>,
    sink: impl Fn(Option<NowPlaying>, Change) + Send + 'static,
    players: impl Fn(Vec<Player>, Option<String>) + Send + 'static,
) -> Media {
    let (requests, received) = channel();
    let media = Media {
        requests: requests.clone(),
    };
    let sink: Sink = Box::new(sink);
    let players: PlayersSink = Box::new(players);
    let spawned = std::thread::Builder::new()
        .name("media".into())
        .spawn(move || {
            let mut choice = choice;
            let mut wait = RECONNECT_MIN;
            // Windows may not be ready yet right after signing in.
            while let Err(err) = run(&mut choice, &sink, &players, &requests, &received) {
                log::error!("the media player cannot be followed: {err:#}; trying again");
                std::thread::sleep(wait);
                wait = (wait * 2).min(RECONNECT_MAX);
            }
        });
    if let Err(err) = spawned {
        log::error!("cannot start the media thread: {err}");
    }
    media
}

/// The current player and its event subscriptions.
struct Current {
    session: Session,
    properties_token: i64,
    playback_token: i64,
    timeline_token: i64,
}

impl Drop for Current {
    fn drop(&mut self) {
        // Stop the events of a player that is no longer the current one.
        let _ = self
            .session
            .RemoveMediaPropertiesChanged(self.properties_token);
        let _ = self.session.RemovePlaybackInfoChanged(self.playback_token);
        let _ = self
            .session
            .RemoveTimelinePropertiesChanged(self.timeline_token);
    }
}

/// Follows the player until the app ends.
fn run(
    choice: &mut Option<String>,
    sink: &Sink,
    players_sink: &PlayersSink,
    requests: &Sender<Request>,
    received: &Receiver<Request>,
) -> anyhow::Result<()> {
    // SAFETY: initializes COM for this thread, which lives until the end.
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
        .ok()
        .context("cannot initialize COM")?;
    let manager = SessionManager::RequestAsync()
        .and_then(finish)
        .context("SMTC is not available")?;
    let sender = requests.clone();
    manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
        let _ = sender.send(Request::SessionChanged);
        Ok(())
    }))?;
    let sender = requests.clone();
    manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
        let _ = sender.send(Request::SessionsChanged);
        Ok(())
    }))?;

    let mut names = HashMap::new();
    let mut current = subscribe(&manager, choice.as_deref(), requests);
    let mut listed = (players(&manager, &mut names), current_id(current.as_ref()));
    players_sink(listed.0.clone(), listed.1.clone());
    let mut track = read_track(current.as_ref(), None).unwrap_or_else(|err| {
        log::warn!("cannot read the track: {err}");
        retry_later(requests);
        None
    });
    log::info!("now playing: {track:?}");
    sink(track.clone(), Change::Other);
    let mut changes = Changes::default();
    // Failed reads in a row, for giving up after a few.
    let mut failed = 0;

    loop {
        let first = match received.recv_timeout(SERVICE_CHECK) {
            Ok(first) => first,
            Err(RecvTimeoutError::Timeout) => {
                // Without the Windows service behind it there are no events
                // either; the caller connects again.
                manager
                    .GetSessions()
                    .context("the connection to SMTC is gone")?;
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        };
        // Gather what arrives meanwhile; carry out commands at once.
        let (mut session, mut properties, mut playback) = (false, false, false);
        let mut next = Some(first);
        // A player that reports all the time must not keep this waiting.
        let settled = Instant::now() + MAX_SETTLE;
        while let Some(request) = next.take() {
            match request {
                Request::SessionChanged | Request::SessionsChanged => session = true,
                Request::Choose(chosen) => {
                    log::info!("player chosen: {chosen:?}");
                    *choice = chosen;
                    session = true;
                }
                Request::PropertiesChanged => properties = true,
                Request::PlaybackChanged | Request::TimelineChanged => playback = true,
                Request::Command(command) => {
                    send_command(current.as_ref(), command);
                    // Read the state back once the player has carried it
                    // out: some players report neither a seek nor a new
                    // repeat mode on their own.
                    playback = true;
                }
            }
            let wait = SETTLE.min(settled.saturating_duration_since(Instant::now()));
            if wait.is_zero() {
                break;
            }
            next = match received.recv_timeout(wait) {
                Ok(request) => Some(request),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            };
        }

        let followed = current_id(current.as_ref());
        if session {
            current = subscribe(&manager, choice.as_deref(), requests);
            let now = (players(&manager, &mut names), current_id(current.as_ref()));
            if now != listed {
                players_sink(now.0.clone(), now.1.clone());
                listed = now;
            }
        }
        let new = if session || properties {
            read_track(current.as_ref(), None)
        } else if playback {
            // Only the state or the position changed: keep the title and
            // the cover art.
            read_track(current.as_ref(), track.as_ref())
        } else {
            continue; // Only commands.
        };
        let new = match new {
            Ok(new) => {
                failed = 0;
                new
            }
            // What is shown stays (a moment of "nothing playing", and the
            // same track coming back as a new one, would only flicker).
            Err(err) => {
                failed += 1;
                if failed <= RETRIES {
                    log::info!("cannot read the track yet ({err}); trying again");
                    retry_later(requests);
                } else {
                    log::warn!("cannot read the track: {err}");
                    // The next event gets its own attempts.
                    failed = 0;
                }
                continue;
            }
        };
        if new == track {
            continue;
        }
        let switched = followed != current_id(current.as_ref());
        let change = changes.next(track.as_ref(), new.as_ref(), switched);
        // The position changes on every seek and with some players every
        // second: not worth a line of its own.
        if change != Change::Other || !same_but_timeline(track.as_ref(), new.as_ref()) {
            log::info!("now playing ({change:?}): {new:?}");
        }
        track = new;
        sink(track.clone(), change);
    }
}

/// Waits for the result of `operation`, for [`ANSWER_TIME`] at most.
fn finish<T>(operation: IAsyncOperation<T>) -> windows::core::Result<T>
where
    T: RuntimeType + 'static,
{
    let (done, finished) = channel();
    // Called at once if the operation is finished already.
    operation.SetCompleted(&AsyncOperationCompletedHandler::new(move |_, _| {
        let _ = done.send(());
        Ok(())
    }))?;
    if finished.recv_timeout(ANSWER_TIME).is_err() {
        let _ = operation.Cancel();
        return Err(windows::core::Error::new(
            ERROR_TIMEOUT.to_hresult(),
            "no answer in time",
        ));
    }
    operation.GetResults()
}

/// Whether the two differ in their timeline at most.
fn same_but_timeline(old: Option<&NowPlaying>, new: Option<&NowPlaying>) -> bool {
    match (old, new) {
        (Some(old), Some(new)) => {
            let old = NowPlaying {
                timeline: None,
                ..old.clone()
            };
            old == NowPlaying {
                timeline: None,
                ..new.clone()
            }
        }
        (old, new) => old.is_none() && new.is_none(),
    }
}

/// The players there are (one per app), with their names (looked up once
/// each, in `names`).
fn players(manager: &SessionManager, names: &mut HashMap<String, String>) -> Vec<Player> {
    let Ok(sessions) = manager.GetSessions() else {
        return Vec::new();
    };
    let mut players: Vec<Player> = Vec::new();
    for session in sessions {
        let Ok(id) = session
            .SourceAppUserModelId()
            .map(|id| id.to_string_lossy())
        else {
            continue;
        };
        if id.is_empty() || players.iter().any(|player| player.id == id) {
            continue;
        }
        let name = names
            .entry(id.clone())
            .or_insert_with(|| display_name(&id))
            .clone();
        players.push(Player { id, name });
    }
    // In a steady order, whatever order Windows lists them in.
    players.sort_by_key(|player| player.name.to_lowercase());
    players
}

/// The players there are now, for a process that does not follow them
/// (the settings window). On a thread of its own, with COM of its own (the
/// window's thread sets COM up differently later).
pub fn list() -> Vec<Player> {
    let listed = std::thread::Builder::new()
        .name("players".into())
        .spawn(|| {
            // SAFETY: initializes COM for this short-lived thread.
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            match SessionManager::RequestAsync().and_then(finish) {
                Ok(manager) => players(&manager, &mut HashMap::new()),
                Err(err) => {
                    log::warn!("cannot list the players: {err}");
                    Vec::new()
                }
            }
        });
    listed
        .ok()
        .and_then(|thread| thread.join().ok())
        .unwrap_or_default()
}

/// The ID of the player followed.
fn current_id(current: Option<&Current>) -> Option<String> {
    current
        .and_then(|current| current.session.SourceAppUserModelId().ok())
        .map(|id| id.to_string_lossy())
}

/// The name Windows shows for the app `id`: its entry in the Start menu's
/// list of apps (which knows desktop apps such as Edge, "MSEdge", by the
/// same ID), else the app information of a Store app, else one made from
/// the ID.
fn display_name(id: &str) -> String {
    start_menu_name(id)
        .or_else(|| {
            AppInfo::GetFromAppUserModelId(&windows::core::HSTRING::from(id))
                .and_then(|info| info.DisplayInfo())
                .and_then(|display| display.DisplayName())
                .map(|name| name.to_string_lossy())
                .ok()
        })
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| name_from_id(id))
}

/// The name of the app `id` in the Start menu's list of apps
/// (`shell:AppsFolder`). Needs COM on the calling thread.
fn start_menu_name(id: &str) -> Option<String> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{IShellItem, SHCreateItemFromParsingName, SIGDN_NORMALDISPLAY};
    let path = windows::core::HSTRING::from(format!(r"shell:AppsFolder\{id}"));
    // SAFETY: a shell item of a path that lives through the call; the name
    // it gives is copied, then freed as the shell asks.
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&path, None).ok()?;
        let name = item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?;
        let text = name.to_string().ok();
        CoTaskMemFree(Some(name.0 as *const _));
        text
    }
}

/// A name made from an app's ID: the part after "!" of a Store app's,
/// without ".exe" ("Spotify.exe" → "Spotify").
fn name_from_id(id: &str) -> String {
    let name = id.rsplit('!').next().unwrap_or(id);
    let name = match name.len().checked_sub(4) {
        Some(stem) if name.is_char_boundary(stem) && name[stem..].eq_ignore_ascii_case(".exe") => {
            &name[..stem]
        }
        _ => name,
    };
    name.to_owned()
}

/// The session of the player `choice` (its ID, case aside), or Windows'
/// current one.
fn session_for(manager: &SessionManager, choice: Option<&str>) -> Option<Session> {
    let Some(choice) = choice else {
        return manager.GetCurrentSession().ok();
    };
    manager.GetSessions().ok()?.into_iter().find(|session| {
        session
            .SourceAppUserModelId()
            .is_ok_and(|id| id.to_string_lossy().eq_ignore_ascii_case(choice))
    })
}

/// Subscribes to the events of the player followed, if it is there.
fn subscribe(
    manager: &SessionManager,
    choice: Option<&str>,
    requests: &Sender<Request>,
) -> Option<Current> {
    let session = session_for(manager, choice)?;
    let app = session.SourceAppUserModelId().unwrap_or_default();
    log::info!("current player: {app}");
    let sender = requests.clone();
    let properties = session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
        let _ = sender.send(Request::PropertiesChanged);
        Ok(())
    }));
    let sender = requests.clone();
    let playback = session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
        let _ = sender.send(Request::PlaybackChanged);
        Ok(())
    }));
    let sender = requests.clone();
    let timeline = session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
        let _ = sender.send(Request::TimelineChanged);
        Ok(())
    }));
    match (properties, playback, timeline) {
        (Ok(properties_token), Ok(playback_token), Ok(timeline_token)) => Some(Current {
            session,
            properties_token,
            playback_token,
            timeline_token,
        }),
        (properties, playback, timeline) => {
            log::warn!("cannot follow {app}: {properties:?}, {playback:?}, {timeline:?}");
            None
        }
    }
}

/// The playback state, repeat mode and shuffle of the player.
struct Playback {
    status: PlaybackStatus,
    repeat: Option<RepeatMode>,
    shuffle: Option<bool>,
    accepts: Accepts,
    seekable: bool,
    /// The speed it plays at.
    rate: f32,
}

/// Reads the playback state; the repeat mode and shuffle only where the
/// player can change them.
fn read_playback(session: &Session) -> Playback {
    let info: Option<PlaybackInfo> = session.GetPlaybackInfo().ok();
    let status = info
        .as_ref()
        .and_then(|info| info.PlaybackStatus().ok())
        .map(|status| match status {
            SmtcStatus::Playing => PlaybackStatus::Playing,
            SmtcStatus::Paused => PlaybackStatus::Paused,
            _ => PlaybackStatus::Stopped,
        })
        .unwrap_or_default();
    let controls = info.as_ref().and_then(|info| info.Controls().ok());
    let enabled = |is_enabled: fn(&_) -> windows::core::Result<bool>| {
        controls
            .as_ref()
            .is_some_and(|controls| is_enabled(controls).unwrap_or(false))
    };
    let repeat = enabled(|c| c.IsRepeatEnabled()).then(|| {
        info.as_ref()
            .and_then(|info| info.AutoRepeatMode().and_then(|mode| mode.Value()).ok())
            .map_or(RepeatMode::Off, |mode| match mode {
                SmtcRepeat::Track => RepeatMode::Track,
                SmtcRepeat::List => RepeatMode::List,
                _ => RepeatMode::Off,
            })
    });
    let shuffle = enabled(|c| c.IsShuffleEnabled()).then(|| {
        info.as_ref()
            .and_then(|info| info.IsShuffleActive().and_then(|on| on.Value()).ok())
            .unwrap_or(false)
    });
    // A player that does not tell (or tells nothing at all) is taken to
    // accept them.
    let accepts = match &controls {
        Some(_) => Accepts {
            previous: enabled(|c| c.IsPreviousEnabled()),
            play_pause: enabled(|c| c.IsPlayPauseToggleEnabled())
                || enabled(|c| c.IsPlayEnabled())
                || enabled(|c| c.IsPauseEnabled()),
            next: enabled(|c| c.IsNextEnabled()),
        },
        None => Accepts::default(),
    };
    Playback {
        status,
        repeat,
        shuffle,
        accepts,
        seekable: enabled(|c| c.IsPlaybackPositionEnabled()),
        rate: playback_rate(
            info.as_ref()
                .and_then(|info| info.PlaybackRate().and_then(|rate| rate.Value()).ok()),
        ),
    }
}

/// Reads the position and the length of the track, if the player tells
/// them (a live stream has no length).
fn read_timeline(session: &Session, seekable: bool, rate: f32) -> Option<Timeline> {
    let timeline = session.GetTimelineProperties().ok()?;
    let start = timeline.StartTime().ok()?.Duration;
    let end = timeline.EndTime().ok()?.Duration;
    let position = timeline.Position().ok()?.Duration;
    if end <= start {
        return None;
    }
    let length = duration_from_ticks(end.saturating_sub(start));
    if length > MAX_TRACK_LENGTH {
        return None;
    }
    // The player reports the position as of some moment, which can be a
    // while ago; a date that makes no sense counts as now.
    let now = Instant::now();
    let updated = timeline
        .LastUpdatedTime()
        .ok()
        .and_then(age)
        .filter(|age| *age <= length)
        .and_then(|age| now.checked_sub(age))
        .unwrap_or(now);
    Some(Timeline {
        position: duration_from_ticks(position - start).min(length),
        updated,
        length,
        seekable,
        rate,
    })
}

/// How long ago `date` was, or `None` if it is in the future.
fn age(date: DateTime) -> Option<Duration> {
    let since_1970 = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
    let now = (since_1970.as_secs() as i64 + SECONDS_1601_TO_1970) * TICKS_PER_SECOND
        + i64::from(since_1970.subsec_nanos() / 100);
    let ticks = now - date.UniversalTime;
    (ticks >= 0).then(|| duration_from_ticks(ticks))
}

/// A WinRT duration (100 ns ticks; negative counts as zero).
fn duration_from_ticks(ticks: i64) -> Duration {
    Duration::from_nanos(u64::try_from(ticks).unwrap_or(0).saturating_mul(100))
}

/// Asks the media thread to read the track again in a moment.
fn retry_later(requests: &Sender<Request>) {
    let requests = requests.clone();
    let spawned = std::thread::Builder::new()
        .name("media-retry".into())
        .spawn(move || {
            std::thread::sleep(RETRY);
            let _ = requests.send(Request::PropertiesChanged);
        });
    if let Err(err) = spawned {
        log::warn!("cannot read the track again later: {err}");
    }
}

/// Reads the current track (`None`: no player). With `known`, only the
/// playback state and the position are read, and the title, artist and
/// cover art are copied from it. Fails when the player cannot tell its
/// track now.
fn read_track(
    current: Option<&Current>,
    known: Option<&NowPlaying>,
) -> windows::core::Result<Option<NowPlaying>> {
    let Some(current) = current else {
        return Ok(None);
    };
    let session = &current.session;
    let Playback {
        status,
        repeat,
        shuffle,
        accepts,
        seekable,
        rate,
    } = read_playback(session);
    let timeline = read_timeline(session, seekable, rate);
    if let Some(known) = known {
        return Ok(Some(NowPlaying {
            status,
            timeline,
            repeat,
            shuffle,
            accepts,
            ..known.clone()
        }));
    }
    let properties = session.TryGetMediaPropertiesAsync().and_then(finish)?;
    let text = |value: windows::core::Result<windows::core::HSTRING>| {
        value.map(|s| s.to_string_lossy()).unwrap_or_default()
    };
    let cover = properties.Thumbnail().ok().and_then(|reference| {
        read_cover(&reference)
            .inspect_err(|err| log::warn!("cannot read the cover art: {err:#}"))
            .ok()
    });
    Ok(Some(NowPlaying {
        title: text(properties.Title()),
        artist: text(properties.Artist()),
        status,
        cover: cover.map(Arc::new),
        timeline,
        repeat,
        shuffle,
        accepts,
    }))
}

/// Decodes cover art (any format Windows reads) and scales it down.
fn read_cover(reference: &IRandomAccessStreamReference) -> anyhow::Result<Cover> {
    let stream = finish(reference.OpenReadAsync()?)?;
    let decoder = finish(BitmapDecoder::CreateAsync(&stream)?)?;
    let (width, height) = (decoder.PixelWidth()?, decoder.PixelHeight()?);
    anyhow::ensure!(width > 0 && height > 0, "empty image");
    let shrink = (MAX_COVER_SIDE as f32 / width.max(height) as f32).min(1.0);
    let scaled = |side: u32| ((side as f32 * shrink).round() as u32).max(1);
    let (width, height) = (scaled(width), scaled(height));
    let transform = BitmapTransform::new()?;
    transform.SetScaledWidth(width)?;
    transform.SetScaledHeight(height)?;
    transform.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
    let pixels = finish(decoder.GetPixelDataTransformedAsync(
        BitmapPixelFormat::Rgba8,
        BitmapAlphaMode::Premultiplied,
        &transform,
        ExifOrientationMode::IgnoreExifOrientation,
        ColorManagementMode::DoNotColorManage,
    )?)?;
    Ok(Cover {
        width,
        height,
        rgba: pixels.DetachPixelData()?.to_vec(),
    })
}

/// Asks the current player to carry out a button's command.
fn send_command(current: Option<&Current>, command: Command) {
    let Some(current) = current else {
        log::info!("no player for {command:?}");
        return;
    };
    let session = &current.session;
    let operation = match command {
        Command::Previous => session.TrySkipPreviousAsync(),
        Command::TogglePlayPause => session.TryTogglePlayPauseAsync(),
        Command::Next => session.TrySkipNextAsync(),
        Command::Seek(position) => {
            // Positions count from the timeline's start, which is usually 0.
            let start = session
                .GetTimelineProperties()
                .and_then(|timeline| timeline.StartTime())
                .map_or(0, |start| start.Duration);
            let ticks = i64::try_from(position.as_nanos() / 100).unwrap_or(i64::MAX);
            session.TryChangePlaybackPositionAsync(start.saturating_add(ticks))
        }
        Command::SetRepeat(mode) => session.TryChangeAutoRepeatModeAsync(match mode {
            RepeatMode::Off => SmtcRepeat::None,
            RepeatMode::Track => SmtcRepeat::Track,
            RepeatMode::List => SmtcRepeat::List,
        }),
        Command::SetShuffle(on) => session.TryChangeShuffleActiveAsync(on),
        Command::SetVolume(_)
        | Command::ToggleMute
        | Command::Pin(_)
        | Command::Close
        | Command::StartMove
        | Command::OpenSettings
        | Command::ChoosePlayer(_)
        | Command::Expand => {
            log::warn!("{command:?} is not for the player");
            return;
        }
    };
    match operation.and_then(finish) {
        Ok(true) => log::info!("sent {command:?} to the player"),
        Ok(false) => log::info!("the player refused {command:?}"),
        Err(err) => log::warn!("cannot send {command:?}: {err}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_made_from_app_ids() {
        assert_eq!(name_from_id("Spotify.exe"), "Spotify");
        assert_eq!(name_from_id("Chrome"), "Chrome");
        assert_eq!(
            name_from_id("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"),
            "Microsoft.ZuneMusic"
        );
        assert_eq!(name_from_id("PLAYER.EXE"), "PLAYER");
        assert_eq!(name_from_id(".exe"), "");
    }
}
