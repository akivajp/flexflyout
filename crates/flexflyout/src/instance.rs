//! One process of each kind per user session: the flyout (the app itself)
//! and the settings window. A process finds out here whether another one of
//! its kind runs already, and the caller hands over to that one.
//!
//! Windows: a named mutex in the session's namespace. Linux: a lock on a
//! file in the user's runtime folder. Either is released when the process
//! ends, also when it is killed, so a crash never blocks the next start.
//!
//! A process that cannot go on (the graphics device is gone, say) can also
//! start itself again from here, in its own place ([`relaunch`]).

use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// What a process is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The flyout.
    Flyout,
    /// The settings window (`--settings`).
    Settings,
}

/// Whether no other process of `kind` runs in this session. If none does,
/// this process is the one from now on, until it ends. When that cannot be
/// told (no mutex, no lock file), it counts as the first: running twice is
/// the lesser evil than not running.
pub fn claim(kind: Kind) -> bool {
    os::claim(kind)
}

/// When the process started, near enough.
static STARTED: OnceLock<Instant> = OnceLock::new();

/// The option a process started by [`relaunch`] gets.
const RELAUNCHED: &str = "--relaunched";

/// Notes the start, for [`relaunch`].
pub fn started() {
    let _ = STARTED.set(Instant::now());
}

/// Starts this program again with the same options, to take over from this
/// process, which must end right after. Returns whether it did: not when
/// this process has not run for `min_run`, as one that fails right away
/// would do so forever. (On Linux the new program replaces this one, and
/// this returns only if it did not.)
pub fn relaunch(min_run: Duration) -> bool {
    let ran = STARTED.get().map_or(Duration::ZERO, Instant::elapsed);
    if ran < min_run {
        log::warn!("not starting again after only {ran:?}");
        return false;
    }
    #[cfg(target_os = "linux")]
    let exe = crate::platform::linux::desktop::current_exe();
    #[cfg(not(target_os = "linux"))]
    let exe = std::env::current_exe();
    let options = std::env::args_os().skip(1).filter(|arg| arg != RELAUNCHED);
    // The new process must not find this one still running.
    os::release();
    let started = exe.and_then(|exe| {
        let mut command = std::process::Command::new(exe);
        command.args(options).arg(RELAUNCHED);
        #[cfg(target_os = "linux")]
        {
            // The same process goes on, for the session manager that
            // started it (systemd ends what a service leaves behind).
            use std::os::unix::process::CommandExt as _;
            log::warn!("starting again");
            crate::platform::linux::desktop::clean_environment(&mut command);
            log::logger().flush();
            Err::<std::process::Child, _>(command.exec())
        }
        #[cfg(not(target_os = "linux"))]
        command.spawn()
    });
    match started {
        Ok(child) => {
            log::warn!("started again as process {}", child.id());
            true
        }
        Err(err) => {
            log::error!("cannot start again: {err}");
            false
        }
    }
}

#[cfg(windows)]
mod os {
    use std::sync::{Mutex, PoisonError};

    use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::core::w;

    use super::Kind;

    /// The mutexes, as plain numbers (a `HANDLE` is not `Send`), kept open
    /// until the process ends or gives its place up.
    static HELD: Mutex<Vec<isize>> = Mutex::new(Vec::new());

    /// Gives the claims up.
    pub fn release() {
        let mut held = HELD.lock().unwrap_or_else(PoisonError::into_inner);
        for handle in held.drain(..) {
            // SAFETY: a handle opened by `claim`, closed once.
            let _ = unsafe { CloseHandle(HANDLE(handle as *mut _)) };
        }
    }

    pub fn claim(kind: Kind) -> bool {
        // The settings window's name is the one it has always had, so that
        // versions find each other.
        let name = match kind {
            Kind::Flyout => w!("Local\\FlexFlyout"),
            Kind::Settings => w!("Local\\FlexFlyoutSettings"),
        };
        // SAFETY: creates or opens a named mutex. Windows closes the handle
        // when the process ends (also if it is killed).
        let created = unsafe { CreateMutexW(None, false, name) };
        // SAFETY: reads this thread's last error, set by the call above.
        let existed = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        match created {
            Ok(handle) => {
                HELD.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(handle.0 as isize);
                !existed
            }
            Err(_) => true,
        }
    }
}

#[cfg(target_os = "linux")]
mod os {
    use std::fs::{File, TryLockError};
    use std::path::PathBuf;
    use std::sync::{Mutex, PoisonError};

    use super::Kind;

    /// The lock files, held open (and so locked) until the process ends.
    static HELD: Mutex<Vec<File>> = Mutex::new(Vec::new());

    /// Gives the claims up.
    pub fn release() {
        HELD.lock().unwrap_or_else(PoisonError::into_inner).clear();
    }

    pub fn claim(kind: Kind) -> bool {
        // The settings window's file is the one it has always had.
        let name = match kind {
            Kind::Flyout => "flexflyout.lock",
            Kind::Settings => "flexflyout-settings.lock",
        };
        let dir = std::env::var_os("XDG_RUNTIME_DIR")
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let Ok(file) = File::create(dir.join(name)) else {
            return true;
        };
        match file.try_lock() {
            Ok(()) => {
                HELD.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(file);
                true
            }
            Err(TryLockError::WouldBlock) => false,
            // A file system without locks: as if there were no file.
            Err(TryLockError::Error(_)) => true,
        }
    }
}
