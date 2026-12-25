//! The desktop's conventions: opening files and links with the user's
//! applications (xdg-open), and starting at login (an XDG autostart
//! entry, which KDE Plasma, GNOME and most others read).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::Context as _;

/// Opens `path` in the application the desktop associates with it (a text
/// editor for the settings file).
pub fn open_in_editor(path: &Path) {
    open(path.as_os_str());
}

/// Opens `url` in the default browser.
pub fn open_url(url: &str) {
    open(url.as_ref());
}

/// Mesa's setting for whether drawing waits for the screen.
const VBLANK_MODE: &str = "vblank_mode";

/// Whether `never_wait_for_frames` made that setting.
static VBLANK_SET: AtomicBool = AtomicBool::new(false);

/// Has Mesa's OpenGL (used where there is no Vulkan) never wait for the
/// compositor to ask for the next frame. It may not ask for a while (the
/// screen is off), or ever (the flyout's screen was unplugged), and the
/// whole event loop would wait with it. wgpu offers no such choice for
/// OpenGL. A value the user set stays. Call it before other threads start.
pub fn never_wait_for_frames() {
    if std::env::var_os(VBLANK_MODE).is_none() {
        // SAFETY: called at the start, before any thread that could read the
        // environment meanwhile.
        unsafe { std::env::set_var(VBLANK_MODE, "0") };
        VBLANK_SET.store(true, Ordering::Relaxed);
    }
}

/// Keeps what this program set for itself from `command`.
pub fn clean_environment(command: &mut Command) -> &mut Command {
    if VBLANK_SET.load(Ordering::Relaxed) {
        command.env_remove(VBLANK_MODE);
    }
    command
}

/// Hands `target` to xdg-open, without waiting for it.
fn open(target: &std::ffi::OsStr) {
    match clean_environment(Command::new("xdg-open").arg(target)).spawn() {
        // Reap it in the background so that it does not linger as a zombie.
        Ok(mut child) => {
            let _ = std::thread::Builder::new()
                .name("xdg-open".into())
                .spawn(move || child.wait());
        }
        Err(err) => log::warn!("cannot open {}: {err}", target.to_string_lossy()),
    }
}

/// Where this program is. After an update replaced it while it runs, Linux
/// tells its path with " (deleted)" at the end; the new one is there.
pub fn current_exe() -> std::io::Result<PathBuf> {
    std::env::current_exe().map(|path| without_deleted(path, Path::exists))
}

/// `path` without the mark of a deleted file, if the file without it exists.
fn without_deleted(path: PathBuf, exists: impl Fn(&Path) -> bool) -> PathBuf {
    match path
        .to_str()
        .and_then(|text| text.strip_suffix(" (deleted)"))
    {
        Some(replaced) if exists(Path::new(replaced)) => PathBuf::from(replaced),
        _ => path,
    }
}

/// Where the autostart entry goes:
/// `$XDG_CONFIG_HOME/autostart/flexflyout.desktop` (or `~/.config/...`).
fn autostart_file() -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
    Some(config.join("autostart").join("flexflyout.desktop"))
}

/// Whether FlexFlyout starts at login.
pub fn autostart_enabled() -> bool {
    autostart_file()
        .and_then(|path| std::fs::read_to_string(path).ok())
        // Desktops turn an entry off with Hidden=true instead of deleting it.
        .is_some_and(|entry| !entry.lines().any(|line| line.trim() == "Hidden=true"))
}

/// Makes FlexFlyout start at login, reading `config_file` (passed with
/// `--config` when it is not the default one), or stops it from doing so.
pub fn set_autostart(enabled: bool, config_file: &Path) -> anyhow::Result<()> {
    let path = autostart_file().context("no home folder")?;
    if !enabled {
        return match std::fs::remove_file(&path) {
            Err(err) if err.kind() != std::io::ErrorKind::NotFound => {
                Err(err).context("cannot remove the autostart entry")
            }
            _ => Ok(()),
        };
    }
    let exe = current_exe().context("cannot tell where this program is")?;
    let mut exec = quote(&exe.to_string_lossy());
    if config_file != crate::settings::default_file() {
        exec.push_str(" --config ");
        exec.push_str(&quote(&config_file.to_string_lossy()));
    }
    let entry = format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=FlexFlyout\n\
         Comment=Media flyout: cover art, playback controls and volume\n\
         Exec={exec}\n\
         Icon=flexflyout\n\
         Terminal=false\n\
         X-GNOME-Autostart-enabled=true\n"
    );
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).context("cannot make the autostart folder")?;
    }
    std::fs::write(&path, entry).context("cannot write the autostart entry")?;
    log::info!("starts at login: {}", path.display());
    Ok(())
}

/// Quotes an argument for a desktop entry's Exec key.
fn quote(argument: &str) -> String {
    let mut quoted = String::from("\"");
    for c in argument.chars() {
        // Characters with a meaning inside quotes are escaped; % starts a
        // field code and is doubled. A backslash in the file stands for
        // itself only when it is doubled: readers undo that first, and some
        // (GLib) reject the whole key over a lone one.
        match c {
            '\\' => quoted.push_str(r"\\\\"),
            '"' | '`' | '$' => {
                quoted.push_str(r"\\");
                quoted.push(c);
            }
            '%' => quoted.push_str("%%"),
            _ => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted
}

/// Shows a desktop notification (org.freedesktop.Notifications, which KDE
/// Plasma, GNOME and most others provide).
pub fn notify(summary: &str, body: &str) {
    let result = (|| -> zbus::Result<()> {
        let connection = zbus::blocking::Connection::session()?;
        let hints = std::collections::HashMap::<&str, zbus::zvariant::Value<'_>>::new();
        connection.call_method(
            Some("org.freedesktop.Notifications"),
            "/org/freedesktop/Notifications",
            Some("org.freedesktop.Notifications"),
            "Notify",
            &(
                "FlexFlyout",
                0u32,
                "flexflyout",
                summary,
                body,
                Vec::<&str>::new(),
                hints,
                // The server's default time.
                -1i32,
            ),
        )?;
        Ok(())
    })();
    if let Err(err) = result {
        log::warn!("cannot show a notification: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_replaced_program_is_found_again() {
        let path = |text: &str| PathBuf::from(text);
        let there = |_: &Path| true;
        let gone = |_: &Path| false;
        let marked = "/usr/bin/flexflyout (deleted)";
        assert_eq!(
            without_deleted(path(marked), there),
            path("/usr/bin/flexflyout")
        );
        assert_eq!(without_deleted(path(marked), gone), path(marked));
        assert_eq!(
            without_deleted(path("/x/flexflyout"), there),
            path("/x/flexflyout")
        );
    }

    #[test]
    fn exec_arguments_are_quoted() {
        assert_eq!(quote("/opt/flexflyout"), "\"/opt/flexflyout\"");
        // Escaped for the quotes, and the escape once more for the file.
        assert_eq!(quote("/home/a b/c\"d"), r#""/home/a b/c\\"d""#);
        assert_eq!(quote("/home/a$b"), r#""/home/a\\$b""#);
        assert_eq!(quote(r"/home/a\b"), r#""/home/a\\\\b""#);
        assert_eq!(quote("/x/100%"), "\"/x/100%%\"");
    }
}
