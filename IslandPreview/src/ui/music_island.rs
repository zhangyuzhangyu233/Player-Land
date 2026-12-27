//! Floating Audio Dynamic Island (audio counterpart to Video Picture-in-Picture).
//!
//! Design highlights:
//! - True floating translucent charcoal pill capsule (`PILL_H = 40pt`) over a 100% transparent
//!   click-through native `Overlay` (`OverlayInput::Regions`, `.hit()` strictly on the island).
//! - Circular vinyl disc in BOTH resting (`30 × 30` with a 5pt inset)
//!   and expanded (`56 × 56` circle) states, rotating continuously via Rune's GPU `LoopSpec::rotation`
//!   while playing without interrupting angle across resting <-> expanded morphs.
//! - Resting lyric (or FULL `Title · Artist` during intro/interlude) is optically centered inside
//!   the remaining space to the right of the disc (`[DISC_RIGHT .. sw]`), compensating for the
//!   right semicircular cap, with Apple Music upward roll (`Transition::roll(Edge::Bottom)` +
//!   `0.94` scale + soft vertical `clip_fade`).
//! - Expanded Dynamic Island Card (`min 376 × 158`, dynamically widening up to canvas/screen limit
//!   whenever a lyric line is long so lyrics never truncate):
//!   - Clicking the spinning circular vinyl disc returns directly to the main window (no separate
//!     return button cluttering the top bar).
//!   - Displays compact song title/artist on row 1, live Apple Music rolling lyric on row 2,
//!     persistent scrub timeline on row 3, and transport controls with hover volume on row 4.
//!   - Switching playback order / mute / track / wheel while expanded NEVER collapses the island.
//! - Screen-edge-aware expansion anchoring (`DockAnchor`): blooms downward from top, upward from
//!   bottom, rightward from left, leftward from right, and strictly clamps inside monitor bounds.

use super::*;
use crate::covers::CoverKey;
use crate::IslandDrop;
use crate::settings::{PlayOrder, Settings};
use rune::{
    Drag, Edge, LineCap, LoopSpec, NativeSurface, OverlayPlacement, Phase, Pixels, Shape, Spring,
    TextEdit, WheelEvent, canvas, text_input,
};
use std::sync::Arc;

pub(crate) const AUDIO_OVERLAY_W: f32 = 680.;
pub(crate) const AUDIO_OVERLAY_H: f32 = 380.;

const MARGIN_X: f32 = 16.;
const MARGIN_TOP: f32 = 10.;
const MARGIN_BOTTOM: f32 = 24.;

const PILL_H: f32 = 40.;
const DROP_PILL_H: f32 = 52.;
pub(super) const REBOUND: Spring = Spring::new(0.34, 0.34);
pub(super) const EXPAND: Spring = Spring::new(0.39, 0.32);
pub(super) const COLLAPSE: Spring = Spring::new(0.35, 0.24);
const ENTRANCE: Spring = Spring::new(0.35, 0.34);
const COVER_INSET: f32 = 5.;
const COVER_REST: f32 = PILL_H - 2. * COVER_INSET;
const DISC_RIGHT: f32 = COVER_INSET + COVER_REST;
const PILL_MIN_W: f32 = 156.;
const PILL_MAX_W: f32 = 620.;
/// Optical horizontal padding inside the post-disc zone `[DISC_RIGHT .. sw]`:
/// `REST_RIGHT_PAD` matches the 20pt semicircular end-cap so text sits visually centered
/// between the disc and the curved right edge instead of drifting rightward.
const REST_LEFT_PAD: f32 = 11.;
const REST_RIGHT_PAD: f32 = 20.;

const EXP_W: f32 = 376.;
const EXP_H: f32 = 158.;
const COVER_EXP: f32 = 56.;
const EXP_INSET: f32 = 14.;
const EXP_META_LEFT: f32 = EXP_INSET + COVER_EXP + 14.;
const EXP_RIGHT_PAD: f32 = 16.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum AnchorX {
    Left,
    #[default]
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum AnchorY {
    #[default]
    Top,
    Bottom,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DockAnchor {
    pub(crate) x: AnchorX,
    pub(crate) y: AnchorY,
}

/// Computes the local top-left `(sx, sy)` of a surface `(sw, sh)` inside `(w, h)` anchored to
/// `anchor` with optional elastic pull `(dx, dy)`, strictly clamped inside canvas bounds.
pub(crate) fn anchored_origin(
    w: f32,
    h: f32,
    sw: f32,
    sh: f32,
    anchor: DockAnchor,
    dx: f32,
    dy: f32,
) -> (f32, f32) {
    let base_x = match anchor.x {
        AnchorX::Left => MARGIN_X,
        AnchorX::Center => (w - sw) * 0.5,
        AnchorX::Right => w - MARGIN_X - sw,
    };
    let base_y = match anchor.y {
        AnchorY::Top => MARGIN_TOP,
        AnchorY::Bottom => h - MARGIN_BOTTOM - sh,
    };
    let max_x = (w - sw - 4.).max(4.);
    let max_y = (h - sh - 4.).max(4.);
    let sx = (base_x + dx).clamp(4., max_x);
    let sy = (base_y + dy).clamp(4., max_y);
    (sx, sy)
}

/// Resolves the edge-aware `DockAnchor` and clamped overlay window origin `[win_x, win_y]` in
/// logical global points from the pill's screen rect `[px, py, pw, ph]` and display `work_area`
/// `[wx, wy, ww, wh]`.
pub(crate) fn resolve_anchor_and_frame(
    pill_screen: [f32; 4],
    work_area: [f32; 4],
    canvas_w: f32,
    canvas_h: f32,
) -> (DockAnchor, [f32; 2]) {
    let [px, py, pw, ph] = pill_screen;
    let [wx, wy, ww, wh] = work_area;

    let clamped_px = px.clamp(wx + 8., (wx + ww - pw - 8.).max(wx + 8.));
    let clamped_py = py.clamp(wy + 6., (wy + wh - ph - 6.).max(wy + 6.));

    let dist_left = clamped_px - wx;
    let dist_right = (wx + ww) - (clamped_px + pw);
    let dist_top = clamped_py - wy;
    let dist_bottom = (wy + wh) - (clamped_py + ph);

    let side_threshold = (canvas_w * 0.34).min(230.);
    let x = if dist_left < side_threshold && dist_left <= dist_right {
        AnchorX::Left
    } else if dist_right < side_threshold && dist_right < dist_left {
        AnchorX::Right
    } else {
        AnchorX::Center
    };

    let y = if dist_bottom < EXP_H + 24. || (dist_bottom < dist_top && dist_bottom < wh * 0.35) {
        AnchorY::Bottom
    } else {
        AnchorY::Top
    };

    let anchor = DockAnchor { x, y };
    let (local_x, local_y) = anchored_origin(canvas_w, canvas_h, pw, ph, anchor, 0., 0.);
    let ideal_win_x = clamped_px - local_x;
    let ideal_win_y = clamped_py - local_y;
    let win_x = ideal_win_x.clamp(wx, (wx + ww - canvas_w).max(wx));
    let win_y = ideal_win_y.clamp(wy, (wy + wh - canvas_h).max(wy));
    (anchor, [win_x.round(), win_y.round()])
}

fn work_area_for_point(cx: f32, cy: f32) -> Option<[f32; 4]> {
    let list = rune::displays();
    if list.is_empty() {
        return None;
    }
    let primary_origin = list
        .iter()
        .find(|d| d.primary)
        .map(|d| d.position)
        .unwrap_or((0, 0));
    let to_rect = |d: &rune::Display| -> [f32; 4] {
        let scale = if d.scale.is_finite() && d.scale > 0. {
            d.scale
        } else {
            1.0
        };
        let ((wx, wy), (ww, wh)) = d.work_area();
        [
            ((f64::from(wx) - f64::from(primary_origin.0)) / scale) as f32,
            ((f64::from(wy) - f64::from(primary_origin.1)) / scale) as f32,
            (f64::from(ww) / scale) as f32,
            (f64::from(wh) / scale) as f32,
        ]
    };
    list.iter()
        .map(to_rect)
        .find(|r| cx >= r[0] && cx <= r[0] + r[2] && cy >= r[1] && cy <= r[1] + r[3])
        .or_else(|| list.iter().find(|d| d.primary).map(to_rect))
        .or_else(|| list.first().map(to_rect))
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum AudioFeedback {
    Notice(String),
    Volume,
    Jump(f64),
    Speed(f64),
    Order(PlayOrder),
    Track { next: bool, title: String },
}

impl AudioFeedback {
    fn from_feedback(f: &Feedback) -> Option<Self> {
        match f {
            Feedback::Volume => Some(Self::Volume),
            Feedback::Message(msg) => Some(Self::Notice(msg.clone())),
            Feedback::Jump(d) => Some(Self::Jump(*d)),
            Feedback::Speed(r) => Some(Self::Speed(*r)),
            Feedback::Order(o) => Some(Self::Order(*o)),
            Feedback::Track { next, title } => Some(Self::Track {
                next: *next,
                title: title.clone(),
            }),
            _ => None,
        }
    }
}

#[derive(Clone)]
pub(crate) struct AudioIslandSnapshot {
    pub(crate) settings: Settings,
    pub(crate) adaptive: Palette,
    pub(crate) playing: bool,
    pub(crate) light: MusicLight,
    pub(crate) ended: bool,
    pub(crate) loaded: bool,
    pub(crate) time: f64,
    pub(crate) duration: f64,
    pub(crate) volume: f64,
    pub(crate) muted: bool,
    pub(crate) volume_stretch: f32,
    pub(crate) volume_expanded: bool,
    pub(crate) volume_dragging: bool,
    pub(crate) jump_impulse: f32,
    pub(crate) track_impulse: f32,
    pub(crate) order_pulse: bool,
    pub(crate) play_order: PlayOrder,
    pub(crate) can_prev: bool,
    pub(crate) can_next: bool,
    pub(crate) lyric: Option<(usize, String)>,
    pub(crate) title: String,
    pub(crate) artist: Option<String>,
    pub(crate) album: Option<String>,
    pub(crate) cover: Option<Pixels>,
    pub(crate) cover_rev: u64,
    pub(crate) album_art_only: bool,
    pub(crate) surface: Option<NativeSurface>,
    pub(crate) feedback: Option<AudioFeedback>,
    pub(crate) search_catalog: Arc<omni_search::OmniCatalog>,
    pub(crate) voice_enabled: bool,
    pub(crate) voice_ready: bool,
    pub(crate) voice_wave: super::VoiceWave,
}

impl Default for AudioIslandSnapshot {
    fn default() -> Self {
        Self {
            settings: Settings::default(),
            adaptive: Palette::default(),
            playing: false,
            light: MusicLight::default(),
            ended: false,
            loaded: false,
            time: 0.,
            duration: 0.,
            volume: 100.,
            muted: false,
            volume_stretch: 0.,
            volume_expanded: false,
            volume_dragging: false,
            jump_impulse: 0.,
            track_impulse: 0.,
            order_pulse: false,
            play_order: PlayOrder::Sequential,
            can_prev: false,
            can_next: false,
            lyric: None,
            title: String::new(),
            artist: None,
            album: None,
            cover: None,
            cover_rev: 0,
            album_art_only: false,
            surface: None,
            feedback: None,
            search_catalog: Arc::new(omni_search::OmniCatalog::default()),
            voice_enabled: false,
            voice_ready: false,
            voice_wave: super::VoiceWave::default(),
        }
    }
}

impl AudioIslandSnapshot {
    pub(crate) fn from_player(s: &Player) -> Self {
        let cur = s.scrub.map_or(s.media.time, |sc| sc.time);
        let lyric = s
            .lyrics
            .current
            .as_ref()
            .and_then(|l| l.active_at(cur))
            .map(|(idx, line)| (idx, line.text.clone()));
        let (title, artist, album) = if let Some(q) = &s.lyrics.query {
            (q.title.clone(), q.artist.clone(), q.album.clone())
        } else {
            (
                s.name(),
                s.media.audio.as_ref().and_then(|a| a.artist.clone()),
                s.media.audio.as_ref().and_then(|a| a.album.clone()),
            )
        };
        let cover = s
            .media
            .file
            .as_deref()
            .and_then(|f| s.covers.get(&CoverKey::artwork(f)))
            .cloned();
        let surface = s.media.album_art_only.then(|| s.surface.clone());
        let feedback = s
            .toast
            .as_ref()
            .and_then(|(f, _)| AudioFeedback::from_feedback(f));
        Self {
            settings: s.settings,
            adaptive: s.adaptive.at(s.now, s.settings.motion),
            playing: s.media.playing(),
            light: s.music_light,
            ended: s.media.phase == ktp_core::Phase::Ended,
            loaded: s.media.loaded(),
            time: cur,
            duration: s.media.duration,
            volume: s.media.volume,
            muted: s.media.muted,
            volume_stretch: s.island.volume_stretch,
            volume_expanded: s.island.volume_expanded,
            volume_dragging: s.adjusting_volume && s.island.volume_expanded,
            jump_impulse: s.island.jump_impulse,
            track_impulse: s.island.track_impulse,
            order_pulse: s.island.order_pulse,
            play_order: s.settings.play_order,
            can_prev: s.queue.can_prev(s.settings.play_order) || cur > 3.,
            can_next: s.queue.can_next(s.settings.play_order),
            lyric,
            title,
            artist,
            album,
            cover,
            cover_rev: s.covers.revision,
            album_art_only: s.media.album_art_only,
            surface,
            feedback,
            search_catalog: s.cached_omni_catalog(),
            voice_enabled: s.voice_button_visible(),
            voice_ready: s.voice.config.is_ready(),
            voice_wave: s.voice_wave.for_target(crate::voice::VoiceTarget::AudioIslandSearch),
        }
    }

    fn same_visual(&self, other: &Self, track_time: bool) -> bool {
        let same_color = |a: Color, b: Color| {
            (a.r - b.r).abs() < 1e-3
                && (a.g - b.g).abs() < 1e-3
                && (a.b - b.b).abs() < 1e-3
                && (a.a - b.a).abs() < 1e-3
        };
        let time_same = !track_time || (self.time - other.time).abs() < 0.05;
        self.settings == other.settings
            && same_color(self.adaptive.accent, other.adaptive.accent)
            && same_color(self.adaptive.wash, other.adaptive.wash)
            && same_color(self.adaptive.secondary, other.adaptive.secondary)
            && self.playing == other.playing
            && self.light == other.light
            && self.ended == other.ended
            && self.loaded == other.loaded
            && time_same
            && (self.duration - other.duration).abs() < 0.01
            && (self.volume - other.volume).abs() < 0.05
            && self.muted == other.muted
            && self.volume_expanded == other.volume_expanded
            && self.volume_dragging == other.volume_dragging
            && (self.volume_stretch - other.volume_stretch).abs() < 1e-4
            && (self.jump_impulse - other.jump_impulse).abs() < 1e-4
            && (self.track_impulse - other.track_impulse).abs() < 1e-4
            && self.order_pulse == other.order_pulse
            && self.play_order == other.play_order
            && self.can_prev == other.can_prev
            && self.can_next == other.can_next
            && self.lyric == other.lyric
            && self.title == other.title
            && self.artist == other.artist
            && self.album == other.album
            && self.cover.is_some() == other.cover.is_some()
            && self.cover_rev == other.cover_rev
            && self.album_art_only == other.album_art_only
            && self.feedback == other.feedback
            && self.voice_enabled == other.voice_enabled
            && self.voice_ready == other.voice_ready
            && self.voice_wave == other.voice_wave
    }

    fn needs_spring(&self, prev: &Self) -> bool {
        self.lyric != prev.lyric
            || self.title != prev.title
            || self.artist != prev.artist
            || self.album != prev.album
            || self.feedback != prev.feedback
            || self.playing != prev.playing
            || self.ended != prev.ended
            || (self.volume - prev.volume).abs() >= 0.05
            || self.muted != prev.muted
            || self.volume_expanded != prev.volume_expanded
            || self.volume_dragging != prev.volume_dragging
            || (self.volume_stretch - prev.volume_stretch).abs() > 1e-4
            || (self.jump_impulse - prev.jump_impulse).abs() > 1e-4
            || (self.track_impulse - prev.track_impulse).abs() > 1e-4
            || self.order_pulse != prev.order_pulse
            || self.play_order != prev.play_order
            || self.settings.text_scale != prev.settings.text_scale
            || self.settings.glass != prev.settings.glass
    }

    fn silent(&self) -> bool {
        self.muted || self.volume <= 0.5
    }

    fn volume_readout(&self) -> String {
        if self.silent() {
            "静音".into()
        } else {
            format!("{:.0}%", self.volume)
        }
    }

    /// Deduplicates single-release albums where `album == title` (e.g. `Lost` / `Linkin Park`).
    pub(super) fn subtitle_line(&self) -> Option<String> {
        let artist = self.artist.as_deref().map(str::trim).filter(|s| !s.is_empty());
        let album = self
            .album
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case(self.title.trim()));
        match (artist, album) {
            (Some(a), Some(al)) => Some(format!("{a} · {al}")),
            (Some(a), None) => Some(a.to_owned()),
            (None, Some(al)) => Some(al.to_owned()),
            (None, None) => None,
        }
    }
}

/// Owned state for the native transparent desktop `Overlay`.
#[derive(Default)]
pub(crate) struct AudioOverlayState {
    pub(crate) snap: AudioIslandSnapshot,
    pub(crate) hovered: bool,
    pointer_over: bool,
    pub(crate) hover_anchor_w: f32,
    pub(crate) hover_btn: Option<usize>,
    pub(crate) scrub: Option<crate::island::Scrub>,
    pub(crate) anchor: DockAnchor,
    pub(crate) pointer: Option<[f32; 2]>,
    pub(crate) backdrop_gen: u64,
    pub(crate) drop_intent: Option<IslandDrop>,
    pub(crate) search_open: bool,
    pub(crate) search: TextEdit,
    pub(crate) search_idx: usize,
    reveal_start: Option<f64>,
    reveal_progress: f32,
    last_screen_anchor: Option<[f32; 2]>,
    pending_reanchor: Option<[f32; 4]>,
    reanchor_armed: bool,
    reanchor_at: Option<f64>,
    last_settled_win: Option<[f32; 2]>,
}

impl AudioOverlayState {
    // The overlay survives hide/show. Replay the entrance on each handoff,
    // without restarting it on artwork, progress or lyric updates.
    pub(crate) fn reveal(&mut self, snap: AudioIslandSnapshot, tx: &mut Tx) {
        self.reset_hover();
        self.snap = snap;
        if self.snap.settings.motion {
            self.reveal_progress = 0.;
            self.reveal_start = Some(tx.clock());
            tx.wake_after(std::time::Duration::ZERO);
        }
    }

    pub(crate) fn apply(&mut self, next: AudioIslandSnapshot, tx: &mut Tx) -> bool {
        if next.playing {
            super::desktop_backdrop::request_refresh(false);
        }
        // Only the expanded card displays the scrub timeline & clock; when collapsed to the
        // resting lyric pill, ignore mpv's 20Hz time ticks while keeping `snap.time` up to date
        // silently so expanding shows the exact live timestamp on frame 1.
        let show_timeline = self.hovered || self.search_open || self.scrub.is_some();
        if self.snap.same_visual(&next, show_timeline) {
            self.snap.time = next.time;
            self.snap.search_catalog = next.search_catalog;
            return false;
        }
        let animate = self.snap.needs_spring(&next);
        self.snap = next;
        if animate {
            tx.animated();
        }
        true
    }

    pub(crate) fn reset_hover(&mut self) {
        self.reveal_start = None;
        self.drop_intent = None;
        self.pending_reanchor = None;
        self.reanchor_at = None;
        self.reanchor_armed = false;
        self.last_screen_anchor = None;
        self.hovered = false;
        self.pointer_over = false;
        self.hover_anchor_w = 0.;
        self.hover_btn = None;
        self.scrub = None;
        self.pointer = None;
        self.search_open = false;
        self.search = TextEdit::default();
        self.search_idx = 0;
    }

    fn observe_screen_rect(&mut self, rect: [f32; 4]) {
        let [x, y, w, h] = rect;
        if w < 40. || h < 20. {
            return;
        }
        // Track the docked edge, not the upper-left corner which moves during
        // every centered morph. Refresh while the window is dragged even open.
        let ax = match self.anchor.x {
            AnchorX::Left => x,
            AnchorX::Center => x + 0.5 * w,
            AnchorX::Right => x + w,
        };
        let ay = if self.anchor.y == AnchorY::Bottom { y + h } else { y };
        let moved = self.last_screen_anchor.is_none_or(|[px, py]| {
            (px - ax).abs() > 2. || (py - ay).abs() > 2.
        });
        if moved {
            self.last_screen_anchor = Some([ax, ay]);
            super::desktop_backdrop::request_refresh(true);
            self.pending_reanchor = Some(rect);
        }
        if self.hovered || self.search_open || self.scrub.is_some() || self.drop_intent.is_some() {
            self.reanchor_at = None;
            self.reanchor_armed = false;
        } else if self.pending_reanchor.is_some() {
            self.pending_reanchor = Some(rect);
            self.reanchor_armed |= moved || self.reanchor_at.is_none();
        }
    }

    fn settle_edge_anchor(&mut self, tx: &mut Tx) -> bool {
        let Some(rect) = self.pending_reanchor.take() else {
            return false;
        };
        self.reanchor_armed = false;
        self.reanchor_at = None;
        let cx = rect[0] + rect[2] * 0.5;
        let cy = rect[1] + rect[3] * 0.5;
        let Some(work) = work_area_for_point(cx, cy) else {
            return false;
        };
        let (next_anchor, win_pos) =
            resolve_anchor_and_frame(rect, work, AUDIO_OVERLAY_W, AUDIO_OVERLAY_H);
        let anchor_changed = self.anchor != next_anchor;
        let win_changed = self.last_settled_win != Some(win_pos);
        self.anchor = next_anchor;
        self.last_settled_win = Some(win_pos);
        if anchor_changed || win_changed {
            crate::reposition_audio_overlay(OverlayPlacement::Rect {
                x: win_pos[0],
                y: win_pos[1],
                width: AUDIO_OVERLAY_W,
                height: AUDIO_OVERLAY_H,
            });
            tx.instant();
            return true;
        }
        false
    }
}

pub(crate) fn overlay_poll(st: &mut AudioOverlayState, now: f64, tx: &mut Tx) -> bool {
    if let Some(start) = st.reveal_start {
        let elapsed = (now - start).max(0.) as f32;
        st.reveal_progress = ENTRANCE.sample(0., 0., 1., elapsed).0;
        if elapsed >= 0.6 || !st.snap.settings.motion {
            st.reveal_start = None;
        } else {
            tx.wake_after(std::time::Duration::from_millis(8));
        }
        return true;
    }
    if st.reanchor_armed {
        st.reanchor_armed = false;
        let due = now + 0.14;
        st.reanchor_at = Some(due);
        tx.wake_at(due);
    }
    if let Some(due) = st.reanchor_at {
        if now >= due {
            return st.settle_edge_anchor(tx);
        }
        tx.wake_at(due);
    }
    false
}

#[derive(Clone)]
enum IslandAction {
    TogglePlay,
    Prev,
    Next,
    ToggleMute,
    VolumeHover(bool),
    CycleOrder,
    ExitMini,
    Quit,
    Wheel(WheelEvent),
    DropHover(Option<IslandDrop>),
    DropFiles(Vec<std::path::PathBuf>, IslandDrop),
    DragVolume { raw: f64, dragging: bool },
    ScrubBegin { x: f32, abs: f64 },
    ScrubMove { x: f32, lift: f32, span: f32, dur: f64, abs: f64 },
    ScrubEnd { x: f32, lift: f32, span: f32, dur: f64, abs: f64, cancelled: bool, orig: f64 },
    CapsuleHover { over: bool, resting_w: f32 },
    ButtonHover(Option<usize>),
    ToggleSearch,
    CloseSearch,
    DismissSearchOutside,
    ClearSearch,
    ToggleVoice,
    CancelVoice,
    MoveSearchIdx { delta: isize, len: usize },
    ExecuteOmni(omni_search::OmniHitKind),
}

fn dismiss_expanded_toast(s: &mut Player) {
    if matches!(
        s.toast,
        Some((
            Feedback::Order(_) | Feedback::Volume | Feedback::Track { .. },
            _
        ))
    ) {
        s.toast = None;
    }
}

fn dispatch_player(s: &mut Player, action: IslandAction, tx: &mut Tx) {
    match action {
        IslandAction::TogglePlay => s.toggle(tx),
        IslandAction::Prev => s.prev_video(tx),
        IslandAction::Next => s.next_video(tx),
        IslandAction::ToggleMute => s.toggle_mute(tx),
        IslandAction::VolumeHover(over) => {
            if over {
                s.hover.leave_group(HoverGroup::AudioIsland, tx);
            }
            s.hover_volume(over, tx);
        }
        IslandAction::CycleOrder => s.cycle_play_order(tx),
        IslandAction::ExitMini => s.exit_mini(tx),
        IslandAction::Quit => {
            s.remember_position();
            s.flush_window_size();
            tx.quit();
        }
        IslandAction::DropHover(intent) => {
            if s.island.audio_drop_intent == intent { return; }
            s.island.audio_drop_intent = intent;
            if intent.is_some() && !s.showing_home() && !s.is_mini() {
                s.reveal(tx);
            }
            tx.animated();
        }
        IslandAction::DropFiles(paths, action) => {
            s.island.audio_drop_intent = None;
            s.island.audio_island_search_open = false;
            tx.blur();
            s.open_island_drop(paths, action, tx);
        }
        IslandAction::Wheel(e) => {
            s.wheel(e, tx);
        }
        IslandAction::DragVolume { raw, dragging } => {
            s.adjusting_volume = dragging;
            s.drag_volume(raw, dragging, tx);
            if !dragging {
                s.collapse_volume_soon(tx);
            }
        }
        IslandAction::ScrubBegin { x, abs } => {
            s.scrub = Some(crate::island::Scrub::begin(x, abs));
            s.seek(abs, false);
        }
        IslandAction::ScrubMove { x, lift, span, dur, abs } => {
            let p = if let Some(sc) = &mut s.scrub {
                sc.drag(x, lift, span, dur, abs)
            } else {
                s.scrub = Some(crate::island::Scrub::begin(x, abs));
                abs
            };
            s.seek(p, false);
            tx.instant();
        }
        IslandAction::ScrubEnd { x, lift, span, dur, abs, cancelled, orig } => {
            let target = if cancelled {
                orig
            } else if let Some(mut sc) = s.scrub {
                sc.drag(x, lift, span, dur, abs)
            } else {
                abs
            };
            s.scrub = None;
            s.seek(target, true);
        }
        IslandAction::CapsuleHover { over, resting_w } => {
            s.island.audio_island_pointer_over = over;
            if !over && s.island.audio_island_search_open {
                return;
            }
            if over && s.island.audio_drop_intent.is_some() {
                return;
            }
            if s.island.audio_island_hovered != over {
                s.island.audio_island_hovered = over;
                s.island.audio_island_hover_w = if over { resting_w } else { 0. };
                if !over {
                    s.hover.leave_group(HoverGroup::AudioIsland, tx);
                    s.hover_volume(false, tx);
                    dismiss_expanded_toast(s);
                }
                tx.animated();
            }
        }
        IslandAction::ButtonHover(idx) => match idx {
            Some(i) => s.hover.enter(HoverGroup::AudioIsland, i, tx),
            None => s.hover.leave_group(HoverGroup::AudioIsland, tx),
        },
        IslandAction::ToggleSearch => {
            s.island.audio_island_search_open = !s.island.audio_island_search_open;
            s.island.audio_island_search = TextEdit::default();
            s.island.audio_island_search_idx = 0;
            if s.island.audio_island_search_open {
                s.island.audio_island_hovered = true;
                tx.focus_when_shown("audio-island-search", false);
            } else {
                if !s.island.audio_island_pointer_over {
                    s.island.audio_island_hovered = false;
                    s.island.audio_island_hover_w = 0.;
                    s.hover.leave_group(HoverGroup::AudioIsland, tx);
                    s.hover_volume(false, tx);
                    dismiss_expanded_toast(s);
                }
                tx.blur();
            }
            tx.animated();
        }
        IslandAction::CloseSearch => {
            s.cancel_voice_dictation(tx);
            s.island.audio_island_search_open = false;
            s.island.audio_island_search = TextEdit::default();
            s.island.audio_island_search_idx = 0;
            if !s.island.audio_island_pointer_over {
                s.island.audio_island_hovered = false;
                s.island.audio_island_hover_w = 0.;
                s.hover.leave_group(HoverGroup::AudioIsland, tx);
                s.hover_volume(false, tx);
                dismiss_expanded_toast(s);
            }
            tx.blur();
            tx.animated();
        }
        IslandAction::DismissSearchOutside => {
            if !s.island.audio_island_search_open {
                return;
            }
            s.cancel_voice_dictation(tx);
            s.island.audio_island_search_open = false;
            s.island.audio_island_search = TextEdit::default();
            s.island.audio_island_search_idx = 0;
            s.island.audio_island_pointer_over = false;
            s.island.audio_island_hovered = false;
            s.island.audio_island_hover_w = 0.;
            s.hover.leave_group(HoverGroup::AudioIsland, tx);
            s.hover_volume(false, tx);
            dismiss_expanded_toast(s);
            tx.blur();
            tx.animated();
        }
        IslandAction::ClearSearch => {
            s.island.audio_island_search = TextEdit::default();
            s.island.audio_island_search_idx = 0;
            tx.focus_when_shown("audio-island-search", false);
            tx.animated();
        }
        IslandAction::ToggleVoice => {
            s.toggle_voice_dictation(crate::voice::VoiceTarget::AudioIslandSearch, tx);
        }
        IslandAction::CancelVoice => s.cancel_voice_dictation(tx),
        IslandAction::MoveSearchIdx { delta, len } => {
            if len > 0 {
                let cur = s.island.audio_island_search_idx.min(len - 1) as isize;
                s.island.audio_island_search_idx = (cur + delta).rem_euclid(len as isize) as usize;
                tx.animated();
            }
        }
        IslandAction::ExecuteOmni(kind) => {
            s.island.audio_island_search_open = false;
            s.island.audio_island_search = TextEdit::default();
            s.island.audio_island_search_idx = 0;
            tx.blur();
            omni_search::execute_from_overlay(s, kind, tx);
        }
    }
}

fn dispatch_overlay(st: &mut AudioOverlayState, action: IslandAction, tx: &mut Tx) {
    match action {
        IslandAction::CapsuleHover { over, resting_w } => {
            super::desktop_backdrop::request_refresh(true);
            st.pointer_over = over;
            if !over && st.search_open {
                return;
            }
            if over && st.drop_intent.is_some() {
                return;
            }
            if over && (st.reanchor_armed || st.reanchor_at.is_some()) {
                st.settle_edge_anchor(tx);
            }
            if st.hovered != over {
                st.hovered = over;
                st.hover_anchor_w = if over { resting_w } else { 0. };
                if !over {
                    st.hover_btn = None;
                    st.pointer = None;
                    // Clear toast already handled inline inside the expanded card so collapsing
                    // back to the lyric pill never replays a stale feedback pill.
                    if matches!(
                        st.snap.feedback,
                        Some(AudioFeedback::Order(_) | AudioFeedback::Volume | AudioFeedback::Track { .. })
                    ) {
                        st.snap.feedback = None;
                    }
                    crate::send_to_main(|s, tx| {
                        s.hover_volume(false, tx);
                        dismiss_expanded_toast(s);
                    });
                }
                tx.animated();
            }
        }
        IslandAction::ButtonHover(idx) => {
            if st.hover_btn != idx {
                st.hover_btn = idx;
                tx.animated();
            }
        }
        IslandAction::ToggleSearch => {
            st.search_open = !st.search_open;
            st.search = TextEdit::default();
            st.search_idx = 0;
            super::desktop_backdrop::request_refresh(true);
            if st.search_open {
                st.hovered = true;
                crate::request_audio_overlay_keys();
                tx.focus_when_shown("audio-island-search", false);
            } else {
                if !st.pointer_over {
                    st.hovered = false;
                    st.hover_anchor_w = 0.;
                    st.hover_btn = None;
                    st.pointer = None;
                    crate::send_to_main(|s, tx| {
                        s.hover_volume(false, tx);
                        dismiss_expanded_toast(s);
                    });
                }
                tx.blur();
                crate::release_audio_overlay_keys();
            }
            tx.animated();
        }
        IslandAction::CloseSearch => {
            crate::send_to_main(|s, tx| s.cancel_voice_dictation(tx));
            st.search_open = false;
            st.search = TextEdit::default();
            st.search_idx = 0;
            if !st.pointer_over {
                st.hovered = false;
                st.hover_anchor_w = 0.;
                st.hover_btn = None;
                st.pointer = None;
                crate::send_to_main(|s, tx| {
                    s.hover_volume(false, tx);
                    dismiss_expanded_toast(s);
                });
            }
            tx.blur();
            crate::release_audio_overlay_keys();
            super::desktop_backdrop::request_refresh(true);
            tx.animated();
        }
        IslandAction::DismissSearchOutside => {
            if !st.search_open {
                return;
            }
            crate::send_to_main(|s, tx| s.cancel_voice_dictation(tx));
            st.search_open = false;
            st.search = TextEdit::default();
            st.search_idx = 0;
            st.pointer_over = false;
            st.hovered = false;
            st.hover_anchor_w = 0.;
            st.hover_btn = None;
            st.pointer = None;
            if matches!(
                st.snap.feedback,
                Some(AudioFeedback::Order(_) | AudioFeedback::Volume | AudioFeedback::Track { .. })
            ) {
                st.snap.feedback = None;
            }
            crate::send_to_main(|s, tx| {
                s.hover_volume(false, tx);
                dismiss_expanded_toast(s);
            });
            tx.blur();
            crate::release_audio_overlay_keys();
            super::desktop_backdrop::request_refresh(true);
            tx.animated();
        }
        IslandAction::ClearSearch => {
            st.search = TextEdit::default();
            st.search_idx = 0;
            tx.focus_when_shown("audio-island-search", false);
            tx.animated();
        }
        IslandAction::ToggleVoice => {
            crate::send_to_main(|s, tx| {
                s.toggle_voice_dictation(crate::voice::VoiceTarget::AudioIslandSearch, tx);
            });
            tx.animated();
        }
        IslandAction::CancelVoice => crate::send_to_main(Player::cancel_voice_dictation),
        IslandAction::MoveSearchIdx { delta, len } => {
            if len > 0 {
                let cur = st.search_idx.min(len - 1) as isize;
                st.search_idx = (cur + delta).rem_euclid(len as isize) as usize;
                tx.animated();
            }
        }
        IslandAction::ExecuteOmni(kind) => {
            st.search_open = false;
            st.search = TextEdit::default();
            st.search_idx = 0;
            tx.blur();
            crate::release_audio_overlay_keys();
            crate::send_to_main(move |s, tx| {
                omni_search::execute_from_overlay(s, kind, tx);
                s.sync_audio_overlay();
            });
            tx.animated();
        }
        IslandAction::ScrubBegin { x, abs } => {
            st.scrub = Some(crate::island::Scrub::begin(x, abs));
            crate::send_to_main(move |s, _| {
                s.seek(abs, false);
            });
        }
        IslandAction::ScrubMove { x, lift, span, dur, abs } => {
            let p = if let Some(sc) = &mut st.scrub {
                sc.drag(x, lift, span, dur, abs)
            } else {
                st.scrub = Some(crate::island::Scrub::begin(x, abs));
                abs
            };
            tx.instant();
            crate::send_to_main(move |s, _| {
                s.seek(p, false);
            });
        }
        IslandAction::ScrubEnd { x, lift, span, dur, abs, cancelled, orig } => {
            let target = if cancelled {
                orig
            } else if let Some(mut sc) = st.scrub {
                sc.drag(x, lift, span, dur, abs)
            } else {
                abs
            };
            st.scrub = None;
            crate::send_to_main(move |s, _| {
                s.seek(target, true);
                s.sync_audio_overlay();
            });
        }
        IslandAction::TogglePlay => crate::send_to_main(|s, tx| {
            s.toggle(tx);
            s.sync_audio_overlay();
        }),
        IslandAction::Prev => crate::send_to_main(|s, tx| {
            s.prev_video(tx);
            s.sync_audio_overlay();
        }),
        IslandAction::Next => crate::send_to_main(|s, tx| {
            s.next_video(tx);
            s.sync_audio_overlay();
        }),
        IslandAction::ToggleMute => crate::send_to_main(|s, tx| {
            s.toggle_mute(tx);
            s.sync_audio_overlay();
        }),
        IslandAction::CycleOrder => crate::send_to_main(|s, tx| {
            s.cycle_play_order(tx);
            s.sync_audio_overlay();
        }),
        IslandAction::ExitMini => crate::send_to_main(|s, tx| s.exit_mini(tx)),
        IslandAction::Quit => {
            st.reset_hover();
            crate::send_to_main(|s, tx| {
                s.remember_position();
                s.flush_window_size();
                tx.quit();
            });
        }
        IslandAction::DropHover(intent) => {
            if st.drop_intent == intent { return; }
            st.drop_intent = intent;
            super::desktop_backdrop::request_refresh(true);
            tx.animated();
        }
        IslandAction::DropFiles(paths, action) => {
            st.drop_intent = None;
            st.hover_btn = None;
            if st.search_open {
                dispatch_overlay(st, IslandAction::CloseSearch, tx);
            }
            tx.animated();
            crate::send_to_main(move |s, tx| {
                if s.is_audio_island() {
                    s.hover_volume(false, tx);
                    s.open_island_drop(paths, action, tx);
                    s.sync_audio_overlay();
                }
            });
        }
        IslandAction::Wheel(e) => crate::send_to_main(move |s, tx| {
            s.wheel(e, tx);
            s.sync_audio_overlay();
        }),
        IslandAction::VolumeHover(over) => {
            if over {
                st.hover_btn = None;
                st.snap.volume_expanded = true;
                tx.animated();
            }
            crate::send_to_main(move |s, tx| {
                s.hover_volume(over, tx);
                s.sync_audio_overlay();
            });
        }
        IslandAction::DragVolume { dragging, .. } => {
            st.snap.volume_dragging = dragging && st.hovered;
            crate::send_to_main(move |s, tx| {
                dispatch_player(s, action, tx);
                s.sync_audio_overlay();
            });
        }
    }
}

fn arc_pts(cx: f32, cy: f32, r: f32, start_deg: f32, end_deg: f32, steps: usize) -> Vec<[f32; 2]> {
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let rad = (start_deg + (end_deg - start_deg) * (i as f32 / steps as f32)).to_radians();
        pts.push([cx + r * rad.cos(), cy + r * rad.sin()]);
    }
    pts
}

/// Matte LP vinyl disc with subtle grooves, opposite-quadrant specular sheen arcs, and a center
/// accent label mark so rotation reads clearly even when a track has no embedded cover art.
fn minimal_vinyl(size: f32, accent: Color, motion: Option<Curve>) -> El {
    // Keep one coordinate system during a morph. Switching the view box at
    // the start of collapse would shrink all radii ahead of the disc.
    let mid = COVER_EXP * 0.5;
    let ring = |r: f32| [mid - r, mid - r, r * 2., r * 2.];
    let sheen_a = arc_pts(mid, mid, mid * 0.78, -56., -16., 12);
    let sheen_b = arc_pts(mid, mid, mid * 0.78, 124., 164., 12);
    let label_mark = arc_pts(mid, mid, mid * 0.30, -30., 55., 10);
    let grooves = Shape::new()
        .view_box(COVER_EXP, COVER_EXP)
        .rounded_rect(ring(mid), mid, Color::srgb(0x141519))
        .rounded_rect(ring(mid * 0.86), mid * 0.86, white().alpha(0.035))
        .rounded_rect(ring(mid * 0.66), mid * 0.66, Color::srgb(0x141519))
        .rounded_rect(ring(mid * 0.62), mid * 0.62, white().alpha(0.045))
        .rounded_rect(ring(mid * 0.45), mid * 0.45, accent.alpha(0.90))
        .stroke_with(sheen_a, false, 1.5, LineCap::Round, white().alpha(0.14))
        .stroke_with(sheen_b, false, 1.5, LineCap::Round, white().alpha(0.11))
        .stroke_with(label_mark, false, 1.6, LineCap::Round, Color::BLACK.alpha(0.24))
        .rounded_rect(ring(mid * 0.14), mid * 0.14, Color::srgb(0x141519))
        .rounded_rect(ring(mid * 0.06), mid * 0.06, white().alpha(0.32));
    let mut c = canvas(grooves).size(size, size);
    let mut wrap = el().size(size, size);
    if let Some(curve) = motion {
        c = c.frame_motion(curve);
        wrap = wrap.frame_motion(curve);
    }
    wrap.child(c)
}

fn island_btn<S: 'static>(
    key: &'static str,
    title: &str,
    content: El,
    action: IslandAction,
    dispatch: impl Fn(&mut S, IslandAction, &mut Tx) + Copy + 'static,
) -> El {
    el().key(key)
        .label(title)
        .role("button")
        .help(title)
        .focusable(true)
        .focus_ring(1.5, 1., tint())
        .size(30., 30.)
        .center()
        .radius(15.)
        .cursor(Cursor::Pointer)
        .hover(white().alpha(0.12))
        .press(white().alpha(0.20))
        .press_scale(0.93)
        .press_motion(
            Curve::tween(0.07, Easing::EASE_OUT),
            Curve::Spring(REBOUND),
        )
        .on_press(move |s: &mut S, tx: &mut Tx| dispatch(s, action.clone(), tx))
        .child(content)
}

/// Album cover art (circular when collapsed, rounded rectangle when expanded — never spinning)
/// or continuously rotating circular vinyl disc when the track has no embedded cover art.
/// Clicking toggles playback when collapsed and returns directly to the main window when expanded.
fn cover_disc<S: 'static>(
    snap: &AudioIslandSnapshot,
    size: f32,
    expanded: bool,
    motion: Option<Curve>,
    theme: Theme,
    dispatch: impl Fn(&mut S, IslandAction, &mut Tx) + Copy + 'static,
) -> El {
    let accent = theme.accent;
    let has_art = snap.cover.is_some() || (snap.album_art_only && snap.surface.is_some());
    let art_rounded_rect = has_art && expanded;
    // Exact Apple concentric corner: outer shell 26pt - 14pt inset = 12pt inner radius.
    let radius = if art_rounded_rect {
        tokens::concentric(tokens::RADIUS_4XL, EXP_INSET)
    } else {
        size * 0.5
    };
    let mut artwork = if let Some(pixels) = &snap.cover {
        el().size(size, size).pixels_fit(pixels, SurfaceFit::Fill)
    } else if snap.album_art_only
        && let Some(surface) = &snap.surface
    {
        el().size(size, size)
            .native_surface(surface, SurfaceFit::Fill)
    } else {
        minimal_vinyl(size, accent, motion)
    };
    if let Some(curve) = motion {
        artwork = artwork.frame_motion(curve);
    }

    // Keep the inner layer keyed consistently across resting <-> expanded so morphs never jump.
    // Rotate ONLY the fallback vinyl disc when no album artwork is present.
    let mut spinner = el()
        .key("audio-disc-spin")
        .size(size, size)
        .origin(0.5, 0.5)
        .child(artwork);
    if let Some(curve) = motion {
        spinner = spinner.frame_motion(curve);
    }
    if !has_art && snap.playing && theme.motion {
        spinner = spinner.looping(LoopSpec::rotation(12.0));
    }

    let (label, action) = if expanded {
        ("返回主窗口  P", IslandAction::ExitMini)
    } else if snap.playing {
        ("暂停  空格", IslandAction::TogglePlay)
    } else {
        ("播放  空格", IslandAction::TogglePlay)
    };

    let clip_r = if art_rounded_rect { radius } else { COVER_EXP };
    let mut disc = el()
        .key("audio-island-cover")
        .role("button")
        .label(label)
        .help(label)
        .focusable(true)
        .focus_ring(1.5, 1., accent)
        .size(size, size)
        .radius(clip_r)
        .clip_rounded(clip_r)
        .cursor(Cursor::Pointer)
        .press_scale(0.92)
        .press_motion(Curve::tween(0.075, Easing::EASE_OUT), Curve::Spring(REBOUND))
        .on_press(move |s: &mut S, tx: &mut Tx| dispatch(s, action.clone(), tx))
        .child(spinner);
    if art_rounded_rect {
        disc = disc.continuous_corners();
    }

    if expanded {
        if has_art {
            // Crisp rounded-square album sleeve with subtle top-left glass reflection.
            let mut sheen = el()
                .absolute(0., 0.)
                .size(size, size)
                .radius(radius)
                .continuous_corners()
                .linear_gradient(
                    2.35,
                    [
                        (0., white().alpha(0.04)),
                        (0.32, white().alpha(0.14)),
                        (0.56, white().alpha(0.)),
                        (1., white().alpha(0.04)),
                    ],
                );
            if let Some(curve) = motion {
                sheen = sheen.frame_motion(curve);
            }
            disc = disc
                .border(1., white().alpha(0.22))
                .shadow(4., 16., Color::BLACK.alpha(0.36))
                .child(sheen);
        } else {
            // Subtle vinyl rim + drop shadow for the spinning fallback record disc.
            let mut gloss = el()
                .absolute(0., 0.)
                .size(size, size)
                .radius(radius)
                .border(3., Color::BLACK.alpha(0.48))
                .linear_gradient(
                    2.35,
                    [
                        (0., white().alpha(0.04)),
                        (0.3, white().alpha(0.15)),
                        (0.54, white().alpha(0.)),
                        (1., white().alpha(0.05)),
                    ],
                );
            if let Some(curve) = motion {
                gloss = gloss.frame_motion(curve);
            }
            disc = disc
                .border(1., white().alpha(0.24))
                .shadow(4., 16., Color::BLACK.alpha(0.38))
                .child(gloss);
        }
    } else if !snap.playing && snap.loaded {
        let mut paused_veil = el()
            .absolute(0., 0.)
            .size(size, size)
            .center()
            .fill(Color::BLACK.alpha(0.46))
            .child(motion_icons::playback_icon(false, white(), 12., theme));
        if let Some(curve) = motion {
            paused_veil = paused_veil.frame_motion(curve);
        }
        disc = disc.child(paused_veil);
    }
    disc
}

/// Measures the resting capsule width and optically centered text slot within the remaining
/// space to the right of the disc (`[DISC_RIGHT .. sw]`).
fn resting_metrics(snap: &AudioIslandSnapshot, theme: Theme, max_pill_w: f32) -> (f32, f32, f32) {
    let ct = theme.compact_scale();
    let natural_text_w = if let Some((_, line)) = &snap.lyric {
        rune::text::advance(line, ct.ty_body()).ceil() + 4.
    } else if let Some(artist) = snap.artist.as_deref().filter(|a| !a.is_empty()) {
        let sep_w = rune::text::advance("·", ct.ty_sub()).ceil();
        rune::text::advance(&snap.title, ct.ty_body()).ceil()
            + 5.
            + sep_w
            + 5.
            + rune::text::advance(artist, ct.ty_sub()).ceil()
            + 4.
    } else {
        rune::text::advance(&snap.title, ct.ty_body()).ceil() + 4.
    };

    let sw = (DISC_RIGHT + REST_LEFT_PAD + natural_text_w + REST_RIGHT_PAD)
        .clamp(PILL_MIN_W, max_pill_w);
    let text_left = DISC_RIGHT + REST_LEFT_PAD;
    let slot_w = (sw - text_left - REST_RIGHT_PAD).max(64.);
    (sw, text_left, slot_w)
}

fn featured_text(theme: Theme) -> TextStyle {
    TextStyle::new(theme.font_px(16.), 600.).lh(theme.line_px(23.))
}

/// Computes the dynamic expanded card width so long lyrics (and song metadata) never truncate
/// whenever the monitor/canvas still has horizontal room.
fn expanded_width(
    snap: &AudioIslandSnapshot,
    hover_anchor_w: f32,
    theme: Theme,
    max_card_w: f32,
) -> f32 {
    let ct = theme.compact_scale();
    let lyric_needed = snap.lyric.as_ref().map_or(0.0_f32, |(_, line)| {
        EXP_META_LEFT + rune::text::advance(line, featured_text(ct)).ceil() + 6. + EXP_RIGHT_PAD
    });
    let close_reserve = 70.0_f32;
    let meta_needed = if snap.lyric.is_some() {
        let title_w = rune::text::advance(&snap.title, ct.ty_sub_strong()).ceil();
        let artist_w = snap
            .artist
            .as_deref()
            .filter(|a| !a.is_empty())
            .map_or(0., |a| {
                6. + rune::text::advance(&format!("·  {a}"), ct.ty_sub()).ceil()
            });
        EXP_META_LEFT + title_w + artist_w + 10. + close_reserve + 14.
    } else {
        let title_w = rune::text::advance(&snap.title, featured_text(ct)).ceil();
        let sub_w = snap
            .subtitle_line()
            .map_or(0., |sub| rune::text::advance(&sub, ct.ty_sub()).ceil());
        (EXP_META_LEFT + title_w + 10. + close_reserve + 14.)
            .max(EXP_META_LEFT + sub_w + EXP_RIGHT_PAD)
    };
    EXP_W
        .max(hover_anchor_w)
        .max(lyric_needed)
        .max(meta_needed)
        .min(max_card_w)
}

struct LiveCapsule {
    width: f32,
    height: f32,
    dx: f32,
    dy: f32,
    stretching: bool,
    elastic_snap: bool,
    content: El,
}

fn live_transition(node: El, theme: Theme) -> El {
    if theme.motion {
        node.transition(Transition::scale(0.88).combined(Transition::opacity()))
            .transition_motion(Curve::Spring(Spring::new(0.28, 0.22)), Curve::linear(0.05))
            .enter_delay(0.02)
    } else {
        node.transition(Transition::none()).mount_whole()
    }
}

fn live_capsule<S: 'static>(
    snap: &AudioIslandSnapshot,
    theme: Theme,
    max_pill_w: f32,
    dispatch: impl Fn(&mut S, IslandAction, &mut Tx) + Copy + 'static,
) -> Option<LiveCapsule> {
    let feedback = snap.feedback.as_ref()?;
    let ct = theme.compact_scale();
    let accent = theme.accent;
    let pad = 16.0_f32;
    let gap = 8.0_f32;
    let value_style = ct.ty_body_num();
    let label_style = ct.ty_body();

    match feedback {
        AudioFeedback::Notice(message) => {
            let width = (rune::text::advance(message, label_style).ceil() + 2. * pad)
                .clamp(110., max_pill_w);
            Some(LiveCapsule {
                width,
                height: PILL_H,
                dx: 0.,
                dy: 0.,
                stretching: false,
                elastic_snap: false,
                content: live_transition(
                    el().key("audio-notice").size(width, PILL_H).center().child(
                        styled_text(message.clone(), label_style).color(white())
                            .max_w(width - 2. * pad).truncate_fade(),
                    ),
                    theme,
                ),
            })
        }
        AudioFeedback::Volume => {
            let stretch = snap.volume_stretch;
            let mag = stretch.abs();
            let base_w = 192.0_f32.min(max_pill_w);
            let width = (base_w + 20. * mag).min(max_pill_w);
            let height = PILL_H - 4.0 * mag;
            let dx = 8.5 * stretch;
            let dy = (PILL_H - height) * 0.5;
            let silent = snap.silent();
            let box_spring = if mag > 1e-4 {
                Spring::new(0.14, 0.0)
            } else {
                Spring::new(0.40, 0.30)
            };
            let nudge_motion = Curve::Spring(box_spring);
            let liquid = transport::volume_fill(
                "audio-live-vol-fill",
                width,
                PILL_H,
                if silent { 0. } else { snap.volume },
                stretch,
                theme,
            );
            let readout = snap.volume_readout();
            let readout_style = if silent { label_style } else { value_style };
            let mut inner = row()
                .key("audio-live-vol-row")
                .size(width, height)
                .absolute(0., 0.)
                .px(15.)
                .center_y()
                .justify_between()
                .child(
                    motion_icons::volume_icon(
                        snap.volume,
                        silent,
                        stretch,
                        accent,
                        20.,
                        theme,
                    )
                    .offset(stretch * 1.6, 0.)
                    .offset_motion(nudge_motion),
                )
                .child(
                    styled_text(readout, readout_style)
                        .color(white())
                        .offset(stretch * 2.5, 0.)
                        .offset_motion(nudge_motion),
                );
            if theme.motion {
                inner = inner.frame_motion(Curve::Spring(box_spring));
            }
            let mut box_el = el()
                .key("audio-live-volume")
                .size(width, height)
                .radius(height * 0.5)
                .clip_rounded(height * 0.5)
                .cursor(Cursor::Pointer)
                .on_drag(move |s: &mut S, d: &mut Drag, tx| {
                    let dragging = !matches!(d.phase, Phase::Up);
                    let raw = ((d.x - 10.) / (base_w - 20.).max(40.)) as f64;
                    dispatch(s, IslandAction::DragVolume { raw, dragging }, tx);
                })
                .child(liquid)
                .child(inner);
            if theme.motion {
                box_el = box_el.frame_motion(Curve::Spring(box_spring));
            }
            Some(LiveCapsule {
                width,
                height,
                dx,
                dy,
                stretching: mag > 1e-4,
                elastic_snap: true,
                content: live_transition(box_el, theme),
            })
        }
        AudioFeedback::Jump(delta) => {
            let forward = *delta >= 0.;
            let amount = format!("{delta:+.0}s");
            let width = (pad + 19. + gap + rune::text::advance(&amount, value_style).ceil() + pad)
                .clamp(98., max_pill_w);
            let inner = row()
                .gap(gap)
                .center_y()
                .child(motion_icons::jump_icon(
                    forward,
                    snap.jump_impulse,
                    19.,
                    None,
                    theme,
                ))
                .child(styled_text(amount, value_style).color(white()));
            Some(LiveCapsule {
                width,
                height: PILL_H,
                dx: 0.,
                dy: 0.,
                stretching: false,
                elastic_snap: false,
                content: live_transition(
                    el().key("audio-live-jump")
                        .size(width, PILL_H)
                        .center()
                        .child(inner),
                    theme,
                ),
            })
        }
        AudioFeedback::Speed(rate) => {
            let rate_text = speed(*rate);
            let width =
                (pad + 20. + gap + rune::text::advance(&rate_text, value_style).ceil() + pad)
                    .clamp(96., max_pill_w);
            let inner = row()
                .gap(gap)
                .center_y()
                .child(motion_icons::speed_icon(*rate, accent, 20., theme))
                .child(styled_text(rate_text, value_style).color(white()));
            Some(LiveCapsule {
                width,
                height: PILL_H,
                dx: 0.,
                dy: 0.,
                stretching: false,
                elastic_snap: false,
                content: live_transition(
                    el().key("audio-live-speed")
                        .size(width, PILL_H)
                        .center()
                        .child(inner),
                    theme,
                ),
            })
        }
        AudioFeedback::Order(order) => {
            let label = order.label();
            let width = (pad + 19. + gap + rune::text::advance(label, label_style).ceil() + pad)
                .clamp(110., max_pill_w);
            let inner = row()
                .gap(gap)
                .center_y()
                .child(motion_icons::order_icon(
                    *order,
                    snap.order_pulse,
                    accent,
                    19.,
                    theme,
                ))
                .child(styled_text(label, label_style).color(white()));
            Some(LiveCapsule {
                width,
                height: PILL_H,
                dx: 0.,
                dy: 0.,
                stretching: false,
                elastic_snap: false,
                content: live_transition(
                    el().key("audio-live-order")
                        .size(width, PILL_H)
                        .center()
                        .child(inner),
                    theme,
                ),
            })
        }
        AudioFeedback::Track { next, title } => {
            let width = (pad + 18. + gap + rune::text::advance(title, label_style).ceil() + pad)
                .clamp(120., max_pill_w);
            let inner = row()
                .gap(gap)
                .center_y()
                .child(motion_icons::track_icon(
                    *next,
                    snap.track_impulse,
                    accent,
                    18.,
                    theme,
                ))
                .child(
                    styled_text(title.clone(), label_style)
                        .color(white())
                        .max_w((width - (pad * 2. + 18. + gap)).max(48.))
                        .truncate_middle(),
                );
            Some(LiveCapsule {
                width,
                height: PILL_H,
                dx: 0.,
                dy: 0.,
                stretching: false,
                elastic_snap: false,
                content: live_transition(
                    el().key("audio-live-track")
                        .size(width, PILL_H)
                        .center()
                        .child(inner),
                    theme,
                ),
            })
        }
    }
}

/// Tokenizes a lyric line into per-glyph odometer/reel slots (keeping ASCII pairs compact
/// only on very long lines so draw calls stay light while preserving the cascading wave).
fn split_lyric_slots(line: &str) -> Vec<String> {
    let chars: Vec<char> = line.chars().filter(|c| !c.is_control()).collect();
    if chars.len() <= 44 {
        return chars.into_iter().map(|c| c.to_string()).collect();
    }
    let mut out = Vec::with_capacity(44);
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_ascii_alphanumeric()
            && i + 1 < chars.len()
            && chars[i + 1].is_ascii_alphanumeric()
        {
            let mut s = String::with_capacity(2);
            s.push(c);
            s.push(chars[i + 1]);
            out.push(s);
            i += 2;
        } else {
            out.push(c.to_string());
            i += 1;
        }
    }
    out
}

/// Renders a lyric line with either classic whole-line roll (`LineRoll`) or Token Monitor's
/// iOS 26.5 `numericText` 4-channel decoupled spring wave (`GlyphReel` — 「逐字轮转」):
/// - Position (`translateY`): underdamped `ζ = 0.55, T = 0.353s`, `±0.59375 * ink` travel.
/// - Scale & Opacity: critically damped `ζ = 1.0, T = 0.278s`, `0.50 ↔ 1.0` small-scale bloom.
/// - Optical Blur: in-place Gaussian sharpen (`ζ = 0.91, T = 0.398s`, `σ = 0.16 * ink`) paired
///   with velocity-driven vertical `MotionBlur` on the travelling outer slot.
/// - Spatial Wave Timing: `32ms / em` keyed by horizontal center `x` (capped at `250ms`), so
///   outgoing and incoming glyphs at the same `x` turn over together in one continuous left-to-right wave.
#[allow(clippy::too_many_arguments)]
fn lyric_line_view(
    prefix: &'static str,
    idx: usize,
    line: &str,
    slot_w: f32,
    line_h: f32,
    style: TextStyle,
    centered: bool,
    mode: crate::settings::LyricMotion,
    theme: Theme,
) -> El {
    if mode == crate::settings::LyricMotion::GlyphReel && theme.motion {
        let raw_slots = split_lyric_slots(line);
        let ellipsis = "…";
        let ellipsis_w = rune::text::advance(ellipsis, style);
        let mut laid: Vec<(f32, f32, String)> = Vec::with_capacity(raw_slots.len());
        let mut cursor_x = 0.0_f32;
        let mut truncated = false;
        for slot in raw_slots {
            let adv = rune::text::advance(&slot, style).max(0.);
            if cursor_x + adv > slot_w + 0.5 {
                truncated = true;
                break;
            }
            if !slot.chars().all(|c| c.is_whitespace()) {
                laid.push((cursor_x, adv, slot));
            }
            cursor_x += adv;
        }
        if truncated {
            while let Some((x, _, _)) = laid.last() {
                if *x + ellipsis_w <= slot_w + 0.5 {
                    break;
                }
                laid.pop();
            }
            let ex = laid.last().map_or(0., |(x, w, _)| *x + *w);
            if ex + ellipsis_w <= slot_w + 0.5 {
                laid.push((ex, ellipsis_w, ellipsis.to_owned()));
                cursor_x = ex + ellipsis_w;
            } else {
                cursor_x = ex;
            }
        }
        if !laid.is_empty() {
            let start_x = if centered {
                ((slot_w - cursor_x) * 0.5).max(0.)
            } else {
                0.
            };
            let font_px = style.size.max(12.);
            let ink_px = font_px * 0.72;
            // Token Monitor `numericText`: travel = 0.59375 * ink, blur = 0.16 * ink.
            let travel = (0.59375 * ink_px).clamp(5.0, 12.0);
            let blur_sigma = (0.16 * ink_px).clamp(1.2, 2.4);
            let pos_spring = Curve::Spring(Spring::from_response(0.353, 0.55));
            let body_spring = Curve::Spring(Spring::from_response(0.278, 1.0));
            let blur_enter = Curve::Spring(Spring::from_response(0.398, 0.91));
            let blur_exit = Curve::Spring(Spring::from_response(0.220, 1.0));
            let travel_tx = Transition::asymmetric(
                Transition::offset(0., travel)
                    .combined(Transition::scale(0.50))
                    .allow_small_scale(),
                Transition::offset(0., -travel)
                    .combined(Transition::scale(0.50))
                    .allow_small_scale(),
            );
            let motion_blur = rune::MotionBlur::auto()
                .with_shutter_angle(135.0)
                .with_smooth_shutter(true)
                .with_max_radius(6.0);
            // Spatial wave keyed by horizontal center `x` at Token Monitor's 32ms/em pace (250ms cap).
            let wave_start = laid
                .first()
                .map_or(0., |(x, adv, _)| start_x + *x + *adv * 0.5);
            let use_gaussian = laid.len() <= 24;
            let mut reel = el()
                .key(format!("{prefix}-reel"))
                .label(line.to_owned())
                .size(slot_w, line_h);
            for (i, (x, adv, glyph)) in laid.into_iter().enumerate() {
                let cx = start_x + x + adv * 0.5;
                let dist = (cx - wave_start).max(0.);
                let delay = (0.032 * dist / font_px).min(0.250);
                let text_el = styled_text(glyph, style).color(white());
                let inner = if use_gaussian {
                    el().key(format!("{prefix}-{idx}-b{i}"))
                        .transition(Transition::blur(blur_sigma))
                        .transition_motion(blur_enter, blur_exit)
                        .transition_opacity_motion(body_spring, body_spring)
                        .enter_delay(delay)
                        .exit_delay(delay)
                        .child(text_el)
                } else {
                    text_el
                };
                let cell = row()
                    .key(format!("{prefix}-{idx}-g{i}"))
                    .absolute(start_x + x, 0.)
                    .size(adv.ceil() + 1., line_h)
                    .center_y()
                    .origin(0.5, 0.5)
                    .transition(travel_tx)
                    .transition_motion(pos_spring, pos_spring)
                    .transition_opacity_motion(body_spring, body_spring)
                    .enter_delay(delay)
                    .exit_delay(delay)
                    .motion_blur(motion_blur)
                    .child(inner);
                reel = reel.child(cell);
            }
            return reel;
        }
    }

    let mut txt = styled_text(line.to_owned(), style)
        .color(white())
        .max_w(slot_w)
        .truncate_fade();
    if centered {
        txt = txt.align(Align::Center);
    }
    let mut node = row().key(format!("{prefix}-{idx}")).size(slot_w, line_h);
    node = if centered { node.center() } else { node.center_y() };
    node = node.child(txt);
    if theme.motion {
        let (scale, spring, exit_s) = if centered {
            (0.94, Spring::new(0.46, 0.14), 0.24)
        } else {
            (0.96, Spring::new(0.42, 0.12), 0.20)
        };
        node = node
            .transition(Transition::roll(Edge::Bottom).combined(Transition::scale(scale)))
            .transition_motion(Curve::Spring(spring), Curve::tween(exit_s, Easing::EASE_OUT));
    }
    node
}

fn resting_content(
    snap: &AudioIslandSnapshot,
    sw: f32,
    text_left: f32,
    slot_w: f32,
    island_spring: Spring,
    theme: Theme,
) -> El {
    let ct = theme.compact_scale();
    let line_h = ct.line_px(20.) + 4.;
    let lyric_node = if let Some((idx, line)) = &snap.lyric {
        lyric_line_view(
            "audio-lyric",
            *idx,
            line,
            slot_w,
            line_h,
            ct.ty_body(),
            true,
            snap.settings.lyric_motion,
            theme,
        )
    } else {
        // Show FULL song title + artist without artificial truncation whenever it fits in `slot_w`.
        let mut inner = row().h(line_h).center().gap(5.);
        if let Some(artist) = snap.artist.as_deref().filter(|a| !a.is_empty()) {
            let title_style = ct.ty_body();
            let artist_style = ct.ty_sub();
            let sep_w = rune::text::advance("·", artist_style).ceil();
            let title_full = rune::text::advance(&snap.title, title_style).ceil() + 2.;
            let artist_full = rune::text::advance(artist, artist_style).ceil() + 2.;
            let sep_span = 5. + sep_w + 5.;
            if title_full + sep_span + artist_full <= slot_w + 1. {
                inner = inner
                    .child(styled_text(snap.title.clone(), title_style).color(white()))
                    .child(styled_text("·", artist_style).color(white().alpha(0.46)))
                    .child(styled_text(artist.to_owned(), artist_style).color(white().alpha(0.64)));
            } else {
                let avail = (slot_w - sep_span).max(48.);
                let artist_w = artist_full.min(avail * 0.45).max(36.);
                let title_w = (avail - artist_w).max(36.);
                inner = inner
                    .child(
                        styled_text(snap.title.clone(), title_style)
                            .color(white())
                            .max_w(title_w)
                            .truncate_fade(),
                    )
                    .child(styled_text("·", artist_style).color(white().alpha(0.46)))
                    .child(
                        styled_text(artist.to_owned(), artist_style)
                            .color(white().alpha(0.64))
                            .max_w(artist_w)
                            .truncate_fade(),
                    );
            }
        } else {
            let title_style = ct.ty_body();
            let title_full = rune::text::advance(&snap.title, title_style).ceil() + 2.;
            let mut label = styled_text(snap.title.clone(), title_style)
                .color(white())
                .align(Align::Center);
            if title_full > slot_w + 1. {
                label = label.max_w(slot_w).truncate_middle();
            }
            inner = inner.child(label);
        }
        let mut node = row()
            .key("audio-title-slot")
            .size(slot_w, line_h)
            .center()
            .child(inner);
        if theme.motion {
            node = node
                .transition(Transition::roll(Edge::Bottom).combined(Transition::scale(0.94)))
                .transition_motion(
                    Curve::Spring(Spring::new(0.46, 0.14)),
                    Curve::tween(0.24, Easing::EASE_OUT),
                );
        }
        node
    };

    let mut stage = el()
        .key("audio-lyric-stage")
        .absolute(text_left, 0.)
        .size(slot_w, PILL_H)
        .clip_fade(0., 6., 0., 6.)
        .center()
        .child(lyric_node);
    if theme.motion {
        stage = stage.frame_motion(Curve::Spring(island_spring));
    }

    // Douasa §05 Three-Phase Liquid Morph: hide resting content rapidly before shell stretches,
    // and reveal it cleanly after the shell settles back to a pill.
    let mut resting = el()
        .key("audio-resting-body")
        .size(sw, PILL_H)
        .child(stage);
    if theme.motion {
        resting = resting
            .frame_motion(Curve::Spring(island_spring))
            .transition(Transition::scale(0.97).combined(Transition::opacity()))
            .transition_motion(
                Curve::tween(0.14, Easing::ENTER),
                Curve::tween(0.065, Easing::EASE_OUT),
            )
            .transition_opacity_motion(
                Curve::tween(0.13, Easing::ENTER),
                Curve::tween(0.06, Easing::EASE_OUT),
            )
            .enter_delay(0.05);
    }
    resting
}

/// The left edge and mute target stay put as the slider grows toward Previous.
fn volume_pod<S: 'static>(
    snap: &AudioIslandSnapshot,
    available: f32,
    row_h: f32,
    theme: Theme,
    dispatch: impl Fn(&mut S, IslandAction, &mut Tx) + Copy + 'static,
) -> El {
    const SIDE: f32 = 32.;
    let open = !snap.settings.volume_compact
        || snap.volume_expanded
        || matches!(snap.feedback, Some(AudioFeedback::Volume));
    let silent = snap.silent();
    let accent = theme.accent;
    let stretch = if open { snap.volume_stretch } else { 0. };
    let mag = stretch.abs();
    let expanded_w = available.min(146.);
    let resting_w: f32 = if snap.settings.volume_percent {
        82.
    } else {
        SIDE
    };
    let base = if open {
        expanded_w
    } else {
        resting_w.min(expanded_w)
    };
    let width = base + 6. * mag;
    let height = SIDE - 3. * mag;
    let radius = height * 0.5;
    let curve = Curve::Spring(if mag > 1e-4 {
        Spring::new(0.14, 0.0)
    } else if open {
        Spring::new(0.40, 0.24)
    } else {
        Spring::new(0.36, 0.16)
    });
    let pod_motion = theme.motion.then_some(curve);
    // Douasa "No Glass-on-Glass" + optical readability over clear lower crystal:
    // use a subtle smoked dark circular backing (`black 0.30` + crisp `0.5pt` hairline)
    // so the white speaker glyph stays razor-sharp even when bold black text on white paper
    // passes right behind the clear bottom glass.
    let base_pod = el()
        .key("audio-volume-pod")
        .absolute(-3. * mag, (row_h - height) * 0.5)
        .size(width, height)
        .radius(radius)
        .clip_rounded(radius);
    let mut pod = if open {
        transport::style_volume_pod(
            base_pod,
            "audio-volume-pod-glass",
            width,
            height,
            open,
            mag,
            accent,
            pod_motion,
            theme,
        )
    } else {
        base_pod
            .fill(Color::BLACK.alpha(0.30))
            .border(tokens::HAIRLINE, white().alpha(0.20))
            .hover(Color::BLACK.alpha(0.44))
    }
    .on_hover_change(move |s: &mut S, over, tx| {
        dispatch(s, IslandAction::VolumeHover(over), tx);
    });
    if open {
        let liquid = transport::volume_fill(
            "audio-exp-vol-fill",
            width,
            SIDE,
            if silent { 0. } else { snap.volume },
            stretch,
            theme,
        );
        let mut slider = el()
            .key("audio-live-volume")
            .role("slider")
            .label(format!("音量 {}", snap.volume_readout()))
            .absolute(0., 0.)
            .size(width, height)
            .cursor(Cursor::Pointer)
            .on_drag(move |s: &mut S, d: &mut Drag, tx| {
                let dragging = !matches!(d.phase, Phase::Up);
                let raw = ((d.x - 10.) / (expanded_w - 20.).max(1.)) as f64;
                dispatch(s, IslandAction::DragVolume { raw, dragging }, tx);
            })
            .child(liquid);
        if theme.motion {
            slider = slider
                .frame_motion(curve)
                .transition(Transition::opacity())
                .transition_motion(Curve::tween(0.14, Easing::ENTER), Curve::linear(0.05));
        }
        pod = pod.child(slider);
    }
    if width >= 76. {
        let ct = theme.compact_scale();
        let style = if silent {
            ct.ty_sub_strong()
        } else {
            ct.ty_sub_num()
        };
        let mut value = row()
            .key("audio-volume-readout")
            .absolute(SIDE, 0.)
            .size(width - SIDE - 10., height)
            .center_y()
            .justify_end()
            .child(styled_text(snap.volume_readout(), style).color(white()));
        if theme.motion {
            value = value
                .frame_motion(curve)
                .transition(Transition::opacity())
                .transition_motion(Curve::tween(0.12, Easing::ENTER), Curve::linear(0.05))
                .enter_delay(0.045);
        }
        pod = pod.child(value);
    }
    let mute = island_btn(
        "audio-mute",
        if silent {
            "取消静音  M"
        } else {
            "静音  M"
        },
        motion_icons::volume_icon(snap.volume, silent, stretch, accent, 18., theme),
        IslandAction::ToggleMute,
        dispatch,
    )
    .absolute(0., 0.)
    .size(SIDE, height)
    .radius(radius)
    .hover(Color::TRANSPARENT);
    if theme.motion {
        pod = pod.frame_motion(curve);
    }
    pod.child(mute)
}

#[allow(clippy::too_many_arguments)]
fn expanded_card<S: 'static>(
    snap: &AudioIslandSnapshot,
    scrub: Option<crate::island::Scrub>,
    sw: f32,
    sh: f32,
    hover_btn: Option<usize>,
    island_spring: Spring,
    theme: Theme,
    dispatch: impl Fn(&mut S, IslandAction, &mut Tx) + Copy + 'static,
) -> El {
    let ct = theme.compact_scale();
    let accent = theme.accent;
    let pad_x = EXP_INSET;
    let top_y = EXP_INSET;
    let close_sz = tokens::CTRL_SM;
    let top_gap = 6.0_f32;
    let close_x = sw - pad_x - close_sz;
    let search_x = close_x - top_gap - close_sz;

    let plated = |btn: El, idx: usize| {
        btn.hover(Color::TRANSPARENT)
            .on_hover_change(move |s: &mut S, over, tx| {
                if over {
                    dispatch(s, IslandAction::ButtonHover(Some(idx)), tx);
                }
            })
    };

    // Indices for the shared hover plate: 1=close, 2=search, 3=prev, 4=next, 5=order.
    // The shared plate follows the pointer. Keep both glyphs unframed at rest.
    let search_btn = plated(
        island_btn(
            "audio-search",
            "一切皆可搜",
            icon(&SEARCH, 15.).color(white().alpha(0.90)),
            IslandAction::ToggleSearch,
            dispatch,
        )
        .size(close_sz, close_sz)
        .radius(close_sz * 0.5),
        2,
    );
    let close_btn = plated(
        island_btn(
            "audio-close",
            "关闭窗口",
            icon(&CLOSE, 14.).color(white().alpha(0.88)),
            IslandAction::Quit,
            dispatch,
        )
        .size(close_sz, close_sz)
        .radius(close_sz * 0.5),
        1,
    );

    let order_badge = if let Some(AudioFeedback::Order(order)) = snap.feedback {
        let lbl = order.label();
        let bw = rune::text::advance(lbl, ct.ty_caption()).ceil() + 14.;
        let mut chip = el()
            .key("audio-exp-order-badge")
            .h(22.)
            .px(7.)
            .center()
            .radius(11.)
            .fill(accent.alpha(0.16))
            .border(1., accent.alpha(0.36))
            .child(styled_text(lbl, ct.ty_caption()).color(accent));
        if theme.motion {
            chip = chip
                .transition(Transition::scale(0.88).combined(Transition::opacity()))
                .transition_motion(Curve::Spring(Spring::new(0.28, 0.16)), Curve::linear(0.08));
        }
        Some((chip, bw))
    } else {
        None
    };
    let badge_reserve = order_badge.as_ref().map_or(0., |(_, w)| *w + 6.);

    // 1. Right of spinning 56x56 circular vinyl disc:
    //    - When synced lyrics are active: Row 1 = compact `Title · Artist`, Row 2 = live Apple Music rolling lyric!
    //    - During intro / no lyrics: Row 1 = primary `Title`, Row 2 = `Artist · Album` (deduplicated).
    let row1_w = (search_x - EXP_META_LEFT - badge_reserve - 8.).max(72.);
    let row2_w = (sw - EXP_META_LEFT - EXP_RIGHT_PAD).max(80.);

    let notice = match &snap.feedback {
        Some(AudioFeedback::Notice(message)) => Some(message),
        _ => None,
    };
    let header_block = if let Some((idx, line)) = &snap.lyric && notice.is_none() {
        let mut meta_row = row()
            .key("audio-exp-meta")
            .absolute(EXP_META_LEFT, top_y + 2.)
            .size(row1_w, 20.)
            .center_y()
            .gap(6.);
        if let Some(artist) = snap.artist.as_deref().filter(|a| !a.is_empty()) {
            let artist_txt = format!("·  {artist}");
            let t_full = rune::text::advance(&snap.title, ct.ty_sub_strong()).ceil() + 2.;
            let a_full = rune::text::advance(&artist_txt, ct.ty_sub()).ceil() + 2.;
            if t_full + 6. + a_full <= row1_w + 1. {
                meta_row = meta_row
                    .child(
                        styled_text(snap.title.clone(), ct.ty_sub_strong())
                            .color(white().alpha(0.76)),
                    )
                    .child(styled_text(artist_txt, ct.ty_sub()).color(white().alpha(0.48)));
            } else {
                let avail = (row1_w - 6.).max(40.);
                let (tw, aw) = transport::split_title_artist_width(t_full, a_full, avail, 32.);
                let mut title_el =
                    styled_text(snap.title.clone(), ct.ty_sub_strong()).color(white().alpha(0.76));
                if t_full > tw + 0.5 {
                    title_el = title_el.max_w(tw).truncate_fade();
                }
                let mut artist_el =
                    styled_text(artist_txt, ct.ty_sub()).color(white().alpha(0.48));
                if a_full > aw + 0.5 {
                    artist_el = artist_el.max_w(aw).truncate_fade();
                }
                meta_row = meta_row.child(title_el).child(artist_el);
            }
        } else {
            meta_row = meta_row.child(
                styled_text(snap.title.clone(), ct.ty_sub_strong())
                    .color(white().alpha(0.76))
                    .max_w(row1_w)
                    .truncate_fade(),
            );
        }

        let line_h = ct.line_px(20.) + 6.;
        let lyric_el = lyric_line_view(
            "audio-exp-lyric",
            *idx,
            line,
            row2_w,
            line_h,
            featured_text(ct),
            false,
            snap.settings.lyric_motion,
            theme,
        );
        let mut lyric_stage = el()
            .key("audio-exp-lyric-stage")
            .absolute(EXP_META_LEFT, top_y + 24.)
            .size(row2_w, 32.)
            .clip_fade(0., 5., 0., 5.)
            .center_y()
            .child(lyric_el);
        if theme.motion {
            lyric_stage = lyric_stage.frame_motion(Curve::Spring(island_spring));
        }

        el().size(sw, top_y + COVER_EXP)
            .child(meta_row)
            .child(lyric_stage)
    } else {
        let mut meta = col()
            .key("audio-exp-meta")
            .absolute(EXP_META_LEFT, top_y)
            .size(row1_w, COVER_EXP)
            .justify_center()
            .gap(3.)
            .child(
                styled_text(snap.title.clone(), featured_text(ct))
                    .color(white())
                    .max_w(row1_w)
                    .truncate_fade(),
            );
        if let Some(sub) = notice.cloned().or_else(|| snap.subtitle_line()) {
            meta = meta.child(
                styled_text(sub, ct.ty_sub())
                    .color(if notice.is_some() { accent } else { white().alpha(0.60) })
                    .max_w(row2_w)
                    .truncate_fade(),
            );
        }
        el().size(sw, top_y + COVER_EXP).child(meta)
    };

    let top_actions_w = badge_reserve + close_sz + top_gap + close_sz;
    let mut top_right = el()
        .key("audio-exp-top-actions")
        .absolute(search_x - badge_reserve, top_y)
        .size(top_actions_w, close_sz)
        .on_hover_change(move |s: &mut S, over, tx| {
            if !over {
                dispatch(s, IslandAction::ButtonHover(None), tx);
            }
        });
    if let Some(hx) = match hover_btn {
        Some(2) => Some(badge_reserve),
        Some(1) => Some(badge_reserve + close_sz + top_gap),
        _ => None,
    } {
        top_right = top_right.child(sliding_plate(
            "audio-top-hover",
            [hx, 0., close_sz, close_sz],
            close_sz * 0.5,
            white().alpha(0.13),
            theme,
        ));
    }
    let mut top_right_row = row()
        .size(top_actions_w, close_sz)
        .center_y()
        .justify_end()
        .gap(top_gap);
    if let Some((chip, _)) = order_badge {
        top_right_row = top_right_row.child(chip);
    }
    top_right = top_right.child(top_right_row.child(search_btn).child(close_btn));

    // Keep the scrub rail anchored to EXP_H so opening inline search expands smoothly downward!
    let base_h = EXP_H.min(sh);
    let timeline_y = (top_y + COVER_EXP + 12.).min(base_h - 68.);
    let timeline_w = (sw - pad_x * 2.).max(140.);
    let middle_row = {
        let cur = scrub.map_or(snap.time, |sc| sc.time);
        let dur = snap.duration;
        let ratio = if snap.ended {
            1.
        } else if dur > 0. {
            (cur / dur).clamp(0., 1.) as f32
        } else {
            0.
        };
        let time_style = ct.ty_caption_num();
        let clock_w =
            rune::text::advance(if dur >= 3600. { "0:00:00" } else { "00:00" }, time_style).ceil()
                + 4.;
        let track_w = (timeline_w - clock_w * 2. - 16.).max(60.);
        let knob = 11.0_f32;
        let span = (track_w - knob).max(1.);
        let knob_x = span * ratio;
        let x_to_time = move |x: f32| ((x - knob * 0.5) / span).clamp(0., 1.) as f64 * dur;

        let scrub_thumb = if scrub.is_some() && theme.glass {
            let lens_w = 24.0_f32;
            let lens_h = 15.0_f32;
            let cx = knob_x + knob * 0.5;
            let lx = (cx - lens_w * 0.5).clamp(0., (track_w - lens_w).max(0.));
            let ly = 11. - lens_h * 0.5;
            let mut drop_el = el()
                .key("audio-seek-lens-droplet")
                .size(lens_w, lens_h)
                .absolute(lx, ly)
                .radius(lens_h * 0.5)
                .shadow(3., 10., Color::BLACK.alpha(0.34))
                .child(transport::liquid_glass_layer(
                    lens_w,
                    lens_h,
                    lens_h * 0.5,
                    transport::GlassMode::LensDroplet,
                    None,
                    theme,
                    None,
                ));
            if theme.motion {
                drop_el = drop_el
                    .transition(Transition::scale(0.65).combined(Transition::opacity()))
                    .transition_motion(
                        Curve::Spring(Spring::new(0.24, 0.22)),
                        Curve::tween(0.10, Easing::EASE_OUT),
                    );
            }
            drop_el
        } else {
            el().size(knob, knob)
                .absolute(knob_x, 11. - knob * 0.5)
                .radius(knob * 0.5)
                .fill(white())
                .group_opacity(if scrub.is_some() { 1. } else { 0. }, 1.)
                .shadow(1., 5., Color::BLACK.alpha(0.32))
        };

        let scrub_rail = el()
            .key("audio-scrub")
            .role("slider")
            .label("播放进度")
            .size(track_w, 22.)
            .cursor(Cursor::Pointer)
            .hover_group()
            .on_drag(move |s: &mut S, d: &mut Drag, tx| {
                if dur <= 0. {
                    return;
                }
                let abs = x_to_time(d.x);
                match d.phase {
                    Phase::Down => {
                        d.data = cur as f32;
                        dispatch(s, IslandAction::ScrubBegin { x: d.x, abs }, tx);
                    }
                    Phase::Move => {
                        dispatch(
                            s,
                            IslandAction::ScrubMove {
                                x: d.x,
                                lift: (-d.dy).max(0.),
                                span,
                                dur,
                                abs,
                            },
                            tx,
                        );
                    }
                    Phase::Up => {
                        dispatch(
                            s,
                            IslandAction::ScrubEnd {
                                x: d.x,
                                lift: (-d.dy).max(0.),
                                span,
                                dur,
                                abs,
                                cancelled: d.cancelled(),
                                orig: d.data as f64,
                            },
                            tx,
                        );
                    }
                }
            })
            .child(
                el().size(track_w, 4.)
                    .absolute(0., 9.)
                    .radius(2.)
                    .fill(Color::BLACK.alpha(0.28))
                    .border(tokens::HAIRLINE, white().alpha(0.18))
                    .group_fill(Color::BLACK.alpha(0.38)),
            )
            .child(
                el().key("audio-scrub-played")
                    .size((knob_x + knob * 0.5).clamp(4., track_w), 4.)
                    .absolute(0., 9.)
                    .radius(2.)
                    .fill(accent),
            )
            .child(scrub_thumb);

        row()
            .key("audio-exp-timeline")
            .absolute(pad_x, timeline_y)
            .size(timeline_w, 22.)
            .center_y()
            .gap(8.)
            .child(
                row()
                    .w(clock_w)
                    .h(20.)
                    .center_y()
                    .child(styled_text(clock(cur), time_style).color(white().alpha(0.92))),
            )
            .child(scrub_rail)
            .child(
                row()
                    .w(clock_w)
                    .h(20.)
                    .justify_end()
                    .center_y()
                    .child(styled_text(clock(dur), time_style).color(white().alpha(0.84))),
            )
    };

    // 3. Bottom transport controls row: [Mute]  ---  [Prev] (Play/Pause) [Next]  ---  [Order]
    let (play_label, play_glyph) = if snap.ended {
        (
            "重新播放  空格",
            icon(&REPLAY, 18.).key("audio-replay-icon").color(ink()),
        )
    } else if snap.playing {
        (
            "暂停  空格",
            motion_icons::playback_icon(true, ink(), 17., theme),
        )
    } else {
        (
            "播放  空格",
            motion_icons::playback_icon(false, ink(), 17., theme),
        )
    };

    let controls_y = (base_h - 52.).max(timeline_y + 22.);
    let controls_w = (sw - pad_x * 2.).max(200.);
    let side_btn = 32.0_f32;
    let prev_w = 34.0_f32;
    let play_d = 38.0_f32;
    let center_gap = 10.0_f32;
    let center_w = prev_w + center_gap + play_d + center_gap + prev_w;
    let center_x = ((controls_w - center_w) * 0.5).max(side_btn + 8.);
    let order_x = (controls_w - side_btn).max(center_x + center_w + 8.);

    let volume = volume_pod(snap, center_x - 8., play_d, theme, dispatch);

    let prev_btn = plated(
        island_btn(
            "audio-prev",
            "上一首  PageUp",
            motion_icons::track_icon(
                false,
                snap.track_impulse,
                white().alpha(if snap.can_prev { 0.98 } else { 0.42 }),
                18.,
                theme,
            ),
            IslandAction::Prev,
            dispatch,
        )
        .size(prev_w, prev_w)
        .radius(prev_w * 0.5)
        .fill(Color::BLACK.alpha(0.22))
        .border(tokens::HAIRLINE, white().alpha(0.14)),
        3,
    )
    .absolute(center_x, (play_d - prev_w) * 0.5);

    let play_btn = island_btn(
        "audio-play",
        play_label,
        play_glyph,
        IslandAction::TogglePlay,
        dispatch,
    );
    let play_btn = transport::play_key(play_btn, play_d, theme)
        .on_hover_change(move |s: &mut S, over, tx| {
            if over {
                dispatch(s, IslandAction::ButtonHover(None), tx);
            }
        })
        .absolute(center_x + prev_w + center_gap, 0.);

    let next_btn = plated(
        island_btn(
            "audio-next",
            "下一首  PageDown",
            motion_icons::track_icon(
                true,
                snap.track_impulse,
                white().alpha(if snap.can_next { 0.98 } else { 0.42 }),
                18.,
                theme,
            ),
            IslandAction::Next,
            dispatch,
        )
        .size(prev_w, prev_w)
        .radius(prev_w * 0.5)
        .fill(Color::BLACK.alpha(0.22))
        .border(tokens::HAIRLINE, white().alpha(0.14)),
        4,
    )
    .absolute(
        center_x + prev_w + center_gap + play_d + center_gap,
        (play_d - prev_w) * 0.5,
    );

    let order_glyph_col = accent.mix(white(), 0.24);
    let order_btn = plated(
        island_btn(
            "audio-order",
            &format!("{}  L", snap.play_order.label()),
            motion_icons::order_icon(
                snap.play_order,
                snap.order_pulse,
                order_glyph_col,
                18.,
                theme,
            ),
            IslandAction::CycleOrder,
            dispatch,
        )
        .size(side_btn, side_btn)
        .radius(side_btn * 0.5)
        .fill(Color::BLACK.alpha(0.30))
        .border(tokens::HAIRLINE, white().alpha(0.20)),
        5,
    )
    .absolute(order_x, (play_d - side_btn) * 0.5);

    let mut controls = el()
        .key("audio-island-controls")
        .absolute(pad_x, controls_y)
        .size(controls_w, play_d)
        .on_hover_change(move |s: &mut S, over, tx| {
            if !over {
                dispatch(s, IslandAction::ButtonHover(None), tx);
            }
        });

    if let Some(h_idx) = hover_btn {
        let plate_rect = match h_idx {
            3 => Some(([center_x, (play_d - prev_w) * 0.5, prev_w, prev_w], prev_w * 0.5)),
            4 => Some((
                [
                    center_x + prev_w + center_gap + play_d + center_gap,
                    (play_d - prev_w) * 0.5,
                    prev_w,
                    prev_w,
                ],
                prev_w * 0.5,
            )),
            5 => Some(([order_x, (play_d - side_btn) * 0.5, side_btn, side_btn], side_btn * 0.5)),
            _ => None,
        };
        if let Some((rect, rad)) = plate_rect {
            controls = controls.child(sliding_plate(
                "audio-island-hover",
                rect,
                rad,
                white().alpha(0.13),
                theme,
            ));
        }
    }

    controls = controls
        .child(volume)
        .child(prev_btn)
        .child(play_btn)
        .child(next_btn)
        .child(order_btn);

    // Keep header_block without `mount_whole()` so the expanded lyric replays the
    // selected LyricMotion (LineRoll or GlyphReel) on every expand transition!
    let mut body = el()
        .key("audio-hover-body")
        .size(sw, sh)
        .child(header_block)
        .child(top_right)
        .child(middle_row)
        .child(controls);

    if theme.motion {
        // Douasa §05 Three-Phase Liquid Morph: fade out fast before collapse, float in gently
        // with ±4pt vertical lift once the superellipse shell blooms open.
        body = body
            .frame_motion(Curve::Spring(island_spring))
            .transition(Transition::offset(0., -4.).combined(Transition::opacity()))
            .transition_motion(
                Curve::Spring(REBOUND),
                Curve::tween(0.065, Easing::EASE_OUT),
            )
            .transition_opacity_motion(
                Curve::tween(0.15, Easing::ENTER),
                Curve::tween(0.06, Easing::EASE_OUT),
            )
            .enter_delay(0.055);
    } else {
        body = body.transition(Transition::none()).mount_whole();
    }
    body
}

const SEARCH_BAR_H: f32 = 50.;

/// Morphs the ENTIRE Desktop Music Island into a pure Search Island while preserving the exact
/// same `DesktopNotch` Siri Liquid Glass shell and iridescent flow rim.
#[allow(clippy::too_many_arguments)]
fn search_island_body<S: 'static>(
    snap: &AudioIslandSnapshot,
    sw: f32,
    sh: f32,
    search_edit: &TextEdit,
    search_idx: usize,
    search_hits: &[omni_search::OmniHit],
    edit_search: fn(&mut S) -> &mut TextEdit,
    on_search_change: fn(&mut S, &mut Tx),
    island_spring: Spring,
    theme: Theme,
    dispatch: impl Fn(&mut S, IslandAction, &mut Tx) + Copy + 'static,
) -> El {
    let ct = theme.compact_scale();
    let accent = theme.accent;
    let clear = !snap.voice_wave.busy() && !search_edit.text.is_empty();
    let searching = !snap.voice_wave.busy() && !search_edit.text.trim().is_empty();
    let pad_l = 18.0_f32;
    let pad_r = 12.0_f32;
    let btn_sz = 28.0_f32;
    let clear_sz = 22.0_f32;
    let voice = snap.voice_wave.for_motion(theme.motion);
    let gap = 10.;
    let search_w = sw - pad_r - btn_sz - gap;
    let voice_w = if snap.voice_enabled {
        voice.button_width(btn_sz, 92.0)
    } else {
        0.
    };
    let input_opacity = if clear { voice.text_opacity() } else { 1.0 };
    let placeholder = if voice.recording() {
        "正在聆听，说完自动结束…"
    } else if voice.transcribing() {
        "正在识别语音…"
    } else {
        "搜索歌曲、视频、列表、设置或粘贴链接…"
    };
    let clamped_idx = if search_hits.is_empty() {
        0
    } else {
        search_idx.min(search_hits.len() - 1)
    };
    let hit_len = search_hits.len();
    let selected_kind = search_hits.get(clamped_idx).map(|h| h.kind.clone());
    let trailing = if clear { clear_sz + gap } else { 0. }
        + if snap.voice_enabled { voice_w + gap } else { 0. };
    let input_w = (search_w - pad_l - 16. - gap - trailing).max(32.);
    let input = text_input(search_edit, ct.ty_body())
        .opacity(input_opacity)
        .disabled(voice.busy())
        .key("audio-island-search")
        .label("一切皆可搜")
        .single_line()
        .animate_edit_layout()
        .size(input_w, 28.)
        .align_y(Align::Center)
        .color(white())
        .placeholder(
            placeholder,
            if voice.visible() {
                accent.alpha(0.86)
            } else {
                white().alpha(0.48)
            },
        )
        .caret(accent, accent.alpha(0.28))
        .on_edit(edit_search)
        .on_input_change(move |s: &mut S, tx: &mut Tx| on_search_change(s, tx))
        .on_input_key(move |s: &mut S, e: &rune::KeyEvent, tx: &mut Tx| match e.key {
            rune::Key::Down if hit_len > 0 => {
                dispatch(s, IslandAction::MoveSearchIdx { delta: 1, len: hit_len }, tx);
                true
            }
            rune::Key::Up if hit_len > 0 => {
                dispatch(s, IslandAction::MoveSearchIdx { delta: -1, len: hit_len }, tx);
                true
            }
            rune::Key::Escape => {
                if !edit_search(s).text.is_empty() {
                    dispatch(s, IslandAction::ClearSearch, tx);
                } else {
                    dispatch(s, IslandAction::CloseSearch, tx);
                }
                true
            }
            _ => false,
        })
        .on_submit(move |s: &mut S, tx: &mut Tx| {
            if let Some(kind) = selected_kind.clone() {
                dispatch(s, IslandAction::ExecuteOmni(kind), tx);
            }
        });

    let mut top_bar = row()
        .key("audio-island-search-box")
        .absolute(0., 0.)
        .size(sw, SEARCH_BAR_H)
        .pl(pad_l)
        .pr(pad_r)
        .gap(gap)
        .center_y()
        .on_background_press(move |_: &mut S, tx: &mut Tx| {
            if !voice.busy() {
                tx.focus_when_shown("audio-island-search", false);
            }
        })
        .child(icon(&SEARCH, 16.)
            .color(if clear || voice.visible() { accent } else { white().alpha(0.72) }))
        .child(input);

    if clear {
        top_bar = top_bar.child(
            island_btn(
                "audio-island-search-clear",
                "清除搜索",
                icon(&CLOSE, 10.).color(white().alpha(0.78)),
                IslandAction::ClearSearch,
                dispatch,
            )
            .size(clear_sz, clear_sz)
            .opacity(input_opacity)
            .disabled(voice.busy())
            .radius(clear_sz * 0.5)
            .fill(white().alpha(0.10)),
        );
    }

    if snap.voice_enabled {
        top_bar = top_bar.child(
            island_btn(
                "audio-island-voice",
                voice.label(snap.voice_ready),
                voice.pill_content(
                    voice_w,
                    btn_sz,
                    16.,
                    26.,
                    white().alpha(0.80),
                    accent,
                    false,
                    theme.motion,
                ),
                IslandAction::ToggleVoice,
                dispatch,
            )
            .size(voice_w, btn_sz)
            .radius(btn_sz * 0.5)
            .hover(if voice.visible() { Color::TRANSPARENT } else { white().alpha(0.10) })
            .press(Color::TRANSPARENT),
        );
    }

    if voice.busy() {
        top_bar = top_bar.on_escape(move |s: &mut S, tx: &mut Tx| {
            dispatch(s, IslandAction::CancelVoice, tx);
        });
    }
    top_bar = top_bar.child(
        island_btn(
            "audio-search-close",
            if voice.busy() { "取消听写并返回音乐岛" } else { "返回音乐岛  Esc" },
            icon(if voice.visible() { &RETURN } else { &CLOSE }, 13.).color(white().alpha(0.78)),
            IslandAction::CloseSearch,
            dispatch,
        )
        .size(btn_sz, btn_sz)
        .radius(btn_sz * 0.5),
    );
    if theme.motion {
        top_bar = top_bar.frame_motion(Curve::Spring(island_spring));
    }

    let mut body = el()
        .key("audio-search-island-body")
        .size(sw, sh)
        .on_background_press(|_: &mut S, tx: &mut Tx| {
            tx.focus_when_shown("audio-island-search", false);
        });

    let list_area_h = (sh - SEARCH_BAR_H).max(0.);
    if searching && list_area_h >= 34. {
        let pad_x = 12.0_f32;
        let inner_w = (sw - pad_x * 2.).max(180.);

        let results_el = if search_hits.is_empty() {
            el().key("audio-island-search-empty")
                .size(inner_w, (list_area_h - 8.).max(28.))
                .center()
                .child(
                    styled_text("没有匹配的结果", ct.ty_caption()).color(white().alpha(0.56)),
                )
        } else {
            let row_h = 40.0_f32;
            let rows: Vec<El> = search_hits
                .iter()
                .enumerate()
                .map(|(i, hit)| {
                    let selected = i == clamped_idx;
                    let kind = hit.kind.clone();
                    let badge_w =
                        (rune::text::advance(hit.badge, ct.ty_caption()).ceil() + 12.).max(36.);
                    let txt_w = (inner_w - badge_w - 28.).max(80.);
                    row()
                        .key(format!("audio-omni-hit-{i}"))
                        .role("button")
                        .label(&hit.title)
                        .focusable(true)
                        .focus_ring(1.5, 0., accent)
                        .size(inner_w, row_h)
                        .px(10.)
                        .gap(8.)
                        .center_y()
                        .justify_between()
                        .radius(12.)
                        .cursor(Cursor::Pointer)
                        .fill(if selected {
                            accent.alpha(0.20)
                        } else {
                            Color::TRANSPARENT
                        })
                        .hover(white().alpha(0.11))
                        .press(white().alpha(0.18))
                        .on_press(move |s: &mut S, tx: &mut Tx| {
                            dispatch(s, IslandAction::ExecuteOmni(kind.clone()), tx);
                        })
                        .child(
                            col()
                                .w(txt_w)
                                .gap(1.)
                                .child(
                                    styled_text(hit.title.clone(), ct.ty_sub_strong())
                                        .color(if selected { accent } else { white() })
                                        .max_w(txt_w)
                                        .truncate_middle(),
                                )
                                .child(
                                    styled_text(hit.subtitle.clone(), ct.ty_caption())
                                        .color(white().alpha(0.56))
                                        .max_w(txt_w)
                                        .truncate_fade(),
                                ),
                        )
                        .child(
                            el().size(badge_w, 19.)
                                .radius(9.5)
                                .center()
                                .fill(white().alpha(if selected { 0.16 } else { 0.08 }))
                                .child(styled_text(hit.badge, ct.ty_caption()).color(if selected {
                                    accent
                                } else {
                                    white().alpha(0.68)
                                })),
                        )
                })
                .collect();
            col()
                .key("audio-island-search-results")
                .size(inner_w, (list_area_h - 12.).max(32.))
                .scroll(ScrollSpec::default())
                .scroll_edge_fade(8.)
                .child(col().w(inner_w).children(rows))
        };

        let mut panel = el()
            .key("audio-island-search-panel")
            .absolute(pad_x, SEARCH_BAR_H + 6.)
            .size(inner_w, (list_area_h - 10.).max(30.))
            .origin(0.5, 0.0)
            .child(results_el);
        if theme.motion {
            panel = panel
                .frame_motion(Curve::Spring(island_spring))
                .transition(Transition::offset(0., -10.).combined(Transition::opacity()))
                .transition_motion(
                    Curve::Spring(Spring::new(0.32, 0.12)),
                    Curve::tween(0.10, Easing::EASE_OUT),
                );
        }
        body = body.child(panel);
    }

    body = body.child(top_bar);
    if snap.voice_enabled
        && let Some(rim) =
            voice.rim_layer(sw, SEARCH_BAR_H, 25., search_w - voice_w * 0.5, accent, false, theme.motion)
    {
        body = body.child(rim);
    }

    if theme.motion {
        body = body
            .frame_motion(Curve::Spring(island_spring))
            .transition(Transition::scale(0.96).combined(Transition::opacity()))
            .transition_motion(
                Curve::Spring(REBOUND),
                Curve::tween(0.10, Easing::EASE_OUT),
            );
    } else {
        body = body.transition(Transition::none()).mount_whole();
    }
    body
}

fn drop_action(tx: &Tx, paths: &[std::path::PathBuf]) -> IslandDrop {
    if matches!(paths, [path] if crate::is_lrc(path) && !path.is_dir()) {
        return IslandDrop::Lyrics;
    }
    if tx.drop_point().is_some_and(|p| p.x > p.w * 0.5) {
        IslandDrop::Queue
    } else {
        IslandDrop::Play
    }
}

fn media_drop_target<S: 'static>(
    surface: El,
    dispatch: impl Fn(&mut S, IslandAction, &mut Tx) + Copy + 'static,
) -> El {
    surface
        .accepts_drag(|_: &S, paths| {
            matches!(paths, [path] if crate::is_lrc(path) && path.is_file())
                || (!paths.is_empty() && paths.iter().all(|p| crate::library::is_media(p) || p.is_dir()))
        })
        .on_drop_hover(move |s: &mut S, over, tx| {
            let action = over.then(|| drop_action(tx, tx.drag_paths().unwrap_or_default()));
            dispatch(s, IslandAction::DropHover(action), tx);
        })
        .on_drop_move(move |s: &mut S, _, tx| {
            if let Some(paths) = tx.drag_paths() {
                dispatch(s, IslandAction::DropHover(Some(drop_action(tx, paths))), tx);
            }
        })
        .on_drop_rejected_hover(move |s: &mut S, over, tx| {
            dispatch(s, IslandAction::DropHover(over.then_some(IslandDrop::Unsupported)), tx);
        })
        .on_drop_files(move |s: &mut S, files, tx| {
            let action = drop_action(tx, files);
            dispatch(s, IslandAction::DropFiles(files.to_vec(), action), tx);
        })
}

pub(super) fn player_drop_target(surface: El) -> El {
    media_drop_target(surface, dispatch_player)
}

pub(super) fn drop_hint(action: IslandDrop, width: f32, height: f32, theme: Theme) -> El {
    let ct = theme.compact_scale();
    let mut hint = el().key("audio-drop-hint").size(width, height).center();
    if matches!(action, IslandDrop::Play | IslandDrop::Queue) {
        let half = width * 0.5;
        let pad = (height * 0.10).clamp(3., 5.);
        let plate_h = (height - pad * 2.).max(24.);
        let plate_w = (half - pad * 2.).max(40.);
        let selected = if action == IslandDrop::Queue { half } else { 0. };
        hint = hint
            .child(
                sliding_plate(
                    "audio-drop-light",
                    [selected + pad, (height - plate_h) * 0.5, plate_w, plate_h],
                    plate_h * 0.5,
                    theme.accent.alpha(0.24),
                    theme,
                )
                .border(1., theme.accent.alpha(0.40)),
            )
            .child(
                el().key("audio-drop-divider")
                    .absolute(half - 0.5, height * 0.27)
                    .size(1., height * 0.46)
                    .radius(0.5)
                    .fill(white().alpha(0.14)),
            );
        for (x, key, glyph, label) in [
            (0., "audio-drop-play", &OPEN_MEDIA, "立即播放"),
            (half, "audio-drop-queue", &QUEUE, "加入队列"),
        ] {
            let active = selected == x;
            let icon_tint = if active { theme.accent } else { white().alpha(0.58) };
            let text_tint = if active { white() } else { white().alpha(0.68) };
            hint = hint.child(
                row()
                    .key(key)
                    .label(label)
                    .absolute(x, 0.)
                    .size(half, height)
                    .center()
                    .gap(7.)
                    .child(icon(glyph, 15.5).color(icon_tint))
                    .child(styled_text(label, ct.ty_sub_strong()).color(text_tint)),
            );
        }
    } else if action == IslandDrop::Lyrics {
        let label = "松开载入歌词";
        hint = hint.label(label).child(
            row()
                .center()
                .gap(7.)
                .child(icon(&LYRICS, 15.5).color(theme.accent))
                .child(styled_text(label, ct.ty_sub_strong()).color(white())),
        );
    } else {
        let label = "请拖入媒体、文件夹或 LRC";
        hint = hint
            .label(label)
            .child(styled_text(label, ct.ty_sub()).color(white().alpha(0.76)));
    }
    if theme.motion {
        hint = hint
            .frame_motion(Curve::Spring(REBOUND))
            .transition(Transition::scale(0.92).combined(Transition::opacity()))
            .transition_motion(Curve::Spring(REBOUND), Curve::linear(0.06));
    }
    hint
}

#[allow(clippy::too_many_arguments)]
fn render_capsule<S: 'static>(
    snap: &AudioIslandSnapshot,
    hovered: bool,
    hover_anchor_w: f32,
    hover_btn: Option<usize>,
    scrub: Option<crate::island::Scrub>,
    anchor: DockAnchor,
    drop_intent: Option<IslandDrop>,
    search_open: bool,
    search_edit: &TextEdit,
    search_idx: usize,
    edit_search: fn(&mut S) -> &mut TextEdit,
    on_search_change: fn(&mut S, &mut Tx),
    w: f32,
    h: f32,
    theme: Theme,
    dispatch: impl Fn(&mut S, IslandAction, &mut Tx) + Copy + 'static,
) -> El {
    let accent = theme.accent;
    let max_pill_w = (w - MARGIN_X * 2.).min(PILL_MAX_W).max(PILL_MIN_W);
    let max_card_w = (w - MARGIN_X * 2.).min(640.).max(260.);
    let max_card_h = (h - MARGIN_TOP - MARGIN_BOTTOM).max(112.);
    let (rest_w, text_left, slot_w) = resting_metrics(snap, theme, max_pill_w);

    let search_hits = if search_open && !snap.voice_wave.busy() && !search_edit.text.trim().is_empty() {
        omni_search::query_catalog(&snap.search_catalog, &search_edit.text)
    } else {
        Vec::new()
    };

    // Dragging media over the island morphs the entire capsule into a clean, compact
    // Liquid Glass drop pill containing only the two drop zones (Play / Queue) or lyrics hint.
    let show_drop = drop_intent.is_some();
    // Stay rock-solid expanded when hovered, searching, or scrubbing!
    let show_expanded =
        !show_drop && (hovered || search_open || scrub.is_some() || snap.volume_dragging);
    let live = if show_drop || show_expanded {
        None
    } else {
        live_capsule(snap, theme, max_pill_w, dispatch)
    };
    let showing_live = live.is_some();

    let (mut sw, sh, dx, dy, stretching, elastic_snap) = if let Some(intent) = drop_intent {
        let min_w = match intent {
            IslandDrop::Play | IslandDrop::Queue => 304.0_f32,
            IslandDrop::Lyrics => 210.0_f32,
            IslandDrop::Unsupported => 256.0_f32,
        };
        (
            rest_w.max(min_w).min(max_card_w),
            DROP_PILL_H,
            0.,
            0.,
            false,
            false,
        )
    } else if let Some(act) = &live {
        (
            act.width.min(max_pill_w),
            act.height.min(PILL_H),
            act.dx,
            act.dy,
            act.stretching,
            act.elastic_snap,
        )
    } else if search_open {
        let searching = !snap.voice_wave.busy() && !search_edit.text.trim().is_empty();
        let ew = if searching { 448.0_f32 } else { 420.0_f32 }.min(max_card_w);
        let eh = if !searching {
            SEARCH_BAR_H
        } else if search_hits.is_empty() {
            SEARCH_BAR_H + 46.
        } else {
            (SEARCH_BAR_H + search_hits.len().min(5) as f32 * 40. + 16.).min(max_card_h)
        };
        (ew, eh, 0., 0., false, false)
    } else if show_expanded {
        let ew = expanded_width(snap, hover_anchor_w, theme, max_card_w);
        let eh = EXP_H.min(max_card_h);
        (ew, eh, 0., 0., false, false)
    } else {
        (rest_w, PILL_H, 0., 0., false, false)
    };

    if !show_drop && theme.motion && show_expanded && !search_open && scrub.is_none() && !snap.volume_dragging {
        sw = (sw + 10. * snap.track_impulse.abs()).min(max_card_w);
    }
    let (sx, sy) = anchored_origin(w, h, sw, sh, anchor, dx, dy);
    let island_spring = if show_drop || elastic_snap {
        REBOUND
    } else if stretching {
        Spring::new(0.14, 0.0)
    } else if showing_live {
        Spring::new(0.32, 0.30)
    } else if show_expanded {
        EXPAND
    } else {
        COLLAPSE
    };

    let content = if let Some(intent) = drop_intent {
        drop_hint(intent, sw, sh, theme)
    } else if let Some(act) = live {
        act.content
    } else if search_open {
        search_island_body(
            snap,
            sw,
            sh,
            search_edit,
            search_idx,
            &search_hits,
            edit_search,
            on_search_change,
            island_spring,
            theme,
            dispatch,
        )
    } else if show_expanded {
        expanded_card(
            snap,
            scrub,
            sw,
            sh,
            hover_btn,
            island_spring,
            theme,
            dispatch,
        )
    } else {
        resting_content(snap, sw, text_left, slot_w, island_spring, theme)
    };

    // Constant 26pt superellipse radius (`tokens::RADIUS_4XL`) across both collapsed 40pt pill
    // (`min(26, 20) == 20pt` exact semicircle!) and expanded 158pt card (`26pt`), keeping
    // `surface`, `audio-content-clip`, and `glisse_glass.wgsl` 100% locked on every morph frame.
    let radius = tokens::RADIUS_4XL;
    let mut surface = transport::desktop_glass(theme, show_expanded)
        .key("audio-island-surface")
        .role("region")
        .label("灵动音乐岛")
        .hit()
        .absolute(sx, sy)
        .size(sw, sh)
        .radius(radius)
        .continuous_corners()
        .on_hover_change(move |s: &mut S, over, tx| {
            dispatch(
                s,
                IslandAction::CapsuleHover {
                    over,
                    resting_w: rest_w,
                },
                tx,
            );
        })
        .on_wheel(move |s: &mut S, e, tx| {
            dispatch(s, IslandAction::Wheel(e), tx);
            true
        })
        .on_drag(move |s: &mut S, d: &mut Drag, tx| match d.phase {
            Phase::Down => {
                d.data = 0.;
                if d.clicks >= 2 {
                    d.data = 1.;
                    dispatch(s, IslandAction::ExitMini, tx);
                }
            }
            Phase::Move => {
                if d.data == 0. && d.dx.hypot(d.dy) >= 4. {
                    d.data = 1.;
                    tx.drag_window();
                }
            }
            Phase::Up => {
                // A tap may arrive without a preceding hover (pen or touch).
                if d.data == 0. && !d.cancelled() && !show_expanded {
                    dispatch(s, IslandAction::CapsuleHover { over: true, resting_w: rest_w }, tx);
                }
            }
        });
    let rim_motion = theme.motion.then_some(Curve::Spring(island_spring));
    if showing_live && drop_intent.is_none() {
        surface = surface.border(1.5, accent.alpha(if stretching { 0.74 } else { 0.56 }));
    }
    surface = surface.child(
        transport::liquid_glass_layer(
            sw,
            sh,
            radius,
            transport::GlassMode::DesktopNotch,
            rim_motion,
            theme,
            (!showing_live).then_some(snap.light),
        )
        .key("music-rim"),
    );
    let mut clipped_inner = el()
        .key("audio-content-clip")
        .absolute(0., 0.)
        .size(sw, sh)
        .radius(radius)
        .continuous_corners()
        .clip_rounded(radius)
        .child(content);
    if !show_drop && !showing_live && !search_open {
        // Inset the disc concentrically: (14, 14) inside 26pt outer radius -> 12pt cover radius.
        let (cover_sz, cover_x, cover_y) = if show_expanded {
            (COVER_EXP, EXP_INSET, EXP_INSET)
        } else {
            (COVER_REST, COVER_INSET, COVER_INSET)
        };
        let mut cover = cover_disc(snap, cover_sz, show_expanded, rim_motion, theme, dispatch)
            .absolute(cover_x, cover_y);
        if theme.motion {
            cover = cover
                .frame_motion(Curve::Spring(island_spring))
                .transition(Transition::scale(0.86).combined(Transition::opacity()))
                .transition_motion(Curve::Spring(Spring::new(0.28, 0.20)), Curve::linear(0.05));
        }
        clipped_inner = clipped_inner.child(cover);
    }
    if let Some(curve) = rim_motion {
        clipped_inner = clipped_inner.frame_motion(curve);
    }
    surface = surface.child(clipped_inner);
    if theme.motion {
        surface = surface
            .frame_motion(Curve::Spring(island_spring))
            // Uniform scaling keeps the backdrop effect in window coordinates.
            .press_scale(0.978)
            .press_motion(
                Curve::tween(0.075, Easing::EASE_OUT),
                Curve::Spring(REBOUND),
            );
    }

    el().key("audio-island")
        .absolute(0., 0.)
        .size(w, h)
        .fill(Color::TRANSPARENT)
        .transition(Transition::none())
        .on_window_focus(move |s: &mut S, focused, tx| {
            if !focused {
                dispatch(s, IslandAction::DismissSearchOutside, tx);
            }
        })
        .child(media_drop_target(surface, dispatch))
}

/// Dismisses Desktop Music Island search mode when the host window loses focus.
pub(super) fn dismiss_search_on_blur(s: &mut Player, tx: &mut Tx) {
    dispatch_player(s, IslandAction::DismissSearchOutside, tx);
}

/// Renders the Audio Dynamic Island inside the main window (used by unit tests & `playback_test`).
pub(super) fn view(s: &Player, w: f32, h: f32, theme: Theme) -> El {
    let snap = AudioIslandSnapshot::from_player(s);
    render_capsule(
        &snap,
        s.island.audio_island_hovered,
        s.island.audio_island_hover_w,
        s.hover.index(HoverGroup::AudioIsland),
        s.scrub,
        s.island.audio_island_anchor,
        s.island.audio_drop_intent,
        s.island.audio_island_search_open,
        &s.island.audio_island_search,
        s.island.audio_island_search_idx,
        |s: &mut Player| &mut s.island.audio_island_search,
        |s: &mut Player, tx: &mut Tx| {
            s.island.audio_island_search_idx = 0;
            tx.animated();
        },
        w,
        h,
        theme,
        dispatch_player,
    )
    .on_background_press(|s: &mut Player, tx: &mut Tx| {
        dispatch_player(s, IslandAction::DismissSearchOutside, tx);
    })
}

/// Renders the Audio Dynamic Island inside Rune's native transparent floating `Overlay`.
pub(crate) fn overlay_view(st: &AudioOverlayState, cx: &mut Cx<AudioOverlayState>) -> El {
    cx.press_on_return();
    cx.keyboard_focus_only();
    let (w, h) = cx.window_size();
    let settings = st.snap.settings;
    let light = !settings.scheme.is_dark(cx.system_dark());
    let motion = settings.motion && !cx.system_reduced_motion();
    cx.reduced_motion(!motion);
    let p = match settings.accent {
        Accent::Video => st.snap.adaptive,
        Accent::Mint => Palette::default(),
        Accent::System => Palette::flat(cx.accent()),
        Accent::Custom => Palette::flat(Color::srgb(settings.custom)),
    };
    let theme = Theme {
        accent: palette::legible(p.accent, false),
        wash: p.wash,
        secondary: palette::legible(p.secondary, false),
        glass: settings.glass && !cx.system_reduced_transparency(),
        high_contrast: cx.system_increased_contrast(),
        motion,
        light,
        scale: settings.text_scale.factor(),
        fg: if light { ink() } else { white() },
        base: Color::srgb(if light { 0xfaf9f5 } else { 0x1e1d1b }),
    };
    let energize = if st.scrub.is_some() || st.snap.volume_dragging {
        1.0
    } else if st.hovered || st.search_open {
        0.35
    } else {
        0.0
    };
    super::glass_compositor::publish_desktop_interaction(st.pointer, energize);
    super::glass_compositor::publish_desktop_tuning(settings.glass_tuning);
    let mut root = render_capsule(
        &st.snap,
        st.hovered,
        st.hover_anchor_w,
        st.hover_btn,
        st.scrub,
        st.anchor,
        st.drop_intent,
        st.search_open,
        &st.search,
        st.search_idx,
        |st: &mut AudioOverlayState| &mut st.search,
        |st: &mut AudioOverlayState, tx: &mut Tx| {
            st.search_idx = 0;
            tx.animated();
        },
        w,
        h,
        theme,
        dispatch_overlay,
    )
    .on_pointer_move_local(|st: &mut AudioOverlayState, p, _| {
        let next = [p.x, p.y];
        if st.pointer.is_none_or(|prev| (prev[0] - next[0]).hypot(prev[1] - next[1]) >= 2.0) {
            st.pointer = Some(next);
        }
    });
    if let Some(surface) = root.children.first_mut() {
        let mut island = std::mem::replace(surface, el()).on_screen_layout(|st: &mut AudioOverlayState, rect| {
            if st.reveal_start.is_none() {
                st.observe_screen_rect(rect);
            }
        });
        // Transform one live surface. Group opacity would force the glass into a
        // transparent offscreen layer during the very frames that need it most.
        if st.reveal_start.is_some() && motion {
            let x = match st.anchor.x {
                AnchorX::Left => 0.,
                AnchorX::Center => 0.5,
                AnchorX::Right => 1.,
            };
            let (y, offset) = match st.anchor.y {
                AnchorY::Top => (0., -8.),
                AnchorY::Bottom => (1., 10.),
            };
            let remaining = 1. - st.reveal_progress;
            island = island.origin(x, y)
                .offset(0., offset * remaining)
                .scale(1. - 0.2 * remaining);
        }
        *surface = island;
    }
    root
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collapsed_overlay_ignores_time_ticks_but_tracks_time_lyrics_and_hover_instantly() {
        let mut st = AudioOverlayState::default();
        let mut snap = AudioIslandSnapshot::default();
        snap.loaded = true;
        snap.playing = true;
        snap.duration = 240.0;
        snap.time = 10.0;
        snap.lyric = Some((0, "第一句歌词".into()));
        st.snap = snap.clone();

        // Collapsed resting pill: 20Hz time advances do NOT require overlay redraws.
        let mut tx = Tx::default();
        let mut redraws_collapsed = 0u32;
        for step in 1..=200 {
            let mut next = snap.clone();
            next.time = 10.0 + step as f64 * 0.05;
            if st.apply(next, &mut tx) {
                redraws_collapsed += 1;
            }
        }
        assert_eq!(
            redraws_collapsed, 0,
            "collapsed pill must skip pure mpv time-tick redraws"
        );
        assert!(
            (st.snap.time - 20.0).abs() < 1e-6,
            "collapsed pill must still track live time silently for instant hover reveal"
        );

        // New lyric line while collapsed MUST trigger an immediate redraw.
        let mut next_lyric = st.snap.clone();
        next_lyric.lyric = Some((1, "第二句歌词".into()));
        assert!(st.apply(next_lyric, &mut tx));

        // Hovering expands and redraws on live timeline ticks.
        dispatch_overlay(
            &mut st,
            IslandAction::CapsuleHover {
                over: true,
                resting_w: 240.0,
            },
            &mut tx,
        );
        assert!(st.hovered);
        let mut next_tick = st.snap.clone();
        next_tick.time += 0.25;
        assert!(
            st.apply(next_tick, &mut tx),
            "expanded hovered card must redraw timeline when time advances"
        );
    }
}
