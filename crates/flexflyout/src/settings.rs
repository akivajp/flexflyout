//! The settings file on disk: where it is, reading it with the problems
//! logged, and noticing when it changes.
//!
//! A file that cannot be read never stops the app: at the start the defaults
//! are used, and later the settings in use are kept, with the reason in the
//! log either way.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::{Duration, SystemTime};

use flexflyout_core::Config;
use flexflyout_core::config::{Display, Error};

/// How often the file is checked for changes.
const WATCH_INTERVAL: Duration = Duration::from_secs(1);

/// When to try again to write a change that could not be written: another
/// program may hold the file for a moment (a virus scanner, a sync tool),
/// and Windows does not let it be replaced then.
const SAVE_RETRY: Duration = Duration::from_secs(1);

/// How many times to try before giving up on a change.
const SAVE_TRIES: u32 = 60;

/// How long the app may wait at its end for changes to be written.
#[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))]
pub const SAVE_AT_END: Duration = Duration::from_secs(2);

/// Default place of the settings: `%APPDATA%\flexflyout\config.toml` on
/// Windows, `$XDG_CONFIG_HOME/flexflyout/config.toml` (or `~/.config/...`)
/// elsewhere. From the Microsoft Store (an MSIX package), the package's
/// own folder instead: `%APPDATA%` would be redirected into a copy that
/// Notepad, opened from the tray, cannot see.
pub fn default_file() -> PathBuf {
    #[cfg(windows)]
    if let Some(folder) = crate::platform::windows::package::local_state() {
        return folder.join("config.toml");
    }
    let base = std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME").filter(|dir| !dir.is_empty()))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .unwrap_or_else(std::env::temp_dir);
    base.join("flexflyout").join("config.toml")
}

/// Reads the settings at the start, after writing the commented default
/// file if there is none yet. Falls back to the defaults. Also tells
/// whether this is the very first start (the default file was written
/// just now).
pub fn load_at_start(path: &Path) -> (Config, bool) {
    let first = match Config::write_default_if_missing(path) {
        Ok(true) => {
            log::info!("wrote the default settings to {}", path.display());
            true
        }
        Ok(false) => false,
        Err(err) => {
            log::warn!(
                "cannot write the default settings to {}: {err}",
                path.display()
            );
            false
        }
    };
    let config = read(path).unwrap_or_else(|err| {
        log::error!("{}: {err}; using the default settings", path.display());
        Config::default()
    });
    (config, first)
}

/// The language to show the texts in: the command line's, else the
/// settings', else `None` for the system's.
pub fn language(command_line: Option<&str>, config: &Config) -> Option<String> {
    command_line
        .or_else(|| config.general.language())
        .map(str::to_owned)
}

/// Whether the flyout shows itself when the settings change from `old` to
/// `new`, as a preview. Not when only the player changed: that is chosen on
/// the flyout itself, which must not come back for it after it was closed.
/// Settings read again without a change (from the tray menu) do show it,
/// as the answer.
#[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))]
pub fn worth_showing(old: &Config, new: &Config) -> bool {
    if old == new {
        return true;
    }
    let mut same_player = new.clone();
    same_player.general.player.clone_from(&old.general.player);
    *old != same_player
}

/// Asks the watching thread to read the settings at once.
#[derive(Clone, Debug)]
// Unused where FlexFlyout has no host yet (only Windows and Linux do).
#[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))]
pub struct Reload(Sender<()>);

#[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))]
impl Reload {
    /// Reads the settings now, even if the file looks unchanged.
    pub fn now(&self) {
        let _ = self.0.send(());
    }
}

/// Calls `on_change` on a thread of its own with the new settings every
/// time the file is saved and can be read, or when asked through the
/// returned [`Reload`].
#[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))]
pub fn watch(path: PathBuf, mut on_change: impl FnMut(Config) + Send + 'static) -> Reload {
    let (reload, requests) = channel();
    let spawned = thread::Builder::new()
        .name("settings".to_owned())
        .spawn(move || {
            let mut seen = stamp(&path);
            // Whether the last attempt could not read the file at all.
            let mut unreadable = false;
            loop {
                let asked = match requests.recv_timeout(WATCH_INTERVAL) {
                    Ok(()) => true,
                    Err(RecvTimeoutError::Timeout) => false,
                    // No one can ask any more: keep watching the file at the
                    // same pace (the receive no longer waits).
                    Err(RecvTimeoutError::Disconnected) => {
                        thread::sleep(WATCH_INTERVAL);
                        false
                    }
                };
                let now = stamp(&path);
                // A missing file keeps the settings in use: it may be in the
                // middle of being replaced by an editor.
                if !asked && (now.is_none() || now == seen) {
                    continue;
                }
                match read(&path) {
                    Ok(config) => {
                        log::info!("settings reloaded from {}", path.display());
                        (seen, unreadable) = (now, false);
                        on_change(config);
                    }
                    // Another program holds it for a moment (a virus scanner,
                    // a sync tool): tried again, with one line in the log.
                    Err(err @ Error::Io(_)) => {
                        if !unreadable {
                            log::warn!("{}: {err}; trying again", path.display());
                        }
                        unreadable = true;
                    }
                    // A mistake in it stays until it is saved again.
                    Err(err) => {
                        log::error!("{}: {err}", path.display());
                        (seen, unreadable) = (now, false);
                    }
                }
            }
        });
    if let Err(err) = spawned {
        log::warn!("cannot watch the settings for changes: {err}");
    }
    Reload(reload)
}

/// Changes the settings that a change made on the flyout is about.
type Edit = Box<dyn Fn(&mut Config) + Send>;

/// Writes the changes made on the flyout itself (the player chosen, the
/// place it was dragged to) to the settings file, on a thread of its own:
/// the disk may take its time, which the flyout must not wait for. A change
/// that cannot be written is tried again for a while.
#[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))]
pub struct Saver {
    /// What to write, with what it is for the log.
    edits: Sender<(&'static str, Edit)>,
    /// Closed when the thread has ended.
    ended: Receiver<()>,
}

#[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))]
impl Saver {
    /// Starts the thread that writes to the file at `path`.
    pub fn new(path: PathBuf) -> Self {
        Self::with_retry(path, SAVE_RETRY, SAVE_TRIES)
    }

    fn with_retry(path: PathBuf, retry: Duration, tries: u32) -> Self {
        let (edits, received) = channel();
        let (running, ended) = channel();
        let spawned = thread::Builder::new()
            .name("settings-save".to_owned())
            .spawn(move || {
                let _running: Sender<()> = running;
                write_edits(&path, &received, retry, tries);
            });
        if let Err(err) = spawned {
            log::error!("changes made on the flyout cannot be saved: {err}");
        }
        Self { edits, ended }
    }

    /// Writes what `edit` changes in the settings. Only that: it is applied
    /// to the settings in the file at the time, which may have been changed
    /// elsewhere. `what` names it in the log.
    fn save(&self, what: &'static str, edit: impl Fn(&mut Config) + Send + 'static) {
        if self.edits.send((what, Box::new(edit))).is_err() {
            log::error!("cannot save {what}: the thread that does has ended");
        }
    }

    /// Remembers the place in `display`, where the flyout was dragged to
    /// (not the rest of it, such as the size).
    pub fn save_place(&self, display: &Display) {
        let place = display.clone();
        self.save("the place", move |config| {
            config.display.monitor = place.monitor;
            config.display.anchor = place.anchor;
            config.display.offset_x = place.offset_x;
            config.display.offset_y = place.offset_y;
        });
    }

    /// Remembers the player chosen on the flyout, `player`.
    pub fn save_player(&self, player: &str) {
        let player = player.to_owned();
        self.save("the player chosen", move |config| {
            config.general.player.clone_from(&player);
        });
    }

    /// Waits until everything is written, but no longer than `limit`: for
    /// when the app ends.
    pub fn finish(self, limit: Duration) {
        let Self { edits, ended } = self;
        drop(edits);
        if ended.recv_timeout(limit) == Err(RecvTimeoutError::Timeout) {
            log::error!("ending with changes to the settings that could not be saved");
        }
    }
}

/// Writes the edits received to the file at `path`, in order, until there
/// can be no more of them.
fn write_edits(
    path: &Path,
    received: &Receiver<(&'static str, Edit)>,
    retry: Duration,
    tries: u32,
) {
    // Not written yet, and how many times that was tried.
    let mut waiting: Vec<(&'static str, Edit)> = Vec::new();
    let mut tried = 0;
    let mut open = true;
    while open || !waiting.is_empty() {
        let next = if !open {
            thread::sleep(retry);
            None
        } else if waiting.is_empty() {
            received.recv().map_err(|_| open = false).ok()
        } else {
            match received.recv_timeout(retry) {
                Ok(edit) => Some(edit),
                Err(RecvTimeoutError::Timeout) => None,
                // One more try at once, then at the usual pace.
                Err(RecvTimeoutError::Disconnected) => {
                    open = false;
                    None
                }
            }
        };
        if let Some(edit) = next {
            waiting.push(edit);
            tried = 0;
        }
        if waiting.is_empty() {
            continue;
        }
        let what = || waiting.iter().map(|edit| edit.0).collect::<Vec<_>>();
        tried += 1;
        match write(path, &waiting) {
            Ok(()) => log::info!("saved: {}", what().join(", ")),
            // A mistake in the file stays until someone corrects it.
            Err(err) if tried >= tries || matches!(err, Error::Parse(_)) => {
                log::error!("cannot save {}: {err}", what().join(", "));
            }
            Err(err) => {
                if tried == 1 {
                    log::warn!("cannot save {}: {err}; trying again", what().join(", "));
                }
                continue;
            }
        }
        waiting.clear();
    }
}

/// Applies `edits` to the settings in the file at `path`.
fn write(path: &Path, edits: &[(&'static str, Edit)]) -> Result<(), Error> {
    let before = match Config::load(path) {
        Ok(loaded) => loaded.config,
        // Written with the commented defaults then.
        Err(Error::Io(err)) if err.kind() == std::io::ErrorKind::NotFound => Config::default(),
        Err(err) => return Err(err),
    };
    let mut after = before.clone();
    for (_, edit) in edits {
        edit(&mut after);
    }
    if after == before {
        return Ok(());
    }
    after.save(path, &before)
}

/// What tells that the file changed: its modification time and size (the
/// size catches two saves within the timer resolution of the file system).
fn stamp(path: &Path) -> Option<(SystemTime, u64)> {
    let metadata = std::fs::metadata(path).ok()?;
    Some((metadata.modified().ok()?, metadata.len()))
}

/// Reads the settings and logs what is wrong with them but does not stop
/// them from being used.
fn read(path: &Path) -> Result<Config, Error> {
    let loaded = Config::load(path)?;
    for warning in &loaded.warnings {
        log::warn!("{}: {warning}", path.display());
    }
    log::info!("settings: {:?}", loaded.config);
    Ok(loaded.config)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own for the test `name`, empty.
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("flexflyout-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    const LIMIT: Duration = Duration::from_secs(20);

    #[test]
    fn a_change_is_saved_once_the_file_can_be_used_again() {
        let dir = folder("saver-held");
        let file = dir.join("config.toml");
        // Not text: reading fails, as while another program holds the file.
        std::fs::write(&file, b"\xff\xfe").unwrap();
        let saver = Saver::with_retry(file.clone(), Duration::from_millis(10), u32::MAX);
        saver.save("the player", |config| {
            config.general.player = "vlc".to_owned();
        });
        saver.save("the place", |config| config.display.offset_x = 70);
        thread::sleep(Duration::from_millis(50));
        assert_eq!(std::fs::read(&file).unwrap(), b"\xff\xfe");
        // Readable again (put in place in one step, as it is being read).
        // What else is in it stays.
        let whole = dir.join("whole");
        std::fs::write(&whole, "# mine\n[display]\noffset_y = 30\n").unwrap();
        std::fs::rename(&whole, &file).unwrap();
        // Also when the app ends right then.
        saver.finish(LIMIT);
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("# mine"), "{text}");
        let config = Config::load(&file).unwrap().config;
        assert_eq!(config.general.player, "vlc");
        assert_eq!((config.display.offset_x, config.display.offset_y), (70, 30));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_change_is_given_up_after_a_while() {
        let dir = folder("saver-gives-up");
        let file = dir.join("config.toml");
        for contents in [&b"\xff\xfe"[..], b"not = [valid"] {
            std::fs::write(&file, contents).unwrap();
            let saver = Saver::with_retry(file.clone(), Duration::from_millis(1), 3);
            saver.save("the place", |config| config.display.offset_x = 70);
            let Saver { edits, ended } = saver;
            drop(edits);
            assert_eq!(
                ended.recv_timeout(LIMIT),
                Err(RecvTimeoutError::Disconnected)
            );
            assert_eq!(std::fs::read(&file).unwrap(), contents);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_last_of_two_changes_counts_and_a_missing_file_is_made() {
        let dir = folder("saver-order");
        let file = dir.join("config.toml");
        let default = Config::default().display.offset_x;
        let saver = Saver::new(file.clone());
        saver.save("the place", |config| config.display.offset_x = 70);
        // Dragged back to where it was.
        saver.save("the place", move |config| config.display.offset_x = default);
        saver.save("the place", |config| config.display.offset_y = 30);
        saver.finish(LIMIT);
        let display = Config::load(&file).unwrap().config.display;
        assert_eq!((display.offset_x, display.offset_y), (default, 30));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn choosing_a_player_does_not_bring_the_flyout_up() {
        let old = Config::default();
        let mut new = old.clone();
        new.general.player = "spotify".to_owned();
        assert!(!worth_showing(&old, &new));
        new.display.offset_x += 1;
        assert!(worth_showing(&old, &new));
        assert!(worth_showing(&old, &old));
    }
}
