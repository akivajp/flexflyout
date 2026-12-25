//! The Linux host (Wayland, layer-shell): one event loop that takes the
//! compositor's events and the sources' messages, and draws the flyout
//! while it is shown.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::Context as _;
use flexflyout_core::config::{Animation, Monitor, NativeOsd};
use flexflyout_core::layout::{self, PixelRect};
use flexflyout_core::{Change, Command, Config};
use flexflyout_ui::{Labels, compact_size, panel_size};
use smithay_client_toolkit::reexports::calloop::EventLoop;
use smithay_client_toolkit::reexports::calloop::channel::{self, Sender};
use smithay_client_toolkit::reexports::calloop_wayland_source::WaylandSource;
use wayland_client::Connection;
use wayland_client::globals::registry_queue_init;

use crate::flyout::{self, FlyoutState, Mode, Received};
use crate::i18n::TrayLabels;
use crate::message::{Message, TrayCommand, Trigger};
use crate::platform::linux::keys::{self, Key};
use crate::platform::linux::layer::{self, Wayland};
use crate::platform::linux::media::{self, Media};
use crate::platform::linux::volume::{self, VolumeControl};
use crate::platform::linux::{desktop, native_osd, theme, tray};

/// Distance kept from Plasma's volume popup, in logical pixels.
const NATIVE_OSD_GAP: i32 = 12;

/// Time between frames while the flyout fades or slides, and the least time
/// between any two.
const FRAME: Duration = Duration::from_millis(16);

/// How long FlexFlyout must have run to start again when the compositor
/// goes away. One that is gone sooner may well have crashed because of
/// FlexFlyout.
const MIN_RUN: Duration = Duration::from_secs(10);

/// Options of the Linux host.
#[derive(Clone, Debug)]
pub struct Options {
    /// The settings file to watch for changes.
    pub config_file: PathBuf,
    /// The language given on the command line, which overrides the one in
    /// the settings.
    pub lang: Option<String>,
    /// Show the demo, this many times (0 = endless), instead of following
    /// the system.
    pub demo: Option<u32>,
    /// The very first start (no settings file yet): opens the settings
    /// window too when the flyout shows at the start (`crate::greet`).
    pub first_run: bool,
    /// Started again by itself (the compositor had gone away): does not
    /// show the flyout at the start.
    pub relaunched: bool,
}

/// What the flyout's controls act on (not in the demo).
struct Controls {
    /// The current player.
    media: Media,
    /// The volume of the default output device.
    volume: VolumeControl,
}

/// The state of the event loop.
struct Host {
    wayland: Wayland,
    state: FlyoutState,
    ctx: egui::Context,
    /// `None` in the demo, where the controls change the flyout only.
    controls: Option<Controls>,
    exit: bool,
    /// Why and when the flyout was last asked to show, until it is drawn.
    pending: Option<(crate::message::Trigger, Instant)>,
    /// The settings file, where a dragged place is remembered.
    config_file: PathBuf,
    /// The language given on the command line, for the settings window.
    lang: Option<String>,
    /// Something came in since the last tick that the flyout may have to
    /// show.
    changed: bool,
    /// When the last tick was.
    ticked: Option<Instant>,
    /// When the next tick is due even if nothing comes in.
    due: Option<Instant>,
}

/// Runs the flyout until it is asked to quit.
pub fn run(
    labels: Labels,
    tray_labels: TrayLabels,
    config: Config,
    options: Options,
) -> anyhow::Result<()> {
    let connection =
        Connection::connect_to_env().context("no Wayland session to show the flyout in")?;
    let (globals, queue) =
        registry_queue_init::<Wayland>(&connection).context("cannot talk to the compositor")?;
    let wayland = Wayland::new(connection.clone(), &globals, queue.handle())?;

    let mut event_loop: EventLoop<Host> = EventLoop::try_new().context("no event loop")?;
    let handle = event_loop.handle();
    handle
        .insert_source(WaylandSource::new(connection, queue), |_, queue, host| {
            // The events of the graphics driver (it shares the connection)
            // wake the loop too, but are not counted here: each frame
            // brings some about, and drawing for them would never end.
            let events = queue.dispatch_pending(&mut host.wayland)?;
            host.changed |= events > 0;
            Ok(events)
        })
        .map_err(|err| anyhow::anyhow!("cannot watch the compositor: {err}"))?;
    let (sender, messages) = channel::channel();
    handle
        .insert_source(messages, |event, _, host: &mut Host| {
            if let channel::Event::Msg(message) = event {
                host.receive(message);
            }
        })
        .map_err(|err| anyhow::anyhow!("cannot receive messages: {err}"))?;
    quit_on_signals(sender.clone());
    // The desktop's color scheme and colors, for the theme and the accent
    // that follow it.
    let (to_flyout, colors_to_flyout) = (sender.clone(), sender.clone());
    theme::spawn(
        move |theme| {
            let _ = to_flyout.send(Message::SystemTheme(theme));
        },
        move |colors| {
            let _ = colors_to_flyout.send(Message::DesktopColors(colors));
        },
    );

    let ctx = egui::Context::default();
    ctx.options_mut(|options| options.zoom_with_keyboard = false);
    // The desktop's fonts, then any other the system's fallback finds for
    // a title in a script they lack.
    let fonts = flexflyout_ui::fonts::install_with_fallback(
        &ctx,
        crate::platform::linux::fonts::find(),
        egui_system_font_provider::SystemFontProvider::new(),
    );
    log::info!("fonts: {fonts:?}");

    // Read by the player's thread, which decides whether to show.
    let show_on_play_pause = Arc::new(AtomicBool::new(config.general.show_on_play_pause));
    let reload = watch_settings(&options, &config, &show_on_play_pause, sender.clone());
    let send = move |message: Message| {
        let _ = sender.send(message);
    };
    let config_file = options.config_file.clone();
    let lang = options.lang.clone();
    let to_flyout = send.clone();
    tray::spawn(tray_labels, move |command| match command {
        TrayCommand::Show => to_flyout(Message::show(Trigger::Tray)),
        TrayCommand::Settings => crate::settings_window::open(&config_file, lang.as_deref()),
        TrayCommand::OpenSettings => desktop::open_in_editor(&config_file),
        TrayCommand::ReloadSettings => reload.now(),
        TrayCommand::ToggleAutostart => {
            if let Err(err) = desktop::set_autostart(!desktop::autostart_enabled(), &config_file) {
                log::error!("{err:#}");
            }
        }
        TrayCommand::Quit => to_flyout(Message::Quit),
    });
    let controls = match options.demo {
        Some(cycles) => {
            crate::demo::spawn(cycles, send);
            None
        }
        None => {
            if !options.relaunched {
                crate::greet(
                    options.first_run,
                    options.config_file.clone(),
                    options.lang.clone(),
                    send.clone(),
                );
            }
            Some(start_sources(
                send,
                show_on_play_pause,
                config.general.player().map(str::to_owned),
            ))
        }
    };

    let mut host = Host {
        wayland,
        state: FlyoutState::new(labels, config),
        ctx,
        controls,
        exit: false,
        pending: None,
        config_file: options.config_file.clone(),
        lang: options.lang.clone(),
        changed: true,
        ticked: None,
        due: None,
    };
    log::info!("outputs: {:?}", host.wayland.output_names());
    native_osd::start(host.state.config.general.native_osd);
    let mut result = Ok(());
    while !host.exit && result.is_ok() {
        let timeout = host.tick_if_due();
        result = event_loop
            .dispatch(timeout, &mut host)
            .context("the event loop failed");
        host.wayland.flush();
    }
    // Also when the compositor went away (it crashed, or ended first at
    // logout): Plasma's volume popup must not stay hidden.
    native_osd::restore();
    if result.is_err() && options.demo.is_none() {
        // KWin comes back after a crash, on the same socket: a new process
        // waits for it there. (At logout, it finds no socket and ends.)
        log::error!("the compositor went away: {result:?}");
        crate::instance::relaunch(MIN_RUN);
    }
    host.wayland.hide();
    result
}

impl Host {
    /// Takes in a message from a source.
    fn receive(&mut self, message: Message) {
        self.changed = true;
        match self.state.receive(message, Instant::now()) {
            Received::Content => {}
            Received::Settings(old) => {
                log::debug!("settings changed from {old:?}");
                let mode = self.state.config.general.native_osd;
                if mode != old.general.native_osd {
                    native_osd::set_mode(mode);
                }
                let player = &self.state.config.general;
                if player.player != old.general.player
                    && let Some(controls) = &self.controls
                {
                    controls.media.choose(player.player().map(str::to_owned));
                }
                // A remembered drag comes back as new settings, which
                // place the flyout there now.
                if self.state.config.display != old.display {
                    self.wayland.forget_drag();
                }
            }
            Received::Shown { trigger, sent } => self.pending = Some((trigger, sent)),
            Received::Quit => {
                log::info!("closing");
                self.exit = true;
            }
        }
    }

    /// Ticks if something came in or it is time to. Returns how long the
    /// event loop may wait for an event before calling again.
    fn tick_if_due(&mut self) -> Option<Duration> {
        let now = Instant::now();
        let mut wait = until_tick(now, self.changed, self.ticked, self.due);
        if wait == Some(Duration::ZERO) {
            self.changed = false;
            self.ticked = Some(now);
            self.due = self.tick().map(|after| now + after);
            wait = until_tick(Instant::now(), self.changed, self.ticked, self.due);
        }
        wait
    }

    /// Shows, moves, draws or hides the flyout as the timer says. Returns
    /// after how long to do it again if nothing comes in until then.
    fn tick(&mut self) -> Option<Duration> {
        let now = Instant::now();
        let mut wake = self.state.keep_alive(now, self.wayland.pointer_inside());
        match self.state.timer.next_change(now) {
            Some(after) => {
                self.wayland.show(self.placement(now), self.state.scale());
                if let Some(output) = self.draw(now) {
                    let delay = output
                        .viewport_output
                        .get(&egui::ViewportId::ROOT)
                        .map(|viewport| viewport.repaint_delay);
                    wake = earliest(wake, delay);
                }
                // While fading, every frame; else when the fade-out starts.
                wake = earliest(wake, Some(after.max(FRAME)));
            }
            None => {
                self.wayland.hide();
                flexflyout_ui::reset(&self.ctx);
            }
        }
        wake
    }

    /// Where the flyout goes now (it slides while fading).
    fn placement(&self, now: Instant) -> layer::Placement {
        let display = &flyout::display_for(&self.state.config, self.state.mode);
        let panel = match self.state.mode {
            Mode::Full => panel_size(&self.state.config.appearance),
            Mode::Compact => compact_size(&self.state.config.appearance),
        };
        let size = (
            (panel.x * display.scale).round() as u32,
            (panel.y * display.scale).round() as u32,
        );
        let slide = match self.state.config.timing.animation {
            Animation::Slide => {
                let rest = PixelRect::from_origin_size(0, 0, size.0 as i32, size.1 as i32);
                let fraction = layout::slide_fraction(self.state.timer.opacity(now));
                let moved = layout::slide(rest, display.anchor, fraction);
                (moved.left, moved.top)
            }
            Animation::Fade => (0, 0),
        };
        // A number names the output. KDE Plasma tells which is the primary
        // one; elsewhere, and for "cursor", the compositor picks it (KWin:
        // the active one, which follows the mouse pointer).
        let output = choose_output(
            display.monitor,
            self.wayland.output_names().len(),
            self.wayland.primary_output(),
        );
        let area = self.wayland.output_size(output);
        let mut placement = layer::placement(display, size, slide, area);
        placement.output = output;
        // Below full-screen windows, the compositor keeps it out of their
        // way (it still shows on other outputs, as on Windows).
        placement.above_fullscreen = self.state.config.general.show_over_fullscreen;
        // Clear of Plasma's volume popup: moved as the resting place would
        // have to move.
        if self.state.config.general.native_osd == NativeOsd::Avoid
            && native_osd::is_kde()
            && let Some(area) = area
        {
            let rest = layer::rect_on(&layer::placement(display, size, (0, 0), Some(area)), area);
            let clear = layout::avoid(
                rest,
                native_osd::estimate(area),
                PixelRect::from_origin_size(0, 0, area.0, area.1),
                NATIVE_OSD_GAP,
            );
            placement = layer::moved(placement, (clear.left - rest.left, clear.top - rest.top));
        }
        // On the output as a whole, also when the offsets were set on a
        // larger one.
        if let Some(area) = area {
            let rest = layer::placement(display, size, (0, 0), Some(area));
            placement = layer::moved(placement, layer::way_inside(&rest, area));
        }
        placement
    }

    /// Draws a frame and carries out what the user did with the controls.
    fn draw(&mut self, now: Instant) -> Option<egui::FullOutput> {
        let opacity = self.state.timer.opacity(now);
        let mut clicked = None;
        let view = self.state.view(now);
        let mode = self.state.mode;
        let output = self.wayland.draw(&self.ctx, |ui| {
            if opacity <= 0.0 {
                return;
            }
            ui.multiply_opacity(opacity);
            clicked = match mode {
                Mode::Full => flexflyout_ui::draw(ui, &view),
                Mode::Compact => flexflyout_ui::draw_compact(ui, &view),
            };
        })?;
        if let Some((trigger, sent)) = self.pending.take() {
            log::info!(
                "{trigger:?}: drawing {:.1} ms after the message was sent",
                sent.elapsed().as_secs_f64() * 1000.0
            );
        }
        if let Some(command) = clicked {
            self.carry_out(command, now);
        }
        if let Some(dragged) = self.wayland.take_move_ended() {
            self.finish_move(dragged);
        }
        Some(output)
    }

    /// Carries out a control: the flyout's own part, then the platform's.
    fn carry_out(&mut self, command: Command, now: Instant) {
        // The next frame shows what it changed.
        self.changed = true;
        let demo = self.controls.is_none();
        let Some(command) = self.state.carry_out(command, now, demo) else {
            return;
        };
        match (command, &self.controls) {
            (Command::StartMove, _) => self.wayland.start_move(),
            (Command::OpenSettings, _) => {
                crate::settings_window::open(&self.config_file, self.lang.as_deref());
            }
            (Command::ChoosePlayer(choice), _) => {
                let before = self.state.choose_player(choice);
                if let Some(controls) = &self.controls {
                    controls
                        .media
                        .choose(self.state.config.general.player().map(str::to_owned));
                }
                // Kept for the next start; the reloaded settings change
                // nothing more.
                if let Err(err) = self.state.config.save(&self.config_file, &before) {
                    log::error!("cannot save the player chosen: {err}");
                }
            }
            // The next frame places and draws the whole flyout.
            (Command::Expand, _) => {}
            (Command::SetVolume(level), Some(controls)) => controls.volume.set_level(level),
            (Command::ToggleMute, Some(controls)) => controls.volume.toggle_mute(),
            (_, Some(controls)) => controls.media.command(command),
            (_, None) => {}
        }
    }
}

impl Host {
    /// The user dropped the flyout `dragged` logical pixels away: it stays
    /// there for this appearance, and from then on if the settings say so.
    fn finish_move(&mut self, dragged: (i32, i32)) {
        log::info!("moved by {dragged:?}");
        // Dropped partly outside the output, it is remembered where it is
        // whole.
        let config = &self.state.config;
        if !config.display.remember_drag || dragged == (0, 0) {
            return;
        }
        let placement = layer::moved(self.placement(Instant::now()), dragged);
        let dragged = match self.wayland.output_size(placement.output) {
            Some(area) => {
                let (dx, dy) = layer::way_inside(&placement, area);
                let dropped = layer::rect_on(&layer::moved(placement, (dx, dy)), area);
                // Measured from where the settings alone put it, which is
                // not where it was when it had been moved out of the way
                // or onto the output.
                let size = (placement.width, placement.height);
                let set = layer::placement(&config.display, size, (0, 0), Some(area));
                let set = layer::rect_on(&set, area);
                (dropped.left - set.left, dropped.top - set.top)
            }
            None => dragged,
        };
        let new = Config {
            display: layer::display_moved(&config.display, dragged),
            ..config.clone()
        };
        // The settings file is watched: the new place comes back as new
        // settings, like a change made in the settings window.
        match new.save(&self.config_file, config) {
            Ok(()) => log::info!("remembered the place: {:?}", new.display),
            Err(err) => log::error!("cannot remember the place: {err}"),
        }
    }
}

/// The output for the monitor setting, by its index among the `count` there
/// are (`None`: the compositor picks it). A number that does not exist (its
/// monitor was unplugged) means the `primary` one, as on Windows.
fn choose_output(monitor: Monitor, count: usize, primary: Option<usize>) -> Option<usize> {
    match monitor {
        Monitor::Number(n) => Some(n as usize - 1).filter(|&i| i < count).or(primary),
        Monitor::Primary => primary,
        Monitor::Cursor => None,
    }
}

/// How long after `now` to tick next: when it is `due`, or at once if
/// something `changed`, but no sooner than a frame after the last tick
/// (`ticked`), also when egui asks for the next frame right away. `None`:
/// not before something comes in.
fn until_tick(
    now: Instant,
    changed: bool,
    ticked: Option<Instant>,
    due: Option<Instant>,
) -> Option<Duration> {
    let at = if changed { now } else { due? };
    let earliest = ticked.map_or(now, |ticked| ticked + FRAME);
    Some(at.max(earliest).saturating_duration_since(now))
}

/// Starts following the players, the volume and (on KDE Plasma) the keys.
/// Returns what the flyout's controls act on.
fn start_sources(
    send: impl Fn(Message) + Clone + Send + 'static,
    show_on_play_pause: Arc<AtomicBool>,
    player: Option<String>,
) -> Controls {
    let to_flyout = send.clone();
    let volume = volume::spawn(move |volume, changed| {
        to_flyout(Message::Volume(volume));
        if changed {
            to_flyout(Message::show(Trigger::VolumeChange));
        }
    });
    // Elsewhere nothing announces the keys (the volume change still shows
    // the flyout, only not at 0% or 100%).
    if native_osd::is_kde() {
        let to_flyout = send.clone();
        keys::spawn(move |key| {
            to_flyout(Message::show(match key {
                Key::Volume => Trigger::VolumeKey,
                Key::Media => Trigger::MediaKey,
            }));
        });
    }
    let to_flyout = send.clone();
    let players = move |players, current| to_flyout(Message::Players { players, current });
    let media = media::spawn(
        player,
        move |now_playing, change| {
            tray::set_now_playing(now_playing.as_ref());
            send(Message::NowPlaying(now_playing));
            match change {
                Change::NewTrack => send(Message::show(Trigger::TrackChange)),
                Change::PlayPause if show_on_play_pause.load(Ordering::Relaxed) => {
                    send(Message::show(Trigger::PlayPause));
                }
                Change::PlayPause | Change::Other => {}
            }
        },
        players,
    );
    Controls { media, volume }
}

/// How long the event loop has to end the app after a signal, before the
/// signal's thread ends it.
const SIGNAL_GRACE: Duration = Duration::from_secs(3);

/// Closes the app as Quit in the tray menu does when it is asked to end:
/// SIGTERM (the session ends at logout, or `kill`), SIGINT (Ctrl+C) or
/// SIGHUP (its terminal closed). Without this the process just ends, and
/// Plasma's volume popup, if FlexFlyout hid it, stays hidden until the next
/// start. Should the event loop not end in time (it is stuck), the popup is
/// brought back and the process ended from the signal's thread.
fn quit_on_signals(sender: Sender<Message>) {
    use async_signal::{Signal, Signals};
    use futures_lite::StreamExt as _;

    let mut signals = match Signals::new([Signal::Term, Signal::Int, Signal::Hup]) {
        Ok(signals) => signals,
        Err(err) => {
            log::warn!("cannot watch for signals to end: {err}");
            return;
        }
    };
    let spawned = std::thread::Builder::new()
        .name("signals".into())
        .spawn(move || {
            match futures_lite::future::block_on(signals.next()) {
                Some(Ok(signal)) => log::info!("{signal:?} received: closing"),
                other => {
                    log::warn!("stopped watching for signals: {other:?}");
                    return;
                }
            }
            let _ = sender.send(Message::Quit);
            std::thread::sleep(SIGNAL_GRACE);
            log::warn!("still running {SIGNAL_GRACE:?} after the signal: ending at once");
            native_osd::restore();
            std::process::exit(1);
        });
    if let Err(err) = spawned {
        log::warn!("cannot watch for signals to end: {err}");
    }
}

/// The earlier of two optional waits.
fn earliest(a: Option<Duration>, b: Option<Duration>) -> Option<Duration> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// Sends the settings to the flyout every time the file is saved, with the
/// texts in the new language when that changed. Returns the handle to
/// reload them on demand.
fn watch_settings(
    options: &Options,
    config: &Config,
    show_on_play_pause: &Arc<AtomicBool>,
    sender: Sender<Message>,
) -> crate::settings::Reload {
    let lang = options.lang.clone();
    let mut language = crate::settings::language(lang.as_deref(), config);
    let show_on_play_pause = Arc::clone(show_on_play_pause);
    let mut last = config.clone();
    crate::settings::watch(options.config_file.clone(), move |config| {
        let show = crate::settings::worth_showing(&last, &config);
        last = config.clone();
        show_on_play_pause.store(config.general.show_on_play_pause, Ordering::Relaxed);
        crate::update::set_enabled(config.general.check_updates);
        let new_language = crate::settings::language(lang.as_deref(), &config);
        let labels = (new_language != language)
            .then(|| match crate::i18n::load(new_language.as_deref()) {
                Ok(loader) => {
                    tray::set_labels(crate::i18n::tray_labels(&loader));
                    Some(Box::new(crate::i18n::labels(&loader)))
                }
                Err(err) => {
                    log::error!("{err:#}");
                    None
                }
            })
            .flatten();
        if labels.is_some() {
            language = new_language;
        }
        let _ = sender.send(Message::Settings {
            config: Box::new(config),
            labels,
            show,
        });
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);

    #[test]
    fn a_missing_monitor_means_the_primary_one() {
        assert_eq!(choose_output(Monitor::Number(2), 2, Some(0)), Some(1));
        assert_eq!(choose_output(Monitor::Number(3), 2, Some(1)), Some(1));
        assert_eq!(choose_output(Monitor::Primary, 2, Some(1)), Some(1));
        assert_eq!(choose_output(Monitor::Cursor, 2, Some(1)), None);
        // Where no output is the primary one, the compositor picks it.
        assert_eq!(choose_output(Monitor::Number(3), 2, None), None);
    }

    #[test]
    fn ticks_for_what_came_in_or_is_due() {
        let now = Instant::now();
        // The very first tick.
        assert_eq!(until_tick(now, true, None, None), Some(Duration::ZERO));
        let last = Some(now - 100 * MS);
        // Nothing came in: only what is due, if anything.
        assert_eq!(until_tick(now, false, last, None), None);
        let due = Some(now + 50 * MS);
        assert_eq!(until_tick(now, false, last, due), Some(50 * MS));
        assert_eq!(until_tick(now, false, last, last), Some(Duration::ZERO));
        // Something came in: at once, whatever is due.
        assert_eq!(until_tick(now, true, last, due), Some(Duration::ZERO));
        assert_eq!(until_tick(now, true, last, None), Some(Duration::ZERO));
    }

    #[test]
    fn never_ticks_twice_within_a_frame() {
        let now = Instant::now();
        let last = Some(now - 6 * MS);
        let rest = Some(FRAME - 6 * MS);
        assert_eq!(until_tick(now, true, last, None), rest);
        assert_eq!(until_tick(now, false, last, Some(now)), rest);
    }
}
