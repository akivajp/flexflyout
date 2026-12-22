//! Console handling for a GUI binary.
//!
//! On Windows, release builds use the GUI subsystem: Explorer starts them
//! without a console window, but they also have no stdout/stderr. When
//! started from a terminal, the parent's console is attached so that
//! `--help`, `--version` and error messages still appear there; otherwise
//! errors are shown in a message box. Elsewhere this module just prints.

#[cfg(windows)]
use std::sync::atomic::{AtomicBool, Ordering};

/// Whether a console is available for printing (Windows only).
#[cfg(windows)]
static HAS_CONSOLE: AtomicBool = AtomicBool::new(false);

/// Attaches to the console of the parent process (a terminal), if any.
#[cfg(windows)]
pub fn attach_parent() {
    use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole, GetConsoleWindow};
    // SAFETY: plain Win32 calls without pointers.
    let attached = unsafe {
        // Debug builds are console applications and already have one.
        !GetConsoleWindow().is_invalid() || AttachConsole(ATTACH_PARENT_PROCESS).is_ok()
    };
    HAS_CONSOLE.store(attached, Ordering::Relaxed);
}

/// Lets go of the terminal's console: Windows would end this process along
/// with it (when the terminal is closed, or on Ctrl+C), without bringing
/// back what it changed. Errors are shown in a message box from now on.
#[cfg(windows)]
pub fn detach() {
    // A debug build has a console of its own, which shows its output.
    if !cfg!(debug_assertions) && HAS_CONSOLE.swap(false, Ordering::Relaxed) {
        // SAFETY: a plain Win32 call.
        if let Err(err) = unsafe { windows::Win32::System::Console::FreeConsole() } {
            log::warn!("cannot leave the console: {err}");
        }
    }
}

/// Nothing to do outside Windows: a signal ends the app as Quit does.
#[cfg(not(windows))]
pub fn detach() {}

/// Nothing to do outside Windows: stdout and stderr work as usual.
#[cfg(not(windows))]
pub fn attach_parent() {}

/// Reports a fatal error: on the console when there is one, otherwise in a
/// message box (a Windows GUI launched from Explorer) or a desktop
/// notification (Linux, started from the desktop's menu or at login).
pub fn report_error(message: &str) {
    #[cfg(windows)]
    if !HAS_CONSOLE.load(Ordering::Relaxed) {
        show_message_box(message);
        return;
    }
    // Without a terminal, nobody sees stderr: on GNOME, which lacks
    // layer-shell, or in an X11 session, nothing would seem to happen.
    #[cfg(target_os = "linux")]
    {
        use std::io::IsTerminal as _;
        if !std::io::stderr().is_terminal() {
            crate::platform::linux::desktop::notify("FlexFlyout", message);
        }
    }
    eprintln!("Error: {message}");
}

#[cfg(windows)]
fn show_message_box(message: &str) {
    use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
    use windows::core::HSTRING;
    // SAFETY: both strings are NUL-terminated and outlive the call.
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(message),
            &HSTRING::from("FlexFlyout"),
            MB_OK | MB_ICONERROR,
        );
    }
}
