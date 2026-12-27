//! Pointer proximity and temporary readouts are independent of the media clock.
use crate::{Controls, Feedback, Player};
use rune::{Tx, WheelEvent};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoverGroup {
    HomeToolbar,
    HomeOmniboxActions,
    HomeSearchResults,
    HomeSourceMenu,
    HomeList,
    BgIsland,
    SidebarList,
    SidebarSwitcher,
    TransportLeft,
    TransportRight,
    Flyout,
    SettingsNav,
    SettingsScheme,
    SettingsAccent,
    SettingsDropdown,
    AudioIsland,
    ContextMenu,
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct HoverState {
    pub active: Option<(HoverGroup, usize)>,
}

impl HoverState {
    pub fn index(self, group: HoverGroup) -> Option<usize> {
        self.active.and_then(|(g, i)| (g == group).then_some(i))
    }

    pub fn enter(&mut self, group: HoverGroup, idx: usize, tx: &mut Tx) {
        if self.active != Some((group, idx)) {
            self.active = Some((group, idx));
            tx.animated();
        }
    }

    pub fn leave_group(&mut self, group: HoverGroup, tx: &mut Tx) {
        if matches!(self.active, Some((g, _)) if g == group) {
            self.active = None;
            tx.animated();
        }
    }

    pub fn clear(&mut self) {
        self.active = None;
    }
}

pub struct Island {
    pub expanded: bool,
    pub quiet_chrome: bool,
    pub volume_expanded: bool,
    pub volume_hovered: bool,
    pub volume_stretch: f32,
    pub jump_impulse: f32,
    pub track_impulse: f32,
    pub order_pulse: bool,
    pub audio_island_hovered: bool,
    pub audio_island_pointer_over: bool,
    pub audio_drop_intent: Option<crate::IslandDrop>,
    pub audio_island_hover_w: f32,
    pub audio_island_anchor: crate::ui::DockAnchor,
    pub audio_island_search_open: bool,
    pub audio_island_search: rune::TextEdit,
    pub audio_island_search_idx: usize,
    pub bg_island_hovered: bool,
    pub bg_island_hover_w: f32,
    bg_island_collapse_at: Option<f64>,
    volume_collapse_at: Option<f64>,
    stretch_release_at: Option<f64>,
    jump_release_at: Option<f64>,
    track_release_at: Option<f64>,
    order_release_at: Option<f64>,
    collapse_at: Option<f64>,
    wheel: f32,
}

impl Default for Island {
    fn default() -> Self {
        Self {
            expanded: true,
            quiet_chrome: false,
            volume_expanded: false,
            volume_hovered: false,
            volume_stretch: 0.,
            jump_impulse: 0.,
            track_impulse: 0.,
            order_pulse: false,
            audio_island_hovered: false,
            audio_island_pointer_over: false,
            audio_drop_intent: None,
            audio_island_hover_w: 0.,
            audio_island_anchor: crate::ui::DockAnchor::default(),
            audio_island_search_open: false,
            audio_island_search: rune::TextEdit::default(),
            audio_island_search_idx: 0,
            bg_island_hovered: false,
            bg_island_hover_w: 0.,
            bg_island_collapse_at: None,
            volume_collapse_at: None,
            stretch_release_at: None,
            jump_release_at: None,
            track_release_at: None,
            order_release_at: None,
            collapse_at: None,
            wheel: 0.,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrubPrecision {
    Normal,
    Half,
    Quarter,
    Fine,
}

impl ScrubPrecision {
    pub fn from_lift(lift: f32) -> Self {
        if lift >= 168. {
            Self::Fine
        } else if lift >= 96. {
            Self::Quarter
        } else if lift >= 36. {
            Self::Half
        } else {
            Self::Normal
        }
    }

    pub fn factor(self) -> f64 {
        match self {
            Self::Normal => 1.0,
            Self::Half => 0.5,
            Self::Quarter => 0.25,
            Self::Fine => 0.1,
        }
    }

    pub fn label(self) -> Option<&'static str> {
        match self {
            Self::Normal => None,
            Self::Half => Some("精调 0.5×"),
            Self::Quarter => Some("精调 0.25×"),
            Self::Fine => Some("精调 0.1×"),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Scrub {
    pub time: f64,
    last_x: f32,
    pub precision: ScrubPrecision,
    used_fine: bool,
}

impl Scrub {
    pub fn begin(x: f32, time: f64) -> Self {
        Self {
            time,
            last_x: x,
            precision: ScrubPrecision::Normal,
            used_fine: false,
        }
    }

    pub fn drag(&mut self, x: f32, lift: f32, span: f32, duration: f64, abs_time: f64) -> f64 {
        let precision = ScrubPrecision::from_lift(lift);
        self.precision = precision;
        if precision != ScrubPrecision::Normal {
            self.used_fine = true;
        }
        if !self.used_fine {
            self.time = abs_time.clamp(0., duration);
        } else if span > 1. {
            let dx = (x - self.last_x) as f64;
            let dt = (dx / span as f64) * duration * precision.factor();
            self.time = (self.time + dt).clamp(0., duration);
        }
        self.last_x = x;
        self.time
    }
}

pub(crate) fn rubber_band(excess: f32) -> f32 {
    let a = excess.abs();
    if a <= 1e-4 {
        return 0.;
    }
    excess.signum() * (a / (a + 0.55)).clamp(0., 1.)
}

impl Player {
    pub fn expand(&mut self, tx: &mut Tx) {
        self.island.collapse_at = None;
        self.island.quiet_chrome = false;
        if !self.island.expanded {
            self.island.expanded = true;
            if self.controls.visible() {
                self.position_captions();
            }
            tx.animated();
        }
    }

    fn dock_held(&self, tx: &Tx) -> bool {
        self.scrub.is_some()
            || self.adjusting_volume
            || (self.pip && self.island.volume_hovered)
            || self.panel.is_some()
            || self.sidebar_open()
            || self.dragging
            || self.island.audio_drop_intent.is_some()
            || tx.pressing()
            || (tx.focus_visible() && tx.focused().is_some())
    }

    fn controls_held(&self, tx: &Tx) -> bool {
        self.dock_held(tx)
            || self.settings_ui.is_open()
            || self.playlist_picker
            || self.omni_overlay
            || self.playlist_modal.is_some()
    }

    pub fn in_island_zone(&self, x: f32, y: f32, w: f32, h: f32) -> bool {
        let stage_x = crate::ui::sidebar_stage_inset(self, w);
        let stage_w = (w - stage_x).max(200.);
        let center_x = stage_x + stage_w * 0.5;
        let centre = (x - center_x).abs();
        let edge = h - y;
        if self.pip {
            return if self.island.expanded {
                edge <= 66.
            } else {
                edge <= 50. && (x - w * 0.5).abs() <= (w * 0.42).max(105.)
            };
        }
        // Entire bottom edge is a fast path. A larger exit zone avoids
        // oscillation when the pointer is resting on a moving boundary.
        let (reach, depth) = if self.island.expanded {
            (
                crate::ui::island_width(stage_w) * 0.5 + 28.,
                h - crate::ui::dock_top(stage_w, h) + crate::ui::FILE_RISE,
            )
        } else {
            (crate::ui::PILL_MAX_WIDTH * 0.5 + 18., 104.)
        };
        edge <= 48. || (edge <= depth && centre <= reach)
    }

    pub fn proximity(&mut self, x: f32, y: f32, w: f32, h: f32, tx: &mut Tx) {
        if self.in_island_zone(x, y, w, h) || self.panel.is_some() || self.sidebar_open() {
            self.expand(tx);
        } else if self.island.expanded && self.island.collapse_at.is_none() {
            let due = tx.clock() + 0.34;
            self.island.collapse_at = Some(due);
            tx.wake_at(due);
        }
    }

    pub fn pointer_move(&mut self, p: rune::PointerEvent, tx: &mut Tx) {
        // Require a slightly larger pointer travel when completely hidden so
        // accidental desk vibrations or touchpad micro-jitter don't bounce subtitles.
        let threshold = if matches!(self.controls, Controls::Hidden) {
            10.
        } else {
            4.
        };
        if p.touch()
            || self
                .pointer
                .is_some_and(|(x, y)| (x - p.x).hypot(y - p.y) < threshold)
        {
            tx.live_only();
            return;
        }
        let was_visible = self.controls.visible();
        let was_quiet = self.island.quiet_chrome;
        let expanded = self.island.expanded;
        let was_sidebar = self.sidebar.mode;
        self.pointer = Some((p.x, p.y));
        self.proximity(p.x, p.y, p.w, p.h, tx);

        // Left-edge hover magnetic peek trigger for the playback playlist sidebar
        // (enabled in SideSplit windows >= 620pt so narrow mini-windows don't trigger accidentally).
        let can_edge_peek = !self.showing_home()
            && !self.pip
            && !self.is_audio_island()
            && p.w >= crate::ui::SIDEBAR_COMPACT_MAX_W
            && self.media.loaded()
            && !self.settings_ui.is_open()
            && !self.omni_overlay
            && !self.playlist_picker
            && self.playlist_modal.is_none()
            && self.scrub.is_none()
            && !self.adjusting_volume
            && self.panel.is_none();
        let in_left_edge =
            p.x <= 14. && p.y >= 56. && p.y <= (p.h - 92.).max(120.);
        if can_edge_peek && !self.sidebar_open() && in_left_edge {
            self.sidebar.open_edge_peek();
            self.expand(tx);
            tx.animated();
        } else if self.sidebar.is_peek() {
            let right = crate::ui::sidebar_right_edge(p.w);
            if p.x > right + 18. {
                self.sidebar.hovered = false;
            }
            if p.x <= right + 18.
                || self.sidebar.hovered
                || self.sidebar.switcher_open
                || !self.sidebar.search.text.is_empty()
            {
                self.sidebar.close_at = None;
            } else if self.sidebar.close_at.is_none() {
                let due = tx.clock() + 0.26;
                self.sidebar.close_at = Some(due);
                tx.wake_at(due);
            }
        }

        let sidebar_changed = was_sidebar != self.sidebar.mode;
        let near_glass = self.in_island_zone(p.x, p.y, p.w, p.h)
            || self.panel.is_some()
            || self.sidebar_open();
        if was_visible
            && !was_quiet
            && expanded == self.island.expanded
            && !sidebar_changed
            && !near_glass
        {
            tx.live_only()
        }
        self.reveal(tx);
    }

    pub fn wheel(&mut self, e: WheelEvent, tx: &mut Tx) -> bool {
        if !self.media.loaded()
            || self.showing_home()
            || !self.settings.wheel_volume
            || self.settings_ui.is_open()
            || self.playlist_picker
            || self.panel.is_some()
            || (self.sidebar_open()
                && self
                    .pointer
                    .is_some_and(|(px, _)| px <= crate::ui::sidebar_right_edge(self.viewport.map_or(992., |(w, _)| w)) + 16.))
            || e.touch
            || e.dy.abs() <= e.dx.abs()
        {
            return false;
        }
        let step = self.settings.volume_step as f32;
        let delta = if e.precise {
            self.island.wheel += e.dy / 9.;
            let quantized = self.island.wheel.trunc();
            self.island.wheel -= quantized;
            quantized.clamp(-step, step)
        } else {
            e.dy.signum() * step
        };
        if delta != 0. {
            self.step_volume(delta as f64, tx);
            if self.settings.quiet_keys {
                self.peek(tx);
            } else {
                self.reveal(tx);
            }
        }
        true
    }

    pub fn kick_volume_stretch(&mut self, dir: f32, tx: &mut Tx) {
        let cur = (self.island.volume_stretch * dir).max(0.);
        self.island.volume_stretch = (cur + 0.54).min(0.95) * dir;
        let due = tx.clock() + 0.14;
        self.island.stretch_release_at = Some(due);
        tx.wake_at(due);
        tx.animated();
    }

    pub fn kick_jump_impulse(&mut self, dir: f32, tx: &mut Tx) {
        self.island.jump_impulse = dir.signum();
        let due = tx.clock() + 0.15;
        self.island.jump_release_at = Some(due);
        tx.wake_at(due);
        tx.animated();
    }

    pub fn kick_track_impulse(&mut self, dir: f32, tx: &mut Tx) {
        self.island.track_impulse = dir.signum();
        let due = tx.clock() + 0.18;
        self.island.track_release_at = Some(due);
        tx.wake_at(due);
        tx.animated();
    }

    pub fn kick_order_pulse(&mut self, tx: &mut Tx) {
        self.island.order_pulse = true;
        let due = tx.clock() + 0.22;
        self.island.order_release_at = Some(due);
        tx.wake_at(due);
        tx.animated();
    }

    pub fn hover_bg_island(&mut self, over: bool, resting_w: f32, tx: &mut Tx) {
        if over {
            self.island.bg_island_collapse_at = None;
            if !self.island.bg_island_hovered {
                self.island.bg_island_hovered = true;
                self.island.bg_island_hover_w = resting_w;
                tx.animated();
            }
        } else if self.island.bg_island_hovered {
            let due = tx.clock() + 0.26;
            self.island.bg_island_collapse_at = Some(due);
            tx.wake_at(due);
        }
    }

    pub fn hover_volume(&mut self, over: bool, tx: &mut Tx) {
        self.island.volume_hovered = over;
        if over {
            self.expand_volume(tx);
        } else {
            self.collapse_volume_soon(tx);
        }
    }

    pub fn expand_volume(&mut self, tx: &mut Tx) {
        self.island.volume_collapse_at = None;
        if !self.island.volume_expanded {
            self.island.volume_expanded = true;
            tx.animated();
        }
    }

    pub fn expand_volume_for(&mut self, delay: f64, tx: &mut Tx) {
        let was_open = self.island.volume_expanded;
        self.island.volume_expanded = true;
        if self.island.volume_hovered || self.adjusting_volume {
            self.island.volume_collapse_at = None;
        } else {
            let due = tx.clock() + delay;
            self.island.volume_collapse_at = Some(due);
            tx.wake_at(due);
        }
        if !was_open {
            tx.animated();
        }
    }

    pub fn collapse_volume_soon(&mut self, tx: &mut Tx) {
        if self.island.volume_expanded && !self.island.volume_hovered && !self.adjusting_volume {
            let due = tx.clock() + 0.34;
            self.island.volume_collapse_at = Some(due);
            tx.wake_at(due);
        }
    }

    pub fn clear_collapse_timer(&mut self) {
        self.island.collapse_at = None;
    }

    pub fn reset_volume_bar(&mut self) {
        self.island.volume_expanded = false;
        self.island.volume_hovered = false;
        self.island.volume_collapse_at = None;
        self.island.volume_stretch = 0.;
        self.island.stretch_release_at = None;
    }

    pub fn set_volume_stretch(&mut self, stretch: f32, tx: &mut Tx) {
        let changed = (self.island.volume_stretch - stretch).abs() > 1e-4;
        self.island.volume_stretch = stretch;
        self.island.stretch_release_at = None;
        if changed {
            tx.animated();
        }
    }

    pub fn poll_island(&mut self, now: f64, tx: &mut Tx) -> bool {
        let mut changed = false;
        let dock_held = self.dock_held(tx);
        let controls_held = self.controls_held(tx);
        if let Some(until) = self.island.stretch_release_at {
            if now >= until {
                self.island.stretch_release_at = None;
                if self.island.volume_stretch != 0. {
                    self.island.volume_stretch = 0.;
                    tx.animated();
                    changed = true;
                }
            } else {
                tx.wake_at(until);
            }
        }
        if let Some(until) = self.island.jump_release_at {
            if now >= until {
                self.island.jump_release_at = None;
                if self.island.jump_impulse != 0. {
                    self.island.jump_impulse = 0.;
                    tx.animated();
                    changed = true;
                }
            } else {
                tx.wake_at(until);
            }
        }
        if let Some(until) = self.island.track_release_at {
            if now >= until {
                self.island.track_release_at = None;
                if self.island.track_impulse != 0. {
                    self.island.track_impulse = 0.;
                    tx.animated();
                    changed = true;
                }
            } else {
                tx.wake_at(until);
            }
        }
        if let Some(until) = self.island.order_release_at {
            if now >= until {
                self.island.order_release_at = None;
                if self.island.order_pulse {
                    self.island.order_pulse = false;
                    tx.animated();
                    changed = true;
                }
            } else {
                tx.wake_at(until);
            }
        }
        if let Some(until) = self.sidebar.close_at {
            if !self.sidebar.is_peek()
                || self.sidebar.hovered
                || self.sidebar.switcher_open
                || !self.sidebar.search.text.is_empty()
            {
                self.sidebar.close_at = None;
            } else if now < until {
                tx.wake_at(until);
            } else {
                self.sidebar.close();
                self.hover.leave_group(HoverGroup::SidebarList, tx);
                self.hover.leave_group(HoverGroup::SidebarSwitcher, tx);
                tx.animated();
                changed = true;
            }
        }
        if let Some(until) = self.island.bg_island_collapse_at {
            if now < until {
                tx.wake_at(until);
            } else {
                self.island.bg_island_collapse_at = None;
                if self.island.bg_island_hovered {
                    self.island.bg_island_hovered = false;
                    self.island.bg_island_hover_w = 0.;
                    self.hover.leave_group(HoverGroup::BgIsland, tx);
                    tx.animated();
                    changed = true;
                }
            }
        }
        if let Some(until) = self.island.volume_collapse_at {
            if self.adjusting_volume
                || self.island.volume_hovered
                || (!self.pip && !self.settings.volume_compact)
            {
                self.island.volume_collapse_at = None;
            } else if now < until {
                tx.wake_at(until);
            } else {
                self.island.volume_collapse_at = None;
                if self.island.volume_expanded {
                    self.island.volume_expanded = false;
                    self.island.volume_stretch = 0.;
                    self.island.stretch_release_at = None;
                    tx.animated();
                    changed = true;
                }
            }
        }
        if let Some(until) = self.island.collapse_at {
            if dock_held {
                self.island.collapse_at = None;
            } else if now < until {
                tx.wake_at(until)
            } else {
                self.island.collapse_at = None;
                self.island.expanded = false;
                self.reset_volume_bar();
                // Dismiss feedback already handled inside the expanded dock so
                // collapsing back to the mini island never replays a stale pill.
                if matches!(
                    self.toast,
                    Some((
                        Feedback::Speed(_)
                            | Feedback::Playing
                            | Feedback::Paused
                            | Feedback::Volume,
                        _
                    ))
                ) {
                    self.toast = None;
                }
                if self.controls.visible() {
                    self.position_captions();
                }
                tx.animated();
                changed = true;
            }
        }
        if let Controls::Shown { hide_at } = self.controls
            && self.media.playing()
            && !self.showing_home()
            && !self.is_audio_island()
        {
            if controls_held {
                self.controls = Controls::shown(now, self.settings.delay_ms);
            } else if now >= hide_at {
                self.hide(tx);
                changed = true;
            } else {
                tx.wake_at(hide_at)
            }
        } else if let Controls::Leaving {
            restore_captions_at,
        } = self.controls
        {
            if now >= restore_captions_at {
                self.controls = Controls::Hidden;
                self.send(ktp_core::Command::SubtitlePosition(96));
            } else {
                tx.wake_at(restore_captions_at);
            }
        }
        changed
    }

    pub fn clear_settings_search(&mut self) {
        self.settings_ui.clear_search();
    }

    pub fn escape_settings(&mut self, tx: &mut Tx) {
        if self.updater.expanded {
            self.updater.expanded = false;
            tx.animated();
            return;
        }
        if self.playlist_modal.is_some() {
            self.close_playlist_modal(tx);
            return;
        }
        if self.settings_ui.handle_escape() {
            self.hover.clear();
            tx.animated();
        } else {
            self.appearance(false, tx);
        }
    }

    pub fn settings_key(&mut self, event: &rune::KeyEvent, tx: &mut Tx) -> bool {
        use rune::Key;
        if self.updater.expanded || self.playlist_modal.is_some() {
            return false;
        }
        match event.key {
            Key::Command('f') => tx.focus_when_shown("settings-search", true),
            Key::Command(ch) if ch.is_ascii_digit() => {
                if let Some(tab) = crate::ui::settings_tab_by_shortcut(ch, self.settings.experimental_mode) {
                    self.settings_ui.select_tab(tab);
                    self.hover.clear();
                    tx.animated();
                } else {
                    return false;
                }
            }
            Key::Escape => self.escape_settings(tx),
            Key::Function(1) => {
                self.settings_ui.select_tab(crate::SettingsTab::Help);
                self.hover.clear();
                tx.animated();
            }
            Key::Function(2) | Key::Command('w') => self.appearance(false, tx),
            _ => return false,
        }
        true
    }

    pub fn appearance(&mut self, show: bool, tx: &mut Tx) {
        if show && self.pip {
            self.exit_pip(tx);
        }
        self.panel = None;
        self.source_menu = false;
        self.playlist_modal = None;
        self.playlist_picker = false;
        self.hover.clear();
        tx.blur();
        if show {
            self.settings_ui.open_modal(None);
            self.clear_collapse_timer();
            self.reset_volume_bar();
            self.seek_hover = None;
        } else {
            self.settings_ui.close_modal();
            if self.media.loaded() {
                self.reveal(tx);
            }
        }
        tx.animated();
    }

    pub fn open_settings(&mut self, tab: crate::SettingsTab, tx: &mut Tx) {
        if self.settings_ui.toggle_tab(tab) {
            self.appearance(true, tx);
        } else {
            self.appearance(false, tx);
        }
    }

    pub fn apply_settings(&mut self, next: crate::settings::Settings, tx: &mut Tx) {
        if self.settings.scheme != next.scheme {
            tx.set_color_scheme(next.scheme);
        }
        if self.settings.glass != next.glass {
            tx.set_window_backdrop(next.backdrop());
        }
        let stop_bg = !next.background_playback && self.has_background_playback();
        self.settings = next;
        if stop_bg {
            self.stop_background(tx);
        }
        self.sync_sampling();
        self.sync_equalizer();
        self.sync_audio_overlay();
        if let Err(e) = next.save() {
            self.feedback(Feedback::Message(format!("设置未保存 · {e}")), 3., tx);
        }
    }
}
