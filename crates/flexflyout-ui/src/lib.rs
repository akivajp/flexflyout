//! Drawing of the FlexFlyout panel.
//!
//! The panel is drawn from a snapshot of what to show ([`FlyoutView`]) and
//! reports what the user did with its controls as a [`Command`]. It knows
//! nothing about windows or the OS: the host sizes the window to
//! [`panel_size`] times its scale, sets egui's zoom factor to that scale and
//! calls [`draw`].

pub mod fonts;

use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::{
    Align2, Color32, ColorImage, CornerRadius, FontId, Pos2, Rect, Response, RichText, Role, Sense,
    Shape, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, WidgetInfo, pos2, vec2,
};
use flexflyout_core::{
    Accepts, Appearance, Command, Cover, DesktopColors, NowPlaying, PlaybackStatus, Player,
    RepeatMode, Theme, Volume,
};

/// Size of the panel at scale 1.0, in egui points, with the parts the
/// settings show: it gets smaller without the cover art, the position or
/// the volume.
pub fn panel_size(appearance: &Appearance) -> egui::Vec2 {
    let height = content_height(appearance);
    let cover = if appearance.show_cover_art {
        height + GAP
    } else {
        0.0
    };
    vec2(
        2.0 * MARGIN + cover + column_width(appearance),
        2.0 * MARGIN + height,
    )
}

/// Size of the small panel of a new track at scale 1.0, in egui points:
/// narrower without the cover art.
pub fn compact_size(appearance: &Appearance) -> egui::Vec2 {
    let cover = if appearance.show_cover_art {
        COMPACT_COVER + COMPACT_GAP
    } else {
        0.0
    };
    vec2(
        2.0 * COMPACT_MARGIN + cover + COMPACT_TEXT_WIDTH + f32::from(appearance.extra_width),
        2.0 * COMPACT_MARGIN + COMPACT_COVER,
    )
}

/// Draws the small panel of a new track over the whole of `ui`'s area: the
/// cover art, the title and the artist. A click on it asks for the whole
/// flyout ([`Command::Expand`]).
pub fn draw_compact(ui: &mut Ui, view: &FlyoutView<'_>) -> Option<Command> {
    let rect = ui.max_rect();
    let appearance = view.appearance;
    let colors = Palette::new(appearance, view.theme, &view.desktop);
    let painter = ui.painter().clone();
    let alpha = (view.background_opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
    let background = Color32::from_rgba_unmultiplied(
        colors.background.r(),
        colors.background.g(),
        colors.background.b(),
        alpha,
    );
    // Rounded as the flyout, but no more than its height allows.
    let corner = appearance.corner_radius.min((rect.height() / 2.0) as u8);
    painter.rect_filled(rect, CornerRadius::same(corner), background);

    let response = ui.interact(rect, ui.scope_id().with("expand"), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &view.labels.expand));
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let top = rect.top() + COMPACT_MARGIN;
    let mut left = rect.left() + COMPACT_MARGIN;
    if appearance.show_cover_art {
        let cover = Rect::from_min_size(pos2(left, top), vec2(COMPACT_COVER, COMPACT_COVER));
        let cover_corner = (f32::from(corner) * 0.6).min(6.0).round() as u8;
        let art = view.now_playing.and_then(|track| track.cover.as_ref());
        if !art.is_some_and(|art| paint_cover(ui, art, cover, cover_corner)) {
            painter.rect_filled(
                cover,
                CornerRadius::same(cover_corner),
                colors.cover_placeholder,
            );
            paint_note(
                &painter,
                cover.center(),
                COMPACT_COVER * 0.45,
                colors.secondary,
            );
        }
        left = cover.right() + COMPACT_GAP;
    }
    let width = rect.right() - COMPACT_MARGIN - left;
    let (title, artist) = match view.now_playing {
        Some(track) => (track.title.as_str(), track.artist.as_str()),
        None => (view.labels.nothing_playing.as_str(), ""),
    };
    let (title_top, title_height) = if artist.is_empty() {
        (top, COMPACT_COVER)
    } else {
        (top + 2.0, 24.0)
    };
    let scroll = ui.rect_contains_pointer(rect);
    put_text(
        ui,
        Rect::from_min_size(pos2(left, title_top), vec2(width, title_height)),
        title,
        16.0,
        colors.text,
        scroll,
    );
    if !artist.is_empty() {
        put_text(
            ui,
            Rect::from_min_size(pos2(left, top + 26.0), vec2(width, 20.0)),
            artist,
            13.0,
            colors.secondary,
            scroll,
        );
    }
    response.clicked().then_some(Command::Expand)
}

/// Texts shown on the panel, in the user's language.
///
/// The host translates them; this crate does not depend on the i18n system.
/// Most are the accessible names of the controls.
#[derive(Clone, Debug)]
pub struct Labels {
    /// Title shown when no player reports a track.
    pub nothing_playing: String,
    /// Shown next to the volume bar while muted.
    pub muted: String,
    /// The "previous track" button.
    pub previous: String,
    /// The "play / pause" button.
    pub play_pause: String,
    /// The "next track" button.
    pub next: String,
    /// The position bar (seek bar).
    pub position: String,
    /// The shuffle button.
    pub shuffle: String,
    /// The repeat button.
    pub repeat: String,
    /// The volume bar.
    pub volume: String,
    /// The mute button.
    pub mute: String,
    /// The pin button (keeps the flyout shown).
    pub pin: String,
    /// The close button (hides the flyout now).
    pub close: String,
    /// The settings button (opens the settings window).
    pub settings: String,
    /// The player button, which lists the players to choose from.
    pub player: String,
    /// The choice of following whichever player plays.
    pub player_auto: String,
    /// The small panel of a new track, which opens the whole flyout.
    pub expand: String,
}

/// Everything the panel shows in one frame.
#[derive(Clone, Copy, Debug)]
pub struct FlyoutView<'a> {
    /// The current track, or `None` when nothing is playing.
    pub now_playing: Option<&'a NowPlaying>,
    /// The volume, or `None` while it is not known yet.
    pub volume: Option<Volume>,
    /// Whether the flyout is pinned (stays until unpinned).
    pub pinned: bool,
    /// The time to show the track's position at.
    pub now: Instant,
    /// Opacity of the panel's background, from the settings (0.0 to 1.0).
    /// The text and buttons stay opaque so that they remain readable.
    pub background_opacity: f32,
    /// The colors, the corners and the parts to show, from the settings.
    pub appearance: &'a Appearance,
    /// The colors to draw in, dark or light: the settings' theme, with
    /// [`Theme::System`] already turned into the system's.
    pub theme: Theme,
    /// The desktop's colors: the panel's own with [`Theme::System`] when
    /// it tells them (KDE Plasma), and the accent when the settings follow
    /// the desktop's.
    pub desktop: DesktopColors,
    /// Translated texts.
    pub labels: &'a Labels,
    /// The players there are, to choose from.
    pub players: &'a [Player],
    /// The ID of the player chosen to follow, or `None` for whichever
    /// plays.
    pub player_choice: Option<&'a str>,
    /// The ID of the player whose track is shown, if any.
    pub current_player: Option<&'a str>,
}

impl FlyoutView<'_> {
    /// What the player button says: the chosen player, or else the one
    /// whose track is shown. `None` when there is neither (no button).
    fn player_label(&self) -> Option<String> {
        let id = self.player_choice.or(self.current_player)?;
        let name = self
            .players
            .iter()
            .find(|player| player.id == id)
            .map_or(id, |player| player.name.as_str());
        Some(name.to_owned())
    }
}

/// The colors of the panel, for its theme and accent color.
///
/// The panel uses its own colors rather than egui's theme, which follows
/// the OS (light or dark) rather than the settings.
#[derive(Clone, Copy, Debug)]
struct Palette {
    /// Background (before the opacity is applied).
    background: Color32,
    /// The cover art's placeholder.
    cover_placeholder: Color32,
    /// The title, the icons of the playback buttons and the bars' knob.
    text: Color32,
    /// The secondary text (artist, times, percentage) and the small icons.
    secondary: Color32,
    /// The icons of controls the player does not offer.
    disabled: Color32,
    /// The empty part of the bars.
    bar_track: Color32,
    /// The volume bar while muted.
    muted: Color32,
    /// The filled part of the bars, and the buttons that are on.
    accent: Color32,
    /// Background of the buttons: at rest, hovered and pressed
    /// (translucent, premultiplied).
    button_idle: Color32,
    button_hovered: Color32,
    button_pressed: Color32,
}

impl Palette {
    /// The colors of `theme` (dark unless it is light), with the accent
    /// color of `appearance`. When the settings follow the system and the
    /// desktop tells its colors, the panel is drawn in those instead.
    fn new(appearance: &Appearance, theme: Theme, desktop: &DesktopColors) -> Self {
        let (r, g, b) = appearance.accent_with(desktop, theme);
        let accent = Color32::from_rgb(r, g, b);
        if appearance.theme == Theme::System
            && let Some((background, text)) = desktop.panel()
        {
            return Self::from_desktop(background, text, accent);
        }
        match theme {
            Theme::Dark | Theme::System => Self {
                background: Color32::from_rgb(28, 28, 34),
                cover_placeholder: Color32::from_rgb(60, 60, 72),
                text: Color32::WHITE,
                secondary: Color32::from_gray(190),
                disabled: Color32::from_gray(95),
                bar_track: Color32::from_gray(70),
                muted: Color32::from_gray(120),
                accent,
                // Translucent white.
                button_idle: Color32::from_rgba_premultiplied(20, 20, 20, 20),
                button_hovered: Color32::from_rgba_premultiplied(40, 40, 40, 40),
                button_pressed: Color32::from_rgba_premultiplied(64, 64, 64, 64),
            },
            Theme::Light => Self {
                background: Color32::from_rgb(243, 243, 246),
                cover_placeholder: Color32::from_rgb(212, 212, 220),
                text: Color32::from_rgb(20, 20, 24),
                secondary: Color32::from_gray(85),
                disabled: Color32::from_gray(178),
                bar_track: Color32::from_gray(208),
                muted: Color32::from_gray(150),
                accent,
                // Translucent black.
                button_idle: Color32::from_rgba_premultiplied(0, 0, 0, 14),
                button_hovered: Color32::from_rgba_premultiplied(0, 0, 0, 28),
                button_pressed: Color32::from_rgba_premultiplied(0, 0, 0, 46),
            },
        }
    }

    /// The desktop's background and text, with the in-between colors mixed
    /// from them (in the same proportions as the built-in themes), so that
    /// the panel looks like the desktop's own popups.
    fn from_desktop(background: (u8, u8, u8), text: (u8, u8, u8), accent: Color32) -> Self {
        let rgb = |(r, g, b): (u8, u8, u8)| Color32::from_rgb(r, g, b);
        let (bg, fg) = (rgb(background), rgb(text));
        // `t` of the way from the background to the text.
        let mix = |t: f32| bg.lerp_to_gamma(fg, t);
        // The buttons are the text's color, faintly, as in the built-in
        // themes (white on dark, black on light).
        let light = flexflyout_core::config::is_light(background);
        let veil = |alpha: u8| {
            let shade = if light { 0 } else { alpha };
            Color32::from_rgba_premultiplied(shade, shade, shade, alpha)
        };
        Self {
            background: bg,
            cover_placeholder: mix(0.15),
            text: fg,
            secondary: mix(0.72),
            disabled: mix(0.3),
            bar_track: mix(0.2),
            muted: mix(0.45),
            accent,
            button_idle: veil(if light { 14 } else { 20 }),
            button_hovered: veil(if light { 28 } else { 40 }),
            button_pressed: veil(if light { 46 } else { 64 }),
        }
    }
}

/// How the buttons look.
#[derive(Clone, Copy, Debug)]
struct ButtonStyle {
    colors: Palette,
    /// Radius of their corners.
    corner: u8,
}

/// Margin around the content, in points.
const MARGIN: f32 = 16.0;
/// Gap between the cover art and the text, in points.
const GAP: f32 = 14.0;
/// Width of the column right of the cover art (text and controls).
const COLUMN_WIDTH: f32 = 222.0;
/// Room for the settings button after the five playback buttons, when
/// there is no volume row to put it in.
const SETTINGS_ROOM: f32 = 36.0;
/// Height of the title and the artist.
const HEADER_HEIGHT: f32 = 44.0;
/// Room between the header and the playback buttons with the position
/// (in the middle) and without it.
const POSITION_ROW: f32 = 22.0;
const NO_POSITION_ROW: f32 = 6.0;
/// Room between the playback buttons and the volume row.
const VOLUME_GAP: f32 = 14.0;
/// Size of the playback buttons, and their widest in a widened panel.
const BUTTON_SIZE: egui::Vec2 = vec2(36.0, 28.0);
const BUTTON_MAX_WIDTH: f32 = 60.0;
/// Least gap between the playback buttons: the five of them span the column,
/// so that they end where the buttons above and below them do.
const BUTTON_GAP: f32 = (COLUMN_WIDTH - 5.0 * BUTTON_SIZE.x) / 4.0;
/// Size of the small buttons (close, pin, settings, mute).
const SMALL_BUTTON_SIZE: egui::Vec2 = vec2(28.0, 24.0);
/// Width kept for a time or the percentage next to a bar.
const BAR_LABEL_WIDTH: f32 = 40.0;
/// Room for the chevron of the player button, and its widest.
const PLAYER_CHEVRON: f32 = 10.0;
const PLAYER_BUTTON_MAX: f32 = 110.0;
/// Height of a row of the list of players.
const MENU_ROW: f32 = 22.0;
const MENU_ROW_MIN: f32 = 16.0;
/// The small panel of a new track: its margin, the side of its cover art,
/// the gap after it, and the width of the text.
const COMPACT_MARGIN: f32 = 12.0;
const COMPACT_COVER: f32 = 48.0;
const COMPACT_GAP: f32 = 12.0;
const COMPACT_TEXT_WIDTH: f32 = 240.0;
/// Volume change for one step of the mouse wheel over the volume bar (a
/// notch of most wheels; Windows' volume keys change it by as much).
const WHEEL_STEP: f32 = 0.02;
/// Scrolling, in points, that makes one step when a device scrolls by
/// points (touchpads): what egui makes of one notch of a wheel.
const POINTS_PER_STEP: f32 = 40.0;

/// A title that does not fit scrolls while the pointer is on the panel: how
/// fast (points per second), how often it is drawn, and how long it rests
/// at its start and its end (seconds).
const SCROLL_SPEED: f32 = 60.0;
const SCROLL_FRAME: Duration = Duration::from_millis(16);
const SCROLL_REST: f32 = 1.0;

/// Width of a playback button and the gap after it: together, five of them
/// span the column. A widened panel gets wider buttons first, then wider
/// gaps.
fn playback_buttons(appearance: &Appearance) -> (f32, f32) {
    let column = COLUMN_WIDTH + f32::from(appearance.extra_width);
    let width = ((column - 4.0 * BUTTON_GAP) / 5.0).min(BUTTON_MAX_WIDTH);
    (width, (column - 5.0 * width) / 4.0)
}

/// Top of the playback buttons, from the top of the content.
fn buttons_top(appearance: &Appearance) -> f32 {
    HEADER_HEIGHT
        + if appearance.show_position {
            POSITION_ROW
        } else {
            NO_POSITION_ROW
        }
}

/// Width of the column right of the cover art.
fn column_width(appearance: &Appearance) -> f32 {
    let settings_room = if !appearance.show_volume && appearance.show_shuffle_repeat {
        SETTINGS_ROOM
    } else {
        0.0
    };
    COLUMN_WIDTH + f32::from(appearance.extra_width) + settings_room
}

/// Height of the content (the panel without its margins), which is also
/// the side of the cover art.
fn content_height(appearance: &Appearance) -> f32 {
    let volume = if appearance.show_volume {
        VOLUME_GAP + SMALL_BUTTON_SIZE.y
    } else {
        0.0
    };
    buttons_top(appearance) + BUTTON_SIZE.y + volume
}

/// Draws the panel over the whole of `ui`'s area and returns what the user
/// did with its controls in this frame, if anything.
///
/// The caller fades the whole panel with [`Ui::multiply_opacity`].
pub fn draw(ui: &mut Ui, view: &FlyoutView<'_>) -> Option<Command> {
    let rect = ui.max_rect();
    let painter = ui.painter().clone();
    let labels = view.labels;
    let appearance = view.appearance;
    let colors = Palette::new(appearance, view.theme, &view.desktop);
    let mut command = None;

    // Rounded background. Its alpha comes from the settings only.
    let corner = f32::from(appearance.corner_radius);
    let alpha = (view.background_opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
    let background = Color32::from_rgba_unmultiplied(
        colors.background.r(),
        colors.background.g(),
        colors.background.b(),
        alpha,
    );
    painter.rect_filled(
        rect,
        CornerRadius::same(appearance.corner_radius),
        background,
    );
    // The cover art and the buttons are rounded less than the panel, and
    // square with it.
    let cover_corner = (corner * 0.6).min(8.0).round() as u8;
    let style = ButtonStyle {
        colors,
        corner: (corner * 0.45).min(6.0).round() as u8,
    };

    // A pinned flyout can be dragged by its background. The controls are
    // added later, on top, so they keep their clicks and drags.
    // It senses clicks too, so that a drag starts only once the pointer
    // moved a little: a press on a control must stay a click.
    let grab = view
        .pinned
        .then(|| ui.interact(rect, ui.scope_id().with("move"), Sense::click_and_drag()));
    // Whether the pointer is on a control (where the "move" cursor would
    // be wrong, although a drag there moves the flyout too).
    let mut on_control = false;
    // The rows of the content, from the top.
    let top = rect.top() + MARGIN;
    let side = content_height(appearance);
    let buttons_top = top + buttons_top(appearance);
    let volume_y = buttons_top + BUTTON_SIZE.y + VOLUME_GAP + SMALL_BUTTON_SIZE.y / 2.0;

    // Square cover art on the left, as tall as the content, or a
    // placeholder when the player gives none.
    let mut left = rect.left() + MARGIN;
    if appearance.show_cover_art {
        let cover = Rect::from_min_size(pos2(left, top), vec2(side, side));
        let art = view.now_playing.and_then(|track| track.cover.as_ref());
        if !art.is_some_and(|art| paint_cover(ui, art, cover, cover_corner)) {
            painter.rect_filled(
                cover,
                CornerRadius::same(cover_corner),
                colors.cover_placeholder,
            );
            paint_note(&painter, cover.center(), side * 0.4, colors.secondary);
        }
        // Text and controls to the right of the cover art.
        left = cover.right() + GAP;
    }
    let right = rect.right() - MARGIN;

    // The close and pin buttons in the top-right corner.
    let close = Rect::from_min_size(
        pos2(right - SMALL_BUTTON_SIZE.x, top - 4.0),
        SMALL_BUTTON_SIZE,
    );
    if button(
        ui,
        close,
        Icon::Close,
        &labels.close,
        Some(colors.secondary),
        style,
        &mut on_control,
    ) {
        command = Some(Command::Close);
    }
    let pin = close.translate(vec2(-(SMALL_BUTTON_SIZE.x + 4.0), 0.0));
    let pin_color = if view.pinned {
        colors.accent
    } else {
        colors.secondary
    };
    if button(
        ui,
        pin,
        Icon::Pin,
        &labels.pin,
        Some(pin_color),
        style,
        &mut on_control,
    ) {
        command = Some(Command::Pin(!view.pinned));
    }

    // The settings button at the right end of the last row: the volume, or
    // the playback buttons without it.
    let settings_y = if appearance.show_volume {
        volume_y
    } else {
        buttons_top + BUTTON_SIZE.y / 2.0
    };
    let settings = Rect::from_center_size(
        pos2(right - SMALL_BUTTON_SIZE.x / 2.0, settings_y),
        SMALL_BUTTON_SIZE,
    );
    if button(
        ui,
        settings,
        Icon::Settings,
        &labels.settings,
        Some(colors.secondary),
        style,
        &mut on_control,
    ) {
        command = Some(Command::OpenSettings);
    }

    let (title, artist) = match view.now_playing {
        Some(track) => (track.title.as_str(), track.artist.as_str()),
        None => (labels.nothing_playing.as_str(), ""),
    };
    // Long titles are cut with "…" instead of wrapping out of the panel,
    // and scroll while the pointer is on it.
    let scroll = ui.rect_contains_pointer(rect);
    let text_width = pin.left() - 4.0 - left;
    let title_rect = Rect::from_min_size(pos2(left, top - 2.0), vec2(text_width, 24.0));
    put_text(ui, title_rect, title, 18.0, colors.text, scroll);
    // The player button at the right end of the artist's row.
    let player_button = view.player_label().map(|label| {
        // One line, ending in "…" when the name is too long.
        let mut job = egui::text::LayoutJob::simple_singleline(
            label,
            FontId::proportional(12.0),
            colors.secondary,
        );
        job.wrap = egui::text::TextWrapping {
            max_width: PLAYER_BUTTON_MAX - PLAYER_CHEVRON - 12.0,
            max_rows: 1,
            break_anywhere: true,
            overflow_character: Some('…'),
        };
        let text = painter.layout_job(job);
        let width = (text.size().x + PLAYER_CHEVRON + 12.0).min(PLAYER_BUTTON_MAX);
        let rect = Rect::from_min_size(
            pos2(right - width, title_rect.bottom() + 1.0),
            vec2(width, 18.0),
        );
        (rect, text)
    });
    let artist_width = player_button
        .as_ref()
        .map_or(right - left, |(rect, _)| rect.left() - 6.0 - left);
    let mut menu_toggled = false;
    if let Some((rect, text)) = player_button {
        menu_toggled = player_button_ui(ui, rect, text, &labels.player, style, &mut on_control);
    }
    if !artist.is_empty() {
        let artist_rect =
            Rect::from_min_size(pos2(left, title_rect.bottom()), vec2(artist_width, 20.0));
        put_text(ui, artist_rect, artist, 14.0, colors.secondary, scroll);
    }

    // The position in the track, with the time played on the left and the
    // length on the right. Left out when the player does not tell them.
    let track = view.now_playing;
    if let Some((timeline, position)) = track
        .filter(|_| appearance.show_position)
        .and_then(|track| track.timeline.zip(track.position_at(view.now)))
    {
        let y = top + HEADER_HEIGHT + 10.0;
        let font = FontId::proportional(12.0);
        // Room for the length on both sides, the longer of the two times:
        // past an hour ("1:02:03") it is wider than the usual room.
        let length_width = painter
            .layout_no_wrap(format_time(timeline.length), font.clone(), colors.secondary)
            .size()
            .x;
        let label_width = BAR_LABEL_WIDTH.max(length_width + 10.0);
        let bar = Rect::from_min_max(
            pos2(left + label_width, y - 2.0),
            pos2(right - label_width, y + 2.0),
        );
        let length = timeline.length.as_secs_f32();
        let value = position.as_secs_f32() / length;
        let (response, shown) = slider(ui, bar, value, &labels.position, timeline.seekable);
        on_control |= response.hovered();
        paint_bar(&painter, bar, shown, colors.accent, &colors, &response);
        // Never past the end, not even by the rounding of an `f32`: players
        // ignore such a seek.
        let played = Duration::from_secs_f32(shown * length).min(timeline.length);
        // Seek once the button is released: players stutter when asked to
        // seek on every frame of a drag.
        if response.clicked() || response.drag_stopped() {
            command = Some(Command::Seek(played));
        }
        painter.text(
            pos2(left, y),
            Align2::LEFT_CENTER,
            format_time(played),
            font.clone(),
            colors.secondary,
        );
        painter.text(
            pos2(right, y),
            Align2::RIGHT_CENTER,
            format_time(timeline.length),
            font,
            colors.secondary,
        );
    }

    // Playback buttons. The icons are drawn as shapes rather than text:
    // egui's bundled fonts have no media symbols, and shapes stay sharp at
    // every scale. Shuffle and repeat show whether they are on, and are
    // grayed out when the player cannot change them; so are the others
    // when it does not accept them, or no player is there.
    let playing = track.is_some_and(|t| t.status == PlaybackStatus::Playing);
    let accepts = |accepts: fn(&Accepts) -> bool| {
        track
            .is_some_and(|track| accepts(&track.accepts))
            .then_some(colors.text)
    };
    let shuffle = track.and_then(|t| t.shuffle);
    let repeat = track.and_then(|t| t.repeat);
    let toggle_color = |on: Option<bool>| match on {
        Some(true) => Some(colors.accent),
        Some(false) => Some(colors.text),
        None => None,
    };
    // Whether each one is a toggle (shuffle, repeat), which the settings
    // may leave out.
    let buttons = [
        (
            true,
            Icon::Shuffle,
            &labels.shuffle,
            toggle_color(shuffle),
            shuffle.map(|on| Command::SetShuffle(!on)),
        ),
        (
            false,
            Icon::Previous,
            &labels.previous,
            accepts(|accepts| accepts.previous),
            Some(Command::Previous),
        ),
        (
            false,
            if playing { Icon::Pause } else { Icon::Play },
            &labels.play_pause,
            accepts(|accepts| accepts.play_pause),
            Some(Command::TogglePlayPause),
        ),
        (
            false,
            Icon::Next,
            &labels.next,
            accepts(|accepts| accepts.next),
            Some(Command::Next),
        ),
        (
            true,
            if repeat == Some(RepeatMode::Track) {
                Icon::RepeatTrack
            } else {
                Icon::Repeat
            },
            &labels.repeat,
            toggle_color(repeat.map(|mode| mode != RepeatMode::Off)),
            repeat.map(|mode| Command::SetRepeat(mode.next())),
        ),
    ];
    let shown = buttons
        .into_iter()
        .filter(|(toggle, ..)| appearance.show_shuffle_repeat || !toggle);
    let (button_width, button_gap) = playback_buttons(appearance);
    for (i, (_, icon, name, color, cmd)) in shown.enumerate() {
        let r = Rect::from_min_size(
            pos2(left + i as f32 * (button_width + button_gap), buttons_top),
            vec2(button_width, BUTTON_SIZE.y),
        );
        if button(ui, r, icon, name, color, style, &mut on_control) {
            command = cmd;
        }
    }

    // Mute button and volume bar along the bottom, with the level on the
    // right. The volume follows the pointer while the bar is held.
    if let Some(volume) = view.volume.filter(|_| appearance.show_volume) {
        let y = volume_y;
        let mute =
            Rect::from_center_size(pos2(left + SMALL_BUTTON_SIZE.x / 2.0, y), SMALL_BUTTON_SIZE);
        let icon = if volume.muted {
            Icon::SpeakerMuted
        } else {
            Icon::Speaker
        };
        if button(
            ui,
            mute,
            icon,
            &labels.mute,
            Some(colors.secondary),
            style,
            &mut on_control,
        ) {
            command = Some(Command::ToggleMute);
        }
        // Room for the wider of "100%" and the "muted" text (long in some
        // languages), so that the bar keeps its length when muting.
        let font = FontId::proportional(13.0);
        let label_width = [labels.muted.as_str(), "100%"]
            .into_iter()
            .map(|text| {
                painter
                    .layout_no_wrap(text.to_owned(), font.clone(), colors.secondary)
                    .size()
                    .x
            })
            .fold(BAR_LABEL_WIDTH - 8.0, f32::max);
        let volume_right = settings.left() - 8.0;
        let bar = Rect::from_min_max(
            pos2(mute.right() + 8.0, y - 3.0),
            pos2(volume_right - label_width - 12.0, y + 3.0),
        );
        let level = volume.level.clamp(0.0, 1.0);
        let (response, shown) = slider(ui, bar, level, &labels.volume, true);
        on_control |= response.hovered();
        let fill = if volume.muted {
            colors.muted
        } else {
            colors.accent
        };
        paint_bar(&painter, bar, shown, fill, &colors, &response);
        // Linux desktops can go over 100%: the bar is full then, but the
        // number tells.
        let held = response.is_pointer_button_down_on() || response.clicked();
        let shown_volume = Volume {
            level: if held { shown } else { volume.level },
            ..volume
        };
        if held && shown_volume.percent() != volume.percent() {
            command = Some(Command::SetVolume(shown));
        }
        // The wheel over the bar changes the volume step by step, up for
        // louder, to whole percents.
        let steps = wheel_steps(ui, &response);
        // Over 100% already, a step up must not bring it down to 100%.
        if steps < 0 || (steps > 0 && volume.level < 1.0) {
            // Nor may a step down from there.
            let most = volume.level.max(1.0);
            let stepped = (volume.level + steps as f32 * WHEEL_STEP).clamp(0.0, most);
            command = Some(Command::SetVolume((stepped * 100.0).round() / 100.0));
        }
        let label = if volume.muted {
            labels.muted.clone()
        } else {
            format!("{}%", shown_volume.percent())
        };
        painter.text(
            pos2(volume_right, y),
            Align2::RIGHT_CENTER,
            label,
            font,
            colors.secondary,
        );
    }

    // The list of players, over the panel's column, on top of the rest.
    let column = Rect::from_min_max(
        pos2(left, top - 4.0),
        pos2(right, rect.bottom() - MARGIN / 2.0),
    );
    if let Some(choice) = player_menu(ui, view, column, menu_toggled, &colors, style) {
        command = Some(Command::ChoosePlayer(choice));
    }

    if let Some(grab) = grab {
        // A drag that starts on a control (off by a few pixels from a
        // click) does not move the flyout.
        if grab.drag_started() && !on_control {
            command = Some(Command::StartMove);
        }
        // The "move" cursor on the background, and while dragging.
        if (grab.hovered() && !on_control) || grab.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Move);
        }
    }

    command
}

/// A button with an icon on a faint rounded background, brighter on hover
/// and while pressed. `color` is the icon's color, or `None` for a button
/// that cannot be used now (drawn grayed out). Returns whether it was
/// clicked, and sets `hovered` when the pointer is on it.
fn button(
    ui: &mut Ui,
    rect: Rect,
    icon: Icon,
    name: &str,
    color: Option<Color32>,
    style: ButtonStyle,
    hovered: &mut bool,
) -> bool {
    let colors = &style.colors;
    let sense = if color.is_some() {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.allocate_rect(rect, sense);
    *hovered |= response.hovered();
    // Screen readers (and tests) see the translated name.
    response.widget_info(|| WidgetInfo::labeled(Role::Button, color.is_some(), name));
    let fill = if color.is_none() {
        colors.button_idle
    } else if response.is_pointer_button_down_on() {
        colors.button_pressed
    } else if response.hovered() {
        colors.button_hovered
    } else {
        colors.button_idle
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(style.corner), fill);
    let r = 7.0_f32.min(rect.height() * 0.28);
    paint_icon(
        painter,
        icon,
        rect.center(),
        r,
        color.unwrap_or(colors.disabled),
    );
    // No tooltip: it would not fit in the small window.
    response.clicked()
}

/// The player button: the player's name and a chevron. Returns whether it
/// was clicked (which opens or closes the list of players).
fn player_button_ui(
    ui: &mut Ui,
    rect: Rect,
    text: Arc<egui::Galley>,
    name: &str,
    style: ButtonStyle,
    hovered: &mut bool,
) -> bool {
    let colors = &style.colors;
    let response = ui.allocate_rect(rect, Sense::click());
    *hovered |= response.hovered();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    let fill = if response.is_pointer_button_down_on() {
        colors.button_pressed
    } else if response.hovered() {
        colors.button_hovered
    } else {
        colors.button_idle
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(style.corner), fill);
    // The name, cut to the room there is.
    let room = Rect::from_min_max(
        pos2(rect.left() + 6.0, rect.top()),
        pos2(rect.right() - PLAYER_CHEVRON - 2.0, rect.bottom()),
    );
    let text_pos = pos2(room.left(), rect.center().y - text.size().y / 2.0);
    painter
        .with_clip_rect(room)
        .galley(text_pos, text, colors.secondary);
    // A small downward chevron.
    let (x, y) = (rect.right() - PLAYER_CHEVRON / 2.0 - 3.0, rect.center().y);
    painter.add(Shape::line(
        vec![
            pos2(x - 3.0, y - 1.5),
            pos2(x, y + 1.5),
            pos2(x + 3.0, y - 1.5),
        ],
        Stroke::new(1.3, colors.secondary),
    ));
    response.clicked()
}

/// Where the list of players keeps whether it is open.
fn player_menu_id() -> egui::Id {
    egui::Id::unique("flexflyout-player-menu")
}

/// Forgets what the panel had open (the list of players), for the host to
/// call when the flyout hides: the next appearance starts closed, also
/// after a click elsewhere on the screen, which the panel never sees.
pub fn reset(ctx: &egui::Context) {
    ctx.data_mut(|data| data.remove::<bool>(player_menu_id()));
}

/// The list of players to choose from ("Auto" first), over `area`, while
/// it is open (`toggled` opens or closes it). Returns the choice made in
/// this frame: `Some(None)` for "Auto", `Some(Some(i))` for the `i`-th
/// player. A click elsewhere closes it.
fn player_menu(
    ui: &mut Ui,
    view: &FlyoutView<'_>,
    area: Rect,
    toggled: bool,
    colors: &Palette,
    style: ButtonStyle,
) -> Option<Option<usize>> {
    let id = player_menu_id();
    let mut open = ui.data(|data| data.get_temp::<bool>(id)).unwrap_or(false);
    if toggled {
        open = !open;
        ui.data_mut(|data| data.insert_temp(id, open));
        // Drawn (or gone) in the next frame, which nothing else may ask
        // for soon (a player without a position bar).
        ui.ctx().request_repaint();
        // The click that opened it must not close it at once.
        if open {
            return None;
        }
    }
    if !open {
        return None;
    }
    // Rows of the usual height, lower when many must fit in the panel.
    let rows = 1 + view.players.len();
    let row_height = ((area.height() - 8.0) / rows as f32).clamp(MENU_ROW_MIN, MENU_ROW);
    let shown = (((area.height() - 8.0) / row_height).floor() as usize).min(rows);
    let width = area.width().min(200.0);
    let menu = Rect::from_min_size(
        pos2(area.right() - width, area.top()),
        vec2(width, shown as f32 * row_height + 8.0),
    );
    let mut chosen = None;
    let inner = egui::Area::new(id.with("area"))
        .order(egui::Order::Foreground)
        .fixed_pos(menu.min)
        .show(ui.ctx(), |ui| {
            let painter = ui.painter();
            painter.rect_filled(menu, CornerRadius::same(style.corner), colors.background);
            painter.rect_stroke(
                menu,
                CornerRadius::same(style.corner),
                Stroke::new(1.0, colors.bar_track),
                StrokeKind::Inside,
            );
            // Eats the clicks between the rows, which must not reach the
            // controls below.
            ui.interact(menu, id.with("back"), Sense::click());
            let choices = std::iter::once((
                None,
                view.labels.player_auto.as_str(),
                view.player_choice.is_none(),
            ))
            .chain(view.players.iter().enumerate().map(|(i, player)| {
                (
                    Some(i),
                    player.name.as_str(),
                    view.player_choice == Some(player.id.as_str()),
                )
            }));
            for (i, (choice, name, checked)) in choices.take(shown).enumerate() {
                let row = Rect::from_min_size(
                    pos2(menu.left() + 4.0, menu.top() + 4.0 + i as f32 * row_height),
                    vec2(menu.width() - 8.0, row_height),
                );
                let response = ui.interact(row, id.with(i), Sense::click());
                response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, checked, name));
                let painter = ui.painter();
                if response.hovered() {
                    painter.rect_filled(
                        row,
                        CornerRadius::same(style.corner),
                        colors.button_hovered,
                    );
                }
                if checked {
                    let (x, y) = (row.left() + 9.0, row.center().y);
                    painter.add(Shape::line(
                        vec![
                            pos2(x - 4.0, y),
                            pos2(x - 1.0, y + 3.0),
                            pos2(x + 4.0, y - 3.5),
                        ],
                        Stroke::new(1.6, colors.accent),
                    ));
                }
                // One line, ending in "…" when the name is too long.
                let mut job = egui::text::LayoutJob::simple_singleline(
                    name.to_owned(),
                    FontId::proportional(13.0),
                    colors.text,
                );
                job.wrap = egui::text::TextWrapping::truncate_at_width(row.width() - 24.0);
                let text = painter.layout_job(job);
                let text_pos = pos2(row.left() + 20.0, row.center().y - text.size().y / 2.0);
                painter.galley(text_pos, text, colors.text);
                if response.clicked() {
                    chosen = Some(choice);
                }
            }
        });
    let clicked_outside = ui.input(|input| {
        input.pointer.any_click()
            && input
                .pointer
                .interact_pos()
                .is_some_and(|pos| !inner.response.rect.contains(pos))
    });
    if chosen.is_some() || clicked_outside {
        ui.data_mut(|data| data.insert_temp(id, false));
        ui.ctx().request_repaint();
    }
    chosen
}

/// A bar the user can click or drag along (`enabled`), at `bar`, showing
/// `value` (0.0 to 1.0). Returns its response and the value to show: under
/// the pointer while the bar is held, else `value`.
fn slider(ui: &mut Ui, bar: Rect, value: f32, name: &str, enabled: bool) -> (Response, f32) {
    // Easier to hit than the thin bar it shows.
    let hit = bar.expand2(vec2(6.0, 8.0));
    let sense = if enabled {
        Sense::click_and_drag()
    } else {
        Sense::hover()
    };
    let response = ui.allocate_rect(hit, sense);
    response.widget_info(|| WidgetInfo::slider(enabled, f64::from(value), name));
    let held =
        response.is_pointer_button_down_on() || response.clicked() || response.drag_stopped();
    let under_pointer = response
        .interact_pointer_pos()
        .map(|pointer| ((pointer.x - bar.left()) / bar.width()).clamp(0.0, 1.0));
    let shown = match under_pointer {
        Some(pointer) if enabled && held => pointer,
        _ => value.clamp(0.0, 1.0),
    };
    (response, shown)
}

/// Whole steps the mouse wheel turned over `response` in this frame:
/// positive when turned up (away from the user). Fractions of a step (from
/// high-resolution wheels and touchpads) add up while the pointer stays.
fn wheel_steps(ui: &Ui, response: &Response) -> i32 {
    let id = response.id.with("wheel");
    if !response.contains_pointer() {
        ui.data_mut(|data| data.remove::<f32>(id));
        return 0;
    }
    let turned: f32 = ui.input(|input| {
        input
            .events
            .iter()
            .map(|event| match event {
                egui::Event::MouseWheel { unit, delta, .. } => match unit {
                    egui::MouseWheelUnit::Point => delta.y / POINTS_PER_STEP,
                    egui::MouseWheelUnit::Line | egui::MouseWheelUnit::Page => delta.y,
                },
                _ => 0.0,
            })
            .sum()
    });
    if turned == 0.0 {
        return 0;
    }
    let total = ui.data(|data| data.get_temp::<f32>(id)).unwrap_or(0.0) + turned;
    let steps = total.trunc();
    ui.data_mut(|data| data.insert_temp(id, total - steps));
    steps as i32
}

/// Paints a bar filled up to `value`, with a knob while the pointer is on it.
fn paint_bar(
    painter: &egui::Painter,
    bar: Rect,
    value: f32,
    fill: Color32,
    colors: &Palette,
    response: &Response,
) {
    let radius = CornerRadius::same((bar.height() / 2.0).round() as u8);
    painter.rect_filled(bar, radius, colors.bar_track);
    let filled = Rect::from_min_size(bar.min, vec2(bar.width() * value, bar.height()));
    painter.rect_filled(filled, radius, fill);
    if response.hovered() || response.is_pointer_button_down_on() {
        painter.circle_filled(pos2(filled.right(), bar.center().y), 6.0, colors.text);
    }
}

/// A time as the players show it: "4:05", or "1:02:03" past an hour.
pub fn format_time(time: Duration) -> String {
    let seconds = time.as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// Draws the cover art into `rect`, cropped to a square around its center
/// (video thumbnails are wide) and with corners rounded by `corner`.
/// Returns `false` for pixels that do not match the stated size, which are
/// not drawn.
///
/// The texture is uploaded once per cover and kept in egui's memory with
/// the cover it was made from.
fn paint_cover(ui: &Ui, art: &Arc<Cover>, rect: Rect, corner: u8) -> bool {
    let (width, height) = (art.width as usize, art.height as usize);
    if width == 0 || height == 0 || art.rgba.len() != width * height * 4 {
        return false;
    }
    let id = egui::Id::unique("flexflyout-cover");
    let cached: Option<(Arc<Cover>, TextureHandle)> = ui.data(|data| data.get_temp(id));
    let texture = match cached {
        // Holding the Arc keeps its address from being reused by a new
        // cover, so comparing pointers is enough.
        Some((cover, texture)) if Arc::ptr_eq(&cover, art) => texture,
        _ => {
            let image = ColorImage::from_rgba_premultiplied([width, height], &art.rgba);
            let texture = ui
                .ctx()
                .load_texture("cover", image, TextureOptions::LINEAR);
            ui.data_mut(|data| data.insert_temp(id, (Arc::clone(art), texture.clone())));
            texture
        }
    };
    let (w, h) = (width as f32, height as f32);
    let uv = if w > h {
        let margin = (1.0 - h / w) / 2.0;
        Rect::from_min_max(pos2(margin, 0.0), pos2(1.0 - margin, 1.0))
    } else {
        let margin = (1.0 - w / h) / 2.0;
        Rect::from_min_max(pos2(0.0, margin), pos2(1.0, 1.0 - margin))
    };
    egui::Image::from_texture(&texture)
        .uv(uv)
        .corner_radius(corner)
        .paint_at(ui, rect);
    true
}

/// Writes one line of text (the title, the artist) at the left edge of
/// `rect`, vertically centered. One that is too long ends in "…", or with
/// `scroll` moves along to its end and starts over.
fn put_text(ui: &mut Ui, rect: Rect, text: &str, size: f32, color: Color32, scroll: bool) {
    // Some tags have line breaks, which would stack two halves of lines.
    let one_line = text
        .contains(['\n', '\r'])
        .then(|| text.replace(['\n', '\r'], " "));
    let text = one_line.as_deref().unwrap_or(text);
    // Where it lies says which text it is; a new one starts over.
    let id = egui::Id::unique(("flexflyout-scroll", size as u32));
    let started = ui.data(|data| data.get_temp::<(String, f64)>(id));
    if scroll {
        let font = FontId::proportional(size);
        let galley = ui.painter().layout_no_wrap(text.to_owned(), font, color);
        let hidden = galley.size().x - rect.width();
        if hidden > 0.0 {
            let now = ui.input(|input| input.time);
            let started = started.filter(|(of, _)| of == text).map(|(_, at)| at);
            if started.is_none() {
                ui.data_mut(|data| data.insert_temp(id, (text.to_owned(), now)));
            }
            let elapsed = (now - started.unwrap_or(now)) as f32;
            let (offset, next) = scroll_offset(elapsed, hidden);
            let pos = pos2(
                rect.left() - offset,
                rect.center().y - galley.size().y / 2.0,
            );
            ui.painter().with_clip_rect(rect).galley(pos, galley, color);
            // It is still a label to screen readers.
            ui.allocate_rect(rect, Sense::hover())
                .widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
            ui.ctx().request_repaint_after(next);
            return;
        }
    }
    if started.is_some() {
        ui.data_mut(|data| data.remove::<(String, f64)>(id));
    }
    // `Ui::put` would center it horizontally as well.
    let layout = egui::Layout::left_to_right(egui::Align::Center);
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect).layout(layout), |ui| {
        // Not selectable: a selectable label takes the drags meant for
        // moving the pinned flyout.
        ui.add(
            egui::Label::new(RichText::new(text).size(size).color(color))
                .truncate()
                .selectable(false),
        )
    });
}

/// How far a text with `hidden` points out of sight has moved `elapsed`
/// seconds after it began to scroll, and when to draw it next: it rests at
/// its start, moves until its end shows, rests there and starts over.
fn scroll_offset(elapsed: f32, hidden: f32) -> (f32, Duration) {
    let moving = hidden / SCROLL_SPEED;
    let at = elapsed.max(0.0) % (SCROLL_REST + moving + SCROLL_REST);
    let rest = |until: f32| Duration::from_secs_f32((until - at).max(0.0)).max(SCROLL_FRAME);
    if at < SCROLL_REST {
        (0.0, rest(SCROLL_REST))
    } else if at < SCROLL_REST + moving {
        ((at - SCROLL_REST) * SCROLL_SPEED, SCROLL_FRAME)
    } else {
        (hidden, rest(SCROLL_REST + moving + SCROLL_REST))
    }
}

/// Icons of the buttons.
#[derive(Clone, Copy, Debug)]
enum Icon {
    Previous,
    Play,
    Pause,
    Next,
    Shuffle,
    Repeat,
    /// Repeat the current track.
    RepeatTrack,
    Speaker,
    SpeakerMuted,
    Pin,
    Close,
    /// A gear: the settings.
    Settings,
}

/// Draws `icon` centered on `center`, `r` points from the center to the edge.
fn paint_icon(painter: &egui::Painter, icon: Icon, center: Pos2, r: f32, color: Color32) {
    let (x, y) = (center.x, center.y);
    let line = Stroke::new(r * 0.22, color);
    // A triangle pointing right (or left), `r` wide on each side of `x`.
    let triangle = |x: f32, right: bool| {
        let (tip, base) = if right {
            (x + r, x - r)
        } else {
            (x - r, x + r)
        };
        vec![pos2(base, y - r), pos2(tip, y), pos2(base, y + r)]
    };
    // A small arrowhead with its tip at `tip`, pointing along (dx, dy).
    let arrowhead = |tip: Pos2, dx: f32, dy: f32| {
        let size = r * 0.45;
        let back = pos2(tip.x - dx * size, tip.y - dy * size);
        // Perpendicular to the direction.
        let (px, py) = (-dy * size * 0.8, dx * size * 0.8);
        Shape::convex_polygon(
            vec![
                tip,
                pos2(back.x + px, back.y + py),
                pos2(back.x - px, back.y - py),
            ],
            color,
            Stroke::NONE,
        )
    };
    let bar = |x: f32| Rect::from_center_size(pos2(x, y), vec2(r * 0.4, r * 2.0));
    match icon {
        Icon::Play => {
            let shape = triangle(x + r * 0.15, true);
            painter.add(Shape::convex_polygon(shape, color, Stroke::NONE));
        }
        Icon::Pause => {
            painter.rect_filled(bar(x - r * 0.45), 1.0, color);
            painter.rect_filled(bar(x + r * 0.45), 1.0, color);
        }
        Icon::Previous => {
            painter.rect_filled(bar(x - r * 0.8), 1.0, color);
            painter.add(Shape::convex_polygon(
                triangle(x + r * 0.2, false),
                color,
                Stroke::NONE,
            ));
        }
        Icon::Next => {
            painter.rect_filled(bar(x + r * 0.8), 1.0, color);
            painter.add(Shape::convex_polygon(
                triangle(x - r * 0.2, true),
                color,
                Stroke::NONE,
            ));
        }
        Icon::Shuffle => {
            // Two crossing paths, each ending in an arrowhead on the right.
            let (from_top, to_bottom) = (pos2(x - r, y - r * 0.6), pos2(x + r * 0.7, y + r * 0.6));
            let (from_bottom, to_top) = (pos2(x - r, y + r * 0.6), pos2(x + r * 0.7, y - r * 0.6));
            painter.line_segment([from_top, to_bottom], line);
            painter.line_segment([from_bottom, to_top], line);
            painter.add(arrowhead(pos2(x + r * 1.1, y + r * 0.6), 1.0, 0.0));
            painter.add(arrowhead(pos2(x + r * 1.1, y - r * 0.6), 1.0, 0.0));
        }
        Icon::Repeat | Icon::RepeatTrack => {
            // A loop with an arrowhead on its top edge.
            let rect = Rect::from_center_size(center, vec2(r * 2.0, r * 1.3));
            painter.rect_stroke(
                rect,
                CornerRadius::same((r * 0.5) as u8),
                line,
                StrokeKind::Middle,
            );
            painter.add(arrowhead(pos2(x + r * 0.45, rect.top()), 1.0, 0.0));
            if matches!(icon, Icon::RepeatTrack) {
                painter.text(
                    center,
                    Align2::CENTER_CENTER,
                    "1",
                    FontId::proportional(r * 1.2),
                    color,
                );
            }
        }
        Icon::Speaker | Icon::SpeakerMuted => {
            // The box and the cone.
            let body =
                Rect::from_min_max(pos2(x - r, y - r * 0.35), pos2(x - r * 0.5, y + r * 0.35));
            painter.rect_filled(body, 0.0, color);
            painter.add(Shape::convex_polygon(
                vec![
                    pos2(x - r * 0.5, y - r * 0.35),
                    pos2(x, y - r * 0.85),
                    pos2(x, y + r * 0.85),
                    pos2(x - r * 0.5, y + r * 0.35),
                ],
                color,
                Stroke::NONE,
            ));
            if matches!(icon, Icon::SpeakerMuted) {
                // A cross where the sound waves would be.
                let (a, b) = (x + r * 0.3, x + r);
                painter.line_segment([pos2(a, y - r * 0.35), pos2(b, y + r * 0.35)], line);
                painter.line_segment([pos2(a, y + r * 0.35), pos2(b, y - r * 0.35)], line);
            } else {
                // Two sound waves.
                for radius in [r * 0.5, r * 0.95] {
                    painter.add(Shape::line(arc(pos2(x, y), radius, 0.8), line));
                }
            }
        }
        Icon::Settings => {
            // Eight teeth around a ring, with a hole in the middle.
            let teeth = r * 0.95;
            for i in 0..8 {
                let angle = i as f32 * std::f32::consts::FRAC_PI_4;
                let (s, c) = angle.sin_cos();
                painter.line_segment(
                    [
                        pos2(x + c * r * 0.5, y + s * r * 0.5),
                        pos2(x + c * teeth, y + s * teeth),
                    ],
                    Stroke::new(r * 0.32, color),
                );
            }
            painter.circle_stroke(center, r * 0.55, Stroke::new(r * 0.3, color));
        }
        Icon::Close => {
            let d = r * 0.75;
            painter.line_segment([pos2(x - d, y - d), pos2(x + d, y + d)], line);
            painter.line_segment([pos2(x - d, y + d), pos2(x + d, y - d)], line);
        }
        Icon::Pin => {
            // An upright push pin: the cap, the body, the collar and the
            // needle.
            let part = |top: f32, bottom: f32, half_width: f32| {
                Rect::from_min_max(
                    pos2(x - r * half_width, y + r * top),
                    pos2(x + r * half_width, y + r * bottom),
                )
            };
            painter.rect_filled(part(-1.0, -0.7, 0.5), 1.0, color);
            painter.rect_filled(part(-0.7, 0.05, 0.3), 0.0, color);
            painter.rect_filled(part(0.05, 0.35, 0.75), 1.0, color);
            painter.line_segment(
                [pos2(x, y + r * 0.35), pos2(x, y + r * 1.15)],
                Stroke::new(r * 0.16, color),
            );
        }
    }
}

/// Points of an arc around `center`, opening to the right, `half_angle`
/// radians up and down from the horizontal.
fn arc(center: Pos2, radius: f32, half_angle: f32) -> Vec<Pos2> {
    const STEPS: usize = 8;
    (0..=STEPS)
        .map(|i| {
            let angle = -half_angle + 2.0 * half_angle * i as f32 / STEPS as f32;
            pos2(
                center.x + radius * angle.cos(),
                center.y + radius * angle.sin(),
            )
        })
        .collect()
}

/// Draws a musical note (the cover art placeholder), `size` points tall.
fn paint_note(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    let head_r = size * 0.18;
    let head = pos2(center.x - size * 0.12, center.y + size * 0.5 - head_r);
    let stem_x = head.x + head_r * 0.9;
    let top = center.y - size * 0.5;
    painter.circle_filled(head, head_r, color);
    painter.line_segment(
        [pos2(stem_x, head.y), pos2(stem_x, top)],
        Stroke::new(size * 0.06, color),
    );
    // The flag.
    painter.line_segment(
        [
            pos2(stem_x, top),
            pos2(stem_x + size * 0.28, top + size * 0.22),
        ],
        Stroke::new(size * 0.06, color),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable as _;
    use flexflyout_core::Timeline;

    fn labels() -> Labels {
        Labels {
            nothing_playing: "Nothing playing".into(),
            muted: "Muted".into(),
            previous: "Previous".into(),
            play_pause: "Play / pause".into(),
            next: "Next".into(),
            position: "Position".into(),
            shuffle: "Shuffle".into(),
            repeat: "Repeat".into(),
            volume: "Volume".into(),
            mute: "Mute".into(),
            pin: "Pin".into(),
            close: "Close".into(),
            settings: "Settings".into(),
            player: "Player".into(),
            player_auto: "Auto".into(),
            expand: "Show all".into(),
        }
    }

    /// Two players, the second one playing.
    static PLAYERS: std::sync::LazyLock<Vec<Player>> = std::sync::LazyLock::new(|| {
        vec![
            Player {
                id: "Spotify.exe".into(),
                name: "Spotify".into(),
            },
            Player {
                id: "Chrome".into(),
                name: "Google Chrome".into(),
            },
        ]
    });

    /// A playing track one minute long, 15 seconds in, with shuffle off and
    /// repeat off.
    fn track(now: Instant) -> NowPlaying {
        NowPlaying {
            title: "Title".into(),
            artist: "Artist".into(),
            status: PlaybackStatus::Playing,
            timeline: Some(Timeline {
                position: Duration::from_secs(15),
                updated: now,
                length: Duration::from_secs(60),
                seekable: true,
                rate: 1.0,
            }),
            repeat: Some(RepeatMode::Off),
            shuffle: Some(false),
            ..NowPlaying::default()
        }
    }

    /// The default appearance, which shows everything.
    static DEFAULT: std::sync::LazyLock<Appearance> = std::sync::LazyLock::new(Appearance::default);

    /// Draws the panel in a test harness and collects the commands.
    fn harness<'a>(
        track: &'a NowPlaying,
        labels: &'a Labels,
        now: Instant,
    ) -> Harness<'a, Vec<Command>> {
        harness_with(track, labels, now, false, &DEFAULT)
    }

    /// Draws the panel over the whole window, as the hosts do (the harness
    /// keeps a margin otherwise, and the rows would not have their width).
    fn draw_whole(ui: &mut Ui, view: &FlyoutView<'_>) -> Option<Command> {
        let window = ui.ctx().content_rect();
        ui.scope_builder(egui::UiBuilder::new().max_rect(window), |ui| {
            ui.set_clip_rect(window);
            draw(ui, view)
        })
        .inner
    }

    /// [`harness`], pinned or not, with the given appearance.
    fn harness_with<'a>(
        track: &'a NowPlaying,
        labels: &'a Labels,
        now: Instant,
        pinned: bool,
        appearance: &'a Appearance,
    ) -> Harness<'a, Vec<Command>> {
        Harness::builder()
            .with_size(panel_size(appearance))
            .build_ui_state(
                move |ui, commands: &mut Vec<Command>| {
                    let view = FlyoutView {
                        now_playing: Some(track),
                        volume: Some(Volume {
                            level: 0.42,
                            muted: false,
                        }),
                        pinned,
                        now,
                        background_opacity: 0.9,
                        appearance,
                        theme: appearance.theme.resolved(Theme::Dark),
                        desktop: DesktopColors::default(),
                        labels,
                        players: &PLAYERS,
                        player_choice: None,
                        current_player: Some("Chrome"),
                    };
                    commands.extend(draw_whole(ui, &view));
                },
                Vec::new(),
            )
    }

    #[test]
    fn buttons_send_their_commands() {
        let now = Instant::now();
        let track = track(now);
        let labels = labels();
        let mut harness = harness(&track, &labels, now);
        for (name, expected) in [
            ("Close", Command::Close),
            ("Settings", Command::OpenSettings),
            ("Previous", Command::Previous),
            ("Play / pause", Command::TogglePlayPause),
            ("Next", Command::Next),
            ("Shuffle", Command::SetShuffle(true)),
            ("Repeat", Command::SetRepeat(RepeatMode::List)),
            ("Mute", Command::ToggleMute),
            ("Pin", Command::Pin(true)),
        ] {
            harness.get_by_label(name).click();
            harness.run();
            assert_eq!(harness.state().last(), Some(&expected), "button {name}");
        }
        assert_eq!(harness.state().len(), 9);
    }

    #[test]
    fn only_a_pinned_flyout_can_be_dragged_by_its_background() {
        let now = Instant::now();
        let track = track(now);
        let labels = labels();
        for pinned in [false, true] {
            let mut harness = harness_with(&track, &labels, now, pinned, &DEFAULT);
            // Right of the playback buttons: nothing but the background.
            let (from, to) = (pos2(370.0, 96.0), pos2(300.0, 130.0));
            harness.hover_at(from);
            harness.drag_at(from);
            harness.run();
            harness.hover_at(to);
            harness.run();
            harness.drop_at(to);
            harness.run();
            let moved = harness.state().contains(&Command::StartMove);
            assert_eq!(moved, pinned, "pinned: {pinned}");
        }
    }

    #[test]
    fn without_a_player_the_playback_buttons_do_nothing() {
        let labels = labels();
        let mut harness = Harness::builder()
            .with_size(panel_size(&DEFAULT))
            .build_ui_state(
                |ui, commands: &mut Vec<Command>| {
                    let view = FlyoutView {
                        now_playing: None,
                        volume: None,
                        pinned: false,
                        now: Instant::now(),
                        background_opacity: 0.9,
                        appearance: &DEFAULT,
                        theme: Theme::Dark,
                        desktop: DesktopColors::default(),
                        labels: &labels,
                        players: &[],
                        player_choice: None,
                        current_player: None,
                    };
                    commands.extend(draw_whole(ui, &view));
                },
                Vec::new(),
            );
        harness.get_by_label("Nothing playing");
        for name in ["Previous", "Play / pause", "Next"] {
            harness.get_by_label(name).click();
            harness.run();
        }
        assert_eq!(harness.state(), &[]);
    }

    #[test]
    fn controls_the_player_lacks_do_nothing() {
        let now = Instant::now();
        let track = NowPlaying {
            repeat: None,
            shuffle: None,
            ..track(now)
        };
        let labels = labels();
        let mut harness = harness(&track, &labels, now);
        for name in ["Shuffle", "Repeat"] {
            harness.get_by_label(name).click();
            harness.run();
        }
        assert_eq!(harness.state(), &[]);
    }

    #[test]
    fn a_control_the_player_does_not_accept_now_does_nothing() {
        let now = Instant::now();
        let track = NowPlaying {
            accepts: Accepts {
                next: false,
                ..Accepts::default()
            },
            ..track(now)
        };
        let labels = labels();
        let mut harness = harness(&track, &labels, now);
        for name in ["Next", "Previous"] {
            harness.get_by_label(name).click();
            harness.run();
        }
        assert_eq!(harness.state(), &[Command::Previous]);
    }

    #[test]
    fn clicking_the_bars_seeks_and_sets_the_volume() {
        let now = Instant::now();
        let track = track(now);
        let labels = labels();
        let mut harness = harness(&track, &labels, now);
        // Click three quarters along each bar.
        for name in ["Position", "Volume"] {
            let rect = harness.get_by_label(name).rect();
            let pos = pos2(
                rect.left() + 6.0 + (rect.width() - 12.0) * 0.75,
                rect.center().y,
            );
            harness.hover_at(pos);
            harness.drag_at(pos);
            harness.run();
            harness.drop_at(pos);
            harness.run();
        }
        let commands = harness.state();
        let seek = commands.iter().find_map(|c| match c {
            Command::Seek(position) => Some(position.as_secs_f32()),
            _ => None,
        });
        let volume = commands.iter().find_map(|c| match c {
            Command::SetVolume(level) => Some(*level),
            _ => None,
        });
        let seek = seek.expect("a seek");
        assert!((seek - 45.0).abs() < 1.0, "seek to {seek}");
        let volume = volume.expect("a volume change");
        assert!((volume - 0.75).abs() < 0.02, "volume {volume}");
    }

    /// The mouse wheel turned by `notches`, up when positive.
    fn wheel(notches: f32) -> egui::Event {
        egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: vec2(0.0, notches),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: egui::Modifiers::NONE,
        }
    }

    #[test]
    fn the_wheel_over_the_volume_bar_steps_the_volume() {
        let now = Instant::now();
        let track = track(now);
        let labels = labels();
        // The volume stays at 42% here: every step starts from there.
        let mut harness = harness(&track, &labels, now);
        let bar = harness.get_by_label("Volume").rect().center();
        harness.hover_at(bar);
        harness.run();
        harness.event(wheel(1.0));
        harness.run();
        assert_eq!(harness.state().last(), Some(&Command::SetVolume(0.44)));
        harness.event(wheel(-2.0));
        harness.run();
        assert_eq!(harness.state().last(), Some(&Command::SetVolume(0.38)));
        // Half notches (a high-resolution wheel) add up to a step.
        let count = harness.state().len();
        harness.event(wheel(0.5));
        harness.run();
        assert_eq!(harness.state().len(), count);
        harness.event(wheel(0.5));
        harness.run();
        assert_eq!(harness.state().last(), Some(&Command::SetVolume(0.44)));
        // Elsewhere on the panel the wheel does nothing.
        let count = harness.state().len();
        harness.hover_at(harness.get_by_label("Title").rect().center());
        harness.run();
        harness.event(wheel(1.0));
        harness.run();
        assert_eq!(harness.state().len(), count);
    }

    #[test]
    fn the_player_button_lists_the_players_to_choose_from() {
        let now = Instant::now();
        let track = track(now);
        let labels = labels();
        let mut harness = harness(&track, &labels, now);
        // The button names the player shown; the list is closed.
        harness.get_by_label("Player");
        assert!(harness.query_by_label("Auto").is_none());
        harness.get_by_label("Player").click();
        harness.run();
        // Open: "Auto" (chosen) and both players.
        harness.get_by_label("Auto");
        harness.get_by_label("Spotify").click();
        harness.run();
        assert_eq!(
            harness.state().last(),
            Some(&Command::ChoosePlayer(Some(0)))
        );
        // Choosing closes it; opening it again and choosing "Auto".
        harness.run();
        assert!(harness.query_by_label("Auto").is_none());
        harness.get_by_label("Player").click();
        harness.run();
        harness.get_by_label("Auto").click();
        harness.run();
        assert_eq!(harness.state().last(), Some(&Command::ChoosePlayer(None)));
        // Left open when the flyout hides, it starts closed next time.
        harness.get_by_label("Player").click();
        harness.run();
        harness.get_by_label("Auto");
        reset(&harness.ctx);
        harness.run();
        assert!(harness.query_by_label("Auto").is_none());
    }

    #[test]
    fn the_new_track_panel_shows_the_track_and_opens_the_flyout() {
        let now = Instant::now();
        let track = track(now);
        let labels = labels();
        let mut harness = Harness::builder()
            .with_size(compact_size(&DEFAULT))
            .build_ui_state(
                |ui, commands: &mut Vec<Command>| {
                    let view = FlyoutView {
                        now_playing: Some(&track),
                        volume: None,
                        pinned: false,
                        now,
                        background_opacity: 0.9,
                        appearance: &DEFAULT,
                        theme: Theme::Light,
                        desktop: DesktopColors::default(),
                        labels: &labels,
                        players: &[],
                        player_choice: None,
                        current_player: None,
                    };
                    commands.extend(draw_compact(ui, &view));
                },
                Vec::new(),
            );
        harness.get_by_label("Title");
        harness.get_by_label("Artist");
        harness.get_by_label("Show all").click();
        harness.run();
        assert_eq!(harness.state().as_slice(), &[Command::Expand]);
        // Smaller than the flyout, and narrower without the cover art.
        let size = compact_size(&DEFAULT);
        assert!(size.x < panel_size(&DEFAULT).x && size.y < panel_size(&DEFAULT).y);
        let without = Appearance {
            show_cover_art: false,
            ..Appearance::default()
        };
        assert!(compact_size(&without).x < size.x);
    }

    #[test]
    fn shows_the_track_and_the_times() {
        let now = Instant::now();
        let track = NowPlaying {
            status: PlaybackStatus::Paused,
            ..track(now)
        };
        let labels = labels();
        let harness = harness(&track, &labels, now);
        harness.get_by_label("Title");
        harness.get_by_label("Artist");
        harness.get_by_label("Position");
    }

    #[test]
    fn the_panel_gets_smaller_without_its_parts() {
        let all = Appearance::default();
        assert_eq!(panel_size(&all), vec2(400.0, 164.0));
        let without = |change: fn(&mut Appearance)| {
            let mut appearance = all.clone();
            change(&mut appearance);
            panel_size(&appearance)
        };
        // The cover art is as tall as the content, so it narrows the panel
        // when a row goes.
        assert_eq!(without(|a| a.show_cover_art = false), vec2(254.0, 164.0));
        assert_eq!(without(|a| a.show_position = false), vec2(384.0, 148.0));
        // Without the volume row, the settings button goes after the
        // playback buttons, which takes room unless shuffle and repeat go.
        assert_eq!(without(|a| a.show_volume = false), vec2(398.0, 126.0));
        let compact = |a: &mut Appearance| {
            a.show_volume = false;
            a.show_shuffle_repeat = false;
        };
        assert_eq!(without(compact), vec2(362.0, 126.0));
        assert_eq!(without(|a| a.show_shuffle_repeat = false), panel_size(&all));
    }

    #[test]
    fn a_widened_panel_gives_the_room_to_the_title_and_keeps_its_edges() {
        let now = Instant::now();
        let track = track(now);
        let labels = labels();
        let default = panel_size(&DEFAULT);
        let mut last = 0.0;
        for extra_width in [0, 40, 300] {
            let appearance = Appearance {
                extra_width,
                ..Appearance::default()
            };
            let extra = f32::from(extra_width);
            assert_eq!(panel_size(&appearance), default + vec2(extra, 0.0));
            let compact = compact_size(&DEFAULT) + vec2(extra, 0.0);
            assert_eq!(compact_size(&appearance), compact);
            let harness = harness_with(&track, &labels, now, false, &appearance);
            let rect = |name: &str| harness.get_by_label(name).rect();
            assert!((rect("Shuffle").left() - rect("Mute").left()).abs() < 0.01);
            assert!((rect("Repeat").right() - rect("Settings").right()).abs() < 0.01);
            assert!(rect("Next").left() > rect("Play / pause").right());
            assert!(rect("Volume").width() > last);
            last = rect("Volume").width();
        }
    }

    #[test]
    fn dragging_to_the_end_seeks_within_the_track() {
        let now = Instant::now();
        let labels = labels();
        // As an `f32` in seconds, this length is a little longer.
        let length = Duration::from_micros(245_333_340);
        assert!(Duration::from_secs_f32(length.as_secs_f32()) > length);
        let mut track = track(now);
        if let Some(timeline) = &mut track.timeline {
            timeline.length = length;
        }
        let mut harness = harness(&track, &labels, now);
        let rect = harness.get_by_label("Position").rect();
        harness.hover_at(rect.center());
        harness.drag_at(rect.center());
        harness.run();
        let end = pos2(rect.right() + 20.0, rect.center().y);
        harness.hover_at(end);
        harness.run();
        harness.drop_at(end);
        harness.run();
        // MPRIS players ignore a position past the end.
        assert_eq!(harness.state().last(), Some(&Command::Seek(length)));
    }

    #[test]
    fn a_title_of_several_lines_scrolls_in_one() {
        let now = Instant::now();
        let labels = labels();
        let title = "A title much too long for the room\nthere is in the panel";
        let track = NowPlaying {
            title: title.into(),
            timeline: None,
            ..track(now)
        };
        let mut harness = harness(&track, &labels, now);
        harness.hover_at(pos2(60.0, 60.0));
        harness.step();
        harness.step();
        let tallest = harness
            .output()
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                Shape::Text(text) => Some(text.galley.rows.len()),
                _ => None,
            })
            .max();
        assert_eq!(tallest, Some(1));
    }

    #[test]
    fn a_long_title_scrolls_under_the_pointer_only() {
        let now = Instant::now();
        let labels = labels();
        let title = "A title much too long for the room there is in the panel";
        let track = NowPlaying {
            title: title.into(),
            timeline: None,
            ..track(now)
        };
        let mut harness = harness(&track, &labels, now);
        let scrolling = |harness: &Harness<'_, Vec<Command>>| {
            let id = egui::Id::unique(("flexflyout-scroll", 18_u32));
            harness
                .ctx
                .data(|data| data.get_temp::<(String, f64)>(id))
                .is_some()
        };
        harness.get_by_label(title);
        assert!(!scrolling(&harness));
        harness.hover_at(pos2(60.0, 60.0));
        harness.step();
        harness.step();
        assert!(scrolling(&harness));
        harness.get_by_label(title);
        harness.event(egui::Event::PointerGone);
        harness.step();
        harness.step();
        assert!(!scrolling(&harness));
    }

    #[test]
    fn scrolling_rests_at_both_ends_and_starts_over() {
        let hidden = 90.0;
        assert_eq!(scroll_offset(0.0, hidden).0, 0.0);
        assert_eq!(
            scroll_offset(0.25, hidden),
            (0.0, Duration::from_millis(750))
        );
        // One second of moving, after the rest.
        assert_eq!(scroll_offset(2.0, hidden), (60.0, SCROLL_FRAME));
        assert_eq!(scroll_offset(3.0, hidden).0, hidden);
        assert_eq!(scroll_offset(3.5, hidden).0, 0.0);
    }

    #[test]
    fn hidden_parts_are_left_out_and_settings_stays_reachable() {
        let now = Instant::now();
        let track = track(now);
        let labels = labels();
        // Every combination of the four parts, in both themes and with
        // square corners too: nothing may panic, the parts that are off are
        // missing, and the settings button can still be clicked.
        for bits in 0..32_u8 {
            let appearance = Appearance {
                theme: if bits & 16 == 0 {
                    Theme::Dark
                } else {
                    Theme::Light
                },
                corner_radius: if bits % 3 == 0 { 0 } else { 32 },
                show_cover_art: bits & 1 != 0,
                show_position: bits & 2 != 0,
                show_shuffle_repeat: bits & 4 != 0,
                show_volume: bits & 8 != 0,
                ..Appearance::default()
            };
            let mut harness = harness_with(&track, &labels, now, false, &appearance);
            for (name, shown) in [
                ("Position", appearance.show_position),
                ("Shuffle", appearance.show_shuffle_repeat),
                ("Repeat", appearance.show_shuffle_repeat),
                ("Volume", appearance.show_volume),
                ("Mute", appearance.show_volume),
            ] {
                let found = harness.query_by_label(name).is_some();
                assert_eq!(found, shown, "{name} with {appearance:?}");
            }
            harness.get_by_label("Settings").click();
            harness.run();
            assert_eq!(
                harness.state().last(),
                Some(&Command::OpenSettings),
                "{appearance:?}"
            );
            // The settings button does not cover another control.
            let settings = harness.get_by_label("Settings").rect();
            for name in ["Close", "Pin", "Next", "Repeat", "Volume"] {
                if let Some(other) = harness.query_by_label(name) {
                    assert!(
                        !settings.intersects(other.rect()),
                        "Settings over {name} with {appearance:?}"
                    );
                }
            }
            // Everything that is drawn lies inside the panel.
            let size = panel_size(&appearance);
            for name in ["Settings", "Close", "Pin", "Next"] {
                let rect = harness.get_by_label(name).rect();
                assert!(
                    rect.min.x >= 0.0 && rect.max.x <= size.x && rect.max.y <= size.y,
                    "{name} at {rect:?} with {appearance:?}"
                );
            }
        }
    }

    #[test]
    fn the_rows_line_up_with_the_column() {
        let now = Instant::now();
        let track = track(now);
        let labels = labels();
        let harness = harness(&track, &labels, now);
        let rect = |name: &str| harness.get_by_label(name).rect();
        assert!((rect("Shuffle").left() - rect("Mute").left()).abs() < 0.01);
        assert!((rect("Repeat").right() - rect("Settings").right()).abs() < 0.01);
        assert!((rect("Repeat").right() - rect("Close").right()).abs() < 0.01);
    }

    #[test]
    fn the_position_bar_leaves_room_for_long_times() {
        let now = Instant::now();
        let labels = labels();
        let mut widths = Vec::new();
        for length in [60, 36_000] {
            let mut track = track(now);
            if let Some(timeline) = &mut track.timeline {
                timeline.length = Duration::from_secs(length);
            }
            let harness = harness(&track, &labels, now);
            widths.push(harness.get_by_label("Position").rect().width());
        }
        assert!(widths[1] < widths[0], "{widths:?}");
    }

    #[test]
    fn times_are_formatted_like_players_do() {
        assert_eq!(format_time(Duration::from_secs(0)), "0:00");
        assert_eq!(format_time(Duration::from_secs(245)), "4:05");
        assert_eq!(format_time(Duration::from_secs(3723)), "1:02:03");
    }

    #[test]
    fn cover_art_is_drawn_or_replaced_when_broken() {
        let now = Instant::now();
        let labels = labels();
        // A wide 4 × 2 image (cropped to a square) and one whose pixels do
        // not match its size: neither may panic.
        for rgba_len in [4 * 2 * 4, 5] {
            let track = NowPlaying {
                title: "Title".into(),
                cover: Some(Arc::new(Cover {
                    width: 4,
                    height: 2,
                    rgba: vec![255; rgba_len],
                })),
                ..NowPlaying::default()
            };
            let mut harness = harness(&track, &labels, now);
            harness.run();
            let textures = harness.ctx.tex_manager().read().num_allocated();
            // The font atlas, plus the cover when it is valid.
            let expected = if rgba_len == 32 { 2 } else { 1 };
            assert_eq!(textures, expected, "pixels: {rgba_len}");
        }
    }
}
