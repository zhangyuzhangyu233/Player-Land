use crate::{Feedback, Panel, Player, icons::*};
use ktp_core::Command;
mod appearance;
pub(crate) use appearance::{SettingsUiState, tab_by_shortcut as settings_tab_by_shortcut};
mod bg_island;
mod context_menu;
pub(crate) use context_menu::{ContextMenuKind, ContextMenuState};
pub(crate) mod desktop_backdrop;
mod equalizer;
mod glass_compositor;
pub(crate) use glass_compositor::LiquidGlassCompositor;
mod home;
mod motion_icons;
mod light;
pub(crate) use light::MusicLight;
mod music;
mod music_island;
pub(crate) use music::LyricView;
mod omni_search;
pub(crate) use omni_search::{OmniCatalog, SearchScope};
mod pip;
mod sidebar;
mod tokens;
#[cfg(test)]
pub(crate) use sidebar::SidebarMode;
pub(crate) use sidebar::{
    COMPACT_OVERLAY_MAX_W as SIDEBAR_COMPACT_MAX_W, SidebarSource, SidebarState, SidebarTab,
    right_edge as sidebar_right_edge,
};

pub(crate) fn sidebar_stage_inset(s: &Player, w: f32) -> f32 {
    sidebar::right_stage_inset(s, w, false)
}
mod update_island;
mod voice_wave;
pub(crate) use voice_wave::VoiceWave;
use crate::{
    island::HoverGroup,
    palette::{self, Palette},
    settings::Accent,
};
pub(crate) use music_island::{
    AUDIO_OVERLAY_H, AUDIO_OVERLAY_W, AudioIslandSnapshot, AudioOverlayState, DockAnchor,
    overlay_poll as audio_overlay_poll, overlay_view as audio_overlay_view,
};
#[cfg(test)]
pub(crate) use music_island::{AnchorX, AnchorY, resolve_anchor_and_frame};
pub(crate) use transport::{FILE_RISE, PILL_MAX_WIDTH, dock_top, width as island_width};

/// Compile the element shaders off-thread after the first frame.
pub(crate) fn prewarm_shader_specs() -> [rune::ShaderSpec; 4] {
    [
        home::shore_shader_spec(),
        light::flow_shader_spec(),
        transport::vol_flow_shader_spec(),
        voice_wave::shader_spec(),
    ]
}

#[derive(Clone, Copy)]
struct Theme {
    accent: Color,
    wash: Color,
    secondary: Color,
    fg: Color,
    base: Color,
    glass: bool,
    high_contrast: bool,
    motion: bool,
    light: bool,
    scale: f32,
}
impl Theme {
    fn new(s: &Player, cx: &mut Cx<Player>) -> Self {
        let light = !s.settings.scheme.is_dark(cx.system_dark());
        let motion = s.settings.motion && !cx.system_reduced_motion();
        cx.reduced_motion(!motion);
        // Apple HIG Accessibility: automatically respect OS Reduce Transparency & Increase Contrast.
        let glass = s.settings.glass && !cx.system_reduced_transparency();
        let high_contrast = cx.system_increased_contrast();
        let p = match s.settings.accent {
            Accent::Video => s.adaptive.at(s.now, motion),
            Accent::Mint => Palette::default(),
            Accent::System => Palette::flat(cx.accent()),
            Accent::Custom => Palette::flat(Color::srgb(s.settings.custom)),
        };
        Theme {
            accent: palette::legible(p.accent, false),
            wash: p.wash,
            secondary: palette::legible(p.secondary, false),
            glass,
            high_contrast,
            motion,
            light,
            scale: s.settings.text_scale.factor(),
            fg: if light { ink() } else { white() },
            base: Color::srgb(if light { 0xfaf9f5 } else { 0x1e1d1b }),
        }
    }

    fn highlight(self) -> Color {
        palette::legible(self.accent, self.light)
    }

    fn font_px(self, base: f32) -> f32 {
        (base * self.scale * 2.).round() * 0.5
    }

    fn line_px(self, base: f32) -> f32 {
        (base * self.scale).round()
    }

    /// 16pt / lh 22 — dialog titles, topbar section title, empty-state heading.
    fn ty_heading(self) -> TextStyle {
        TextStyle::new(self.font_px(16.), 500.).lh(self.line_px(22.))
    }

    /// 14pt / lh 20 — primary interactive text (list titles, setting titles, tabs, flyout rows).
    fn ty_body(self) -> TextStyle {
        TextStyle::new(self.font_px(14.), 450.).lh(self.line_px(20.))
    }

    /// 14pt / lh 20 regular — plain prose & inputs.
    fn ty_body_regular(self) -> TextStyle {
        TextStyle::new(self.font_px(14.), 400.).lh(self.line_px(20.))
    }

    /// 14pt / lh 20 tabular numeral — primary live readouts.
    fn ty_body_num(self) -> TextStyle {
        tnum(self.font_px(14.), 550.).lh(self.line_px(20.))
    }

    /// 12pt / lh 17 — descriptions, footer actions, secondary labels & search fields.
    fn ty_sub(self) -> TextStyle {
        TextStyle::new(self.font_px(12.), 400.).lh(self.line_px(17.))
    }

    /// 12pt / lh 17 medium — segmented options, secondary buttons, island text.
    fn ty_sub_strong(self) -> TextStyle {
        TextStyle::new(self.font_px(12.), 450.).lh(self.line_px(17.))
    }

    /// 12pt / lh 17 tabular numeral — clocks, speeds, active values.
    fn ty_sub_num(self) -> TextStyle {
        tnum(self.font_px(12.), 550.).lh(self.line_px(17.))
    }

    /// 12pt / lh 17 regular tabular numeral — total durations & metadata.
    fn ty_sub_num_regular(self) -> TextStyle {
        tnum(self.font_px(12.), 400.).lh(self.line_px(17.))
    }

    /// 11pt / lh 15 — micro captions, search sub-labels.
    fn ty_caption(self) -> TextStyle {
        TextStyle::new(self.font_px(11.), 400.).lh(self.line_px(15.))
    }

    /// 11pt / lh 15 tabular numeral — keycaps, PiP clocks, badges, RGB channels.
    fn ty_caption_num(self) -> TextStyle {
        tnum(self.font_px(11.), 450.).lh(self.line_px(15.))
    }

    /// Gently damped layout multiplier so rows & cards breathe proportionally across scales.
    fn layout_scale(self) -> f32 {
        self.scale.clamp(0.94, 1.18)
    }

    /// Gently capped scale for floating video overlays (Dynamic Island & PiP).
    fn compact_scale(self) -> Self {
        Self {
            scale: self.scale.clamp(0.92, 1.12),
            ..self
        }
    }
}
mod transport;
use rune::{
    Align, Color, Cursor, Curve, Cx, Easing, El, ScrollSpec, Spring, SurfaceFit, TextStyle,
    Transition, Tx, col, el, icon, row, text,
};
use transport::dock;

fn tint() -> Color {
    palette::mint()
}
fn white() -> Color {
    Color::srgb(0xf3f1ec)
}
fn ink() -> Color {
    Color::srgb(0x1f1e1d)
}

fn tnum(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight).features("'tnum' 1")
}

fn styled_text(value: impl Into<String>, style: TextStyle) -> El {
    text(value.into()).font(style).color(white())
}

// Share the decoder queue between Home and the playback sidebar. Rune reports
// visibility after clipping, so rows outside the scroll viewport cost no decode.
fn request_visible_cover(node: El, key: crate::covers::CoverKey) -> El {
    node.on_visible(move |s: &mut Player, visible, tx| {
        s.covers.visible(&key, visible);
        tx.request_poll();
    })
}

fn clock(t: f64) -> String {
    let n = t.max(0.) as u64;
    if n < 3600 {
        format!("{:02}:{:02}", n / 60, n % 60)
    } else {
        format!("{}:{:02}:{:02}", n / 3600, n / 60 % 60, n % 60)
    }
}

fn speed(v: f64) -> String {
    if v.fract() == 0. {
        format!("{v:.1}×")
    } else {
        format!("{v}×")
    }
}

fn overlay_scrim(key: &'static str, w: f32, h: f32, theme: Theme, enter: f32, exit: f32) -> El {
    let scrim = el().key(key).absolute(0., 0.).size(w, h);
    if theme.motion {
        scrim.transition(Transition::opacity()).transition_motion(
            Curve::tween(enter, Easing::EASE_OUT),
            Curve::tween(exit, Easing::EASE_IN_OUT),
        )
    } else {
        scrim.transition(Transition::none())
    }
}

fn floating(surface: El, distance: f32) -> El {
    surface
        .transition(Transition::offset(0., distance).combined(Transition::opacity()))
        .transition_motion(
            Curve::tween_proportional(0.22, Easing::ENTER),
            Curve::tween_proportional(crate::FADE_OUT, Easing::EASE_IN_OUT),
        )
}

/// Unified native-style zoom-down entrance (`scale > 1.0 -> 1.0`) for Settings and playback popups.
fn zoom_popup(surface: El, scale: f32, theme: Theme) -> El {
    if theme.motion {
        surface
            .transition(Transition::scale(scale).combined(Transition::opacity()))
            .transition_motion(
                Curve::Spring(Spring::new(0.42, 0.0)),
                Curve::tween(0.18, Easing::EASE_IN_OUT),
            )
    } else {
        surface.transition(Transition::none()).mount_whole()
    }
}

fn button(
    key: &'static str,
    title: &str,
    content: El,
    f: impl Fn(&mut Player, &mut Tx) + 'static,
) -> El {
    el().key(key)
        .label(title)
        .role("button")
        .help(title)
        .focusable(true)
        .focus_ring(2., 2., tint())
        .size(40., 40.)
        .center()
        .radius(11.)
        .continuous_corners()
        .cursor(Cursor::Pointer)
        .hover(white().alpha(0.115))
        .press(white().alpha(0.18))
        .press_scale(0.93)
        .press_motion(
            Curve::tween(0.07, Easing::EASE_OUT),
            Curve::tween(0.18, Easing::ENTER),
        )
        .on_press(move |s: &mut Player, tx: &mut Tx| {
            if s.media.loaded() {
                s.reveal(tx);
            }
            f(s, tx);
        })
        .child(content)
}

fn sliding_plate(key: &'static str, rect: [f32; 4], radius: f32, fill: Color, theme: Theme) -> El {
    let plate = el()
        .key(key)
        .absolute(rect[0], rect[1])
        .size(rect[2], rect[3])
        .radius(radius)
        .continuous_corners()
        .fill(fill);
    if theme.motion {
        plate
            .lead(Spring::new(0.18, 0.22), Spring::new(0.33, 0.10))
            .motion_intent(rune::MotionIntent::OVERSHOOT)
            .motion_blur(
                rune::MotionBlur::auto()
                    .with_shutter_angle(105.0)
                    .with_smooth_shutter(true)
                    .with_max_radius(8.0),
            )
            .transition(Transition::opacity())
            .transition_motion(
                Curve::tween(0.10, Easing::EASE_OUT),
                Curve::tween(0.14, Easing::EASE_OUT),
            )
    } else {
        plate.transition(Transition::none())
    }
}

enum Header {
    Home { has_bg_playback: bool },
    Player { chapters_open: bool },
}

fn header(
    kind: Header,
    audio_mode: bool,
    minimize_to_mini: bool,
    w: f32,
    maximized: bool,
    full: bool,
    theme: Theme,
) -> El {
    let fg = if matches!(kind, Header::Player { .. }) {
        white()
    } else {
        theme.fg
    };
    let small = w < 610.;
    let side = if small { 12. } else { 22. };
    let win = if small { 36. } else { 46. };
    let mut left = row().gap(8.).center_y();
    let mut buttons = row().center_y();
    if let Header::Home { has_bg_playback } = kind {
        if has_bg_playback {
            let pip = button(
                "pip",
                if audio_mode {
                    "灵动音乐岛  P"
                } else {
                    "画中画  P"
                },
                icon(if audio_mode { &MARK } else { &PIP }, 19.).color(fg),
                Player::toggle_mini,
            )
            .transition(Transition::none())
            .size(40., 36.)
            .radius(10.)
            .hover(fg.alpha(0.10))
            .press(fg.alpha(0.16));
            buttons = buttons.child(pip);
        }
        let settings = button(
            "settings",
            "设置  F2",
            icon(&SETTINGS, 19.).color(fg),
            |s, tx| s.appearance(true, tx),
        )
        .transition(Transition::none())
        .size(40., 36.)
        .radius(10.)
        .hover(fg.alpha(0.10))
        .press(fg.alpha(0.16));
        buttons = buttons
            .child(settings)
            .child(
                el().size(1., 15.)
                    .mx(10.)
                    .fill(fg.alpha(0.16))
                    .transition(Transition::none()),
            );
    } else {
        let chapters_open = matches!(kind, Header::Player { chapters_open: true });
        left = left
            .child(button(
                "home",
                "返回首页  Ctrl+W",
                icon(&RETURN, 20.).color(fg),
                Player::home,
            ))
            .child(
                button(
                    "chapters",
                    "播放队列与章节",
                    icon(&QUEUE, 20.).color(if chapters_open { theme.accent } else { fg }),
                    |s, tx| {
                        s.toggle_sidebar_pinned(tx);
                    },
                )
                .fill(if chapters_open {
                    theme.accent.alpha(0.16)
                } else {
                    Color::TRANSPARENT
                }),
            );
        let pip = button(
            "pip",
            if audio_mode {
                "灵动音乐岛  P"
            } else {
                "画中画  P"
            },
            icon(if audio_mode { &MARK } else { &PIP }, 19.).color(fg),
            Player::toggle_mini,
        )
        .hover(fg.alpha(0.11));
        let settings = button(
            "settings",
            "设置  F2",
            icon(&SETTINGS, 20.).color(fg),
            |s, tx| s.appearance(true, tx),
        )
        .hover(fg.alpha(0.11));
        buttons = buttons.child(pip).child(settings).child(
            el().size(1., 15.)
                .mx(if small { 5. } else { 10. })
                .fill(fg.alpha(0.24)),
        );
    }
    if !full {
        let route_min = (matches!(kind, Header::Player { .. })
            || matches!(kind, Header::Home { has_bg_playback: true }))
            && minimize_to_mini;
        buttons = buttons
            .child(
                button(
                    "min",
                    if route_min {
                        if audio_mode {
                            "最小化到灵动音乐岛"
                        } else {
                            "最小化到画中画"
                        }
                    } else {
                        "最小化"
                    },
                    icon(&MIN, 15.).color(fg),
                    move |s, tx| {
                        if route_min {
                            s.enter_mini(tx);
                        } else {
                            tx.minimize();
                        }
                    },
                )
                .w(win)
                .hover(fg.alpha(0.11)),
            )
            .child(
                button(
                    "max",
                    if maximized { "还原" } else { "最大化" },
                    icon(if maximized { &RESTORE } else { &MAX }, 15.).color(fg),
                    |_, tx| tx.toggle_maximized(),
                )
                .w(win)
                .hover(fg.alpha(0.11)),
            )
            .child(
                button("close", "关闭", icon(&CLOSE, 15.).color(fg), |_, tx| {
                    tx.close_window()
                })
                .w(win)
                .hover(Color::srgb(0xc42b32)),
            );
    }
    let bar = row()
        .key("titlebar")
        .size(w, 54.)
        .absolute(0., 0.)
        .center_y()
        .justify_between()
        .window_drag()
        .pl(side)
        .pr(4.)
        .child(left.transition(Transition::none()))
        .child(buttons.transition(Transition::none()));
    if matches!(kind, Header::Player { .. }) {
        bar
    } else {
        bar.transition(Transition::none()).mount_whole()
    }
}

fn option_row(
    accent: Color,
    row_h: f32,
    key: String,
    a11y_title: String,
    content: El,
    selected: bool,
    opt_idx: usize,
    f: impl Fn(&mut Player, &mut Tx) + 'static,
) -> El {
    let mut opt = row()
        .key(key)
        .role("button")
        .label(a11y_title)
        .focusable(true)
        .w_full()
        .h(row_h)
        .focus_ring(1.5, 0., accent)
        .center_y()
        .px(11.)
        .gap(8.)
        .justify_between()
        .radius(9.)
        .cursor(Cursor::Pointer)
        .press_scale(0.985)
        .hover(Color::TRANSPARENT)
        .press(white().alpha(0.16))
        .on_hover_change(move |s: &mut Player, over, tx| {
            if over {
                s.hover.enter(HoverGroup::Flyout, opt_idx, tx);
            }
        })
        .on_press(move |s: &mut Player, tx: &mut Tx| {
            s.panel = None;
            s.hover.clear();
            s.reveal(tx);
            f(s, tx)
        })
        .child(content);
    if selected {
        opt = opt
            .fill(accent.alpha(0.1))
            .child(icon(&CHECK, 17.).color(accent))
    }
    opt
}

fn option(
    theme: Theme,
    row_h: f32,
    max_w: f32,
    key: String,
    title: String,
    selected: bool,
    opt_idx: usize,
    f: impl Fn(&mut Player, &mut Tx) + 'static,
) -> El {
    let fg = if selected { theme.accent } else { white() };
    let content = styled_text(
        title.clone(),
        theme.compact_scale().ty_body().features("'tnum' 1"),
    )
    .max_w(max_w)
    .truncate_fade()
    .color(fg);
    option_row(theme.accent, row_h, key, title, content, selected, opt_idx, f)
}

fn section(title: &str, h: f32, theme: Theme) -> El {
    row()
        .w_full()
        .h(h)
        .px(10.)
        .center_y()
        .child(styled_text(title, theme.compact_scale().ty_sub_strong()).color(white().alpha(0.68)))
}

fn above_dock(s: &Player, theme: Theme, w: f32, x: f32, y: f32, full: bool) -> Option<El> {
    let ct = theme.compact_scale();
    let ls = ct.layout_scale();
    let sec_h = (28. * ls).round();
    let opt_h = (35. * ls).round();
    let panel_w = (228. * ls.max(1.)).round().min(w - 16.);
    let inner_w = panel_w - 12.;
    let label_max_w = (inner_w - 42.).max(110.);
    let mut items = vec![];
    let mut option_ys = vec![];
    let mut cursor_y = 0.0_f32;
    let push_section = |items: &mut Vec<El>, cursor_y: &mut f32, title: &str| {
        items.push(section(title, sec_h, ct));
        *cursor_y += sec_h;
    };
    let push_opt = |items: &mut Vec<El>, option_ys: &mut Vec<f32>, cursor_y: &mut f32, el: El| {
        option_ys.push(*cursor_y);
        items.push(el);
        *cursor_y += opt_h;
    };
    match s.panel {
        Some(Panel::Speed) => {
            push_section(&mut items, &mut cursor_y, "播放速度");
            for rate in [0.5, 0.75, 1., 1.25, 1.5, 2.] {
                let idx = option_ys.len();
                let item = option(
                    ct,
                    opt_h,
                    label_max_w,
                    format!("speed-{rate}"),
                    speed(rate),
                    s.media.speed == rate,
                    idx,
                    move |s, tx| s.set_speed(rate, tx),
                );
                push_opt(&mut items, &mut option_ys, &mut cursor_y, item);
            }
        }
        Some(Panel::Chapters) => {
            // While the left playlist sidebar is open, suppress the resting title capsule above
            // the dock and show ONLY transient live feedback for play order, jump, and speed.
            if !s.island.expanded
                || s.scrub.is_some()
                || !matches!(
                    s.toast,
                    Some((
                        Feedback::Order(_) | Feedback::Jump(_) | Feedback::Speed(_),
                        _
                    ))
                )
            {
                return None;
            }
            return Some(transport::file_capsule(s, theme, w, x, y, full));
        }
        Some(Panel::Tracks) => {
            push_section(&mut items, &mut cursor_y, "字幕");
            let idx = option_ys.len();
            let off = option(
                ct,
                opt_h,
                label_max_w,
                "off".into(),
                "关闭字幕".into(),
                s.media.sid.is_none(),
                idx,
                |s, _| s.send(Command::SelectSubtitle(None)),
            );
            push_opt(&mut items, &mut option_ys, &mut cursor_y, off);
            for audio in [false, true] {
                if audio {
                    if !s.media.tracks.iter().any(|t| t.audio) {
                        continue;
                    }
                    push_section(&mut items, &mut cursor_y, "音轨");
                }
                let key = if audio { "aid" } else { "sid" };
                for tr in s.media.tracks.iter().filter(|t| t.audio == audio) {
                    let active = if audio {
                        Some(tr.id) == s.media.aid
                    } else {
                        Some(tr.id) == s.media.sid
                    };
                    let id = tr.id;
                    let idx = option_ys.len();
                    let item = option(
                        ct,
                        opt_h,
                        label_max_w,
                        format!("{key}-{id}"),
                        tr.title.clone(),
                        active,
                        idx,
                        move |s, _| {
                            s.send(if audio {
                                Command::SelectAudio(id)
                            } else {
                                Command::SelectSubtitle(Some(id))
                            })
                        },
                    );
                    push_opt(&mut items, &mut option_ys, &mut cursor_y, item);
                }
                if !audio {
                    let idx = option_ys.len();
                    let ext = option(
                        ct,
                        opt_h,
                        label_max_w,
                        "external".into(),
                        "加载外挂字幕…".into(),
                        false,
                        idx,
                        |s, tx| s.browse(true, tx),
                    );
                    push_opt(&mut items, &mut option_ys, &mut cursor_y, ext);
                }
            }
        }
        Some(Panel::Equalizer) => {
            if !s.island.expanded {
                return None;
            }
            return Some(equalizer::flyout(s, theme, w, x, y));
        }
        // The file capsule morphs smoothly upward into an info window above the dock.
        Some(Panel::Info) => {
            if !s.island.expanded {
                return None;
            }
            return Some(transport::file_capsule(s, theme, w, x, y, full));
        }
        None => {
            if !s.island.expanded || s.scrub.is_some() {
                return None;
            }
            if s.sidebar_open() {
                // EdgePeek (or sidebar open with panel=None): suppress the resting title capsule
                // and allow ONLY play order, jump, and speed live feedback pills above the dock.
                if !matches!(
                    s.toast,
                    Some((
                        Feedback::Order(_) | Feedback::Jump(_) | Feedback::Speed(_),
                        _
                    ))
                ) {
                    return None;
                }
                return Some(transport::file_capsule(s, theme, w, x, y, full));
            }
            if s.seek_hover.is_some() && !transport::has_expanded_live_activity(s, w) {
                return None;
            }
            return Some(transport::file_capsule(s, theme, w, x, y, full));
        }
    }
    let h = (cursor_y + 12.).min(y - 22.);
    let pos = (x + w - panel_w, y - h - 9.);
    let mut content = el()
        .size(inner_w, cursor_y)
        .on_hover_change(|s: &mut Player, over, tx| {
            if !over {
                s.hover.leave_group(HoverGroup::Flyout, tx);
            }
        });
    if let Some(opt_y) = s
        .hover
        .index(HoverGroup::Flyout)
        .and_then(|i| option_ys.get(i).copied())
    {
        content = content.child(sliding_plate(
            "flyout-hover",
            [0., opt_y, inner_w, opt_h],
            10.,
            white().alpha(0.11),
            theme,
        ));
    }
    content = content.child(col().key("flyout-items").w_full().children(items));
    // Apple HIG Materials: Speed / Tracks / Queue flyouts use Regular Liquid Glass with
    // exact concentric corner radii (`outer 16pt - pad 6pt = 10pt` inner hover capsule).
    let menu = transport::glass_surface(el(), theme)
        .key("flyout")
        .size(panel_w, h)
        .absolute(pos.0, pos.1)
        .radius(16.)
        .continuous_corners()
        .on_press(|_: &mut Player| {})
        .child(
            col()
                .absolute(6., 6.)
                .size(panel_w - 12., (h - 12.).max(0.))
                .scroll(ScrollSpec::default())
                .scroll_edge_fade(14.)
                .child(content),
        );
    let menu = transport::liquid_glass_on(menu, 16., transport::GlassMode::Regular, theme, None);
    Some(zoom_popup(menu, 1.045, theme))
}

pub fn view(s: &Player, cx: &mut Cx<Player>) -> El {
    cx.press_on_return();
    cx.keyboard_focus_only();
    let (w, h) = cx.window_size();
    let full = cx.is_full_screen();
    let theme = Theme::new(s, cx);
    let energize = if s.scrub.is_some() || s.adjusting_volume {
        1.0
    } else if s.panel.is_some() || s.island.expanded {
        0.25
    } else {
        0.0
    };
    glass_compositor::publish_interaction(s.pointer.map(|(x, y)| [x, y]), energize);
    glass_compositor::publish_tuning(s.settings.glass_tuning);
    let bg = if !s.showing_home() {
        Color::BLACK
    } else if cx.window_backdrop().is_active() && theme.glass {
        theme.base.alpha(0.80)
    } else {
        theme.base
    };
    let maximized = cx.is_maximized();
    let mut root = el()
        .key("window")
        .size(w, h)
        .fill(bg)
        .on_layout_tx(move |s: &mut Player, [_, _, width, height], tx| {
            s.observe_window_size(width, height, maximized, full, tx);
            tx.live_only();
        })
        .hover_motion_within(
            Curve::tween(0.12, Easing::EASE_OUT),
            Curve::tween(0.18, Easing::EASE_OUT),
        )
        .on_drop_hover(|s: &mut Player, over, _| {
            s.dragging = over && !s.settings_ui.is_open();
        })
        .on_drop_files(|s: &mut Player, paths, tx| {
            if !s.settings_ui.is_open() && !s.is_audio_island()
                && let Some(file) = paths.first()
            {
                s.open(file.clone(), tx)
            }
        });
    if s.showing_home() {
        if s.settings.motion
            && let Some(frame) = &s.return_frame
            && frame.opacity(s.now) > 0.
        {
            root = root.child(
                el().key("return-frame")
                    .absolute(0., 0.)
                    .size(w, h)
                    .fill(Color::BLACK)
                    .native_surface(&frame.picture, SurfaceFit::Fit)
                    .transition(Transition::none())
                    .opacity(frame.opacity(s.now)),
            );
        }
        root = root
            .child(home::view(s, w, h, theme))
            .child(header(
                Header::Home {
                    has_bg_playback: s.has_background_playback(),
                },
                s.is_audio_media(),
                s.settings.minimize_to_mini,
                w,
                cx.is_maximized(),
                full,
                theme,
            ));
        if s.has_background_playback() {
            root = root.child(bg_island::view(s, w, h, theme));
        }
    } else if s.is_audio_island() {
        root = root
            .fill(Color::TRANSPARENT)
            .on_window_focus(|s: &mut Player, focused, tx| {
                if !focused {
                    music_island::dismiss_search_on_blur(s, tx);
                }
            })
            .child(music_island::view(s, w, h, theme));
    } else {
        if !s.settings_ui.is_open() && !s.playlist_picker && !s.omni_overlay {
            root = root
                .on_pointer_move_local(Player::pointer_move)
                .on_wheel(Player::wheel);
        }
        let audio = s.is_audio_media() && !s.pip;
        let mut screen = el()
            .key("screen")
            .size(w, h)
            .absolute(0., 0.)
            .transition(Transition::none())
            .on_layout_tx(|s: &mut Player, [_, _, width, height], tx| {
                if let Some(video) = &s.video {
                    video.resize(width * tx.scale(), height * tx.scale());
                }
                if s.viewport != Some((width, height)) {
                    s.viewport = Some((width, height));
                    if s.controls.visible() {
                        s.position_captions();
                    }
                }
                tx.live_only();
            })
            .cursor(
                if s.controls.visible()
                    || s.settings_ui.is_open()
                    || s.playlist_picker
                    || s.omni_overlay
                {
                    Cursor::Default
                } else {
                    Cursor::Hidden
                },
            );
        screen = if audio {
            screen.child(music::view(s, w, h, theme))
        } else {
            screen.native_surface(&s.surface, SurfaceFit::Fit)
        };
        screen = if s.pip {
            // In PiP, drag anywhere on the video to move the floating window, single-click to
            // toggle the PiP Dynamic Island, double-click to return, or right-click for PiP menu.
            screen
                .on_secondary_press(|s: &mut Player, p, tx| {
                    s.open_context_menu(p.x, p.y, ContextMenuKind::Pip, tx);
                })
                .on_drag(|s: &mut Player, d: &mut rune::Drag, tx| match d.phase {
                    rune::Phase::Down => {
                        d.data = 0.;
                        if d.clicks >= 2 {
                            d.data = 1.;
                            s.exit_pip(tx);
                        }
                    }
                    rune::Phase::Move => {
                        if d.data == 0. && d.dx.hypot(d.dy) >= 4. {
                            d.data = 1.;
                            tx.drag_window();
                        }
                    }
                    rune::Phase::Up => {
                        if !d.cancelled() && d.data == 0. && d.clicks == 1 {
                            s.screen_press(tx);
                        }
                    }
                })
        } else {
            screen
                .on_background_press(Player::screen_press)
                .on_secondary_press(|s: &mut Player, p, tx| {
                    if s.media.loaded() {
                        s.reveal(tx);
                        s.open_context_menu(p.x, p.y, ContextMenuKind::Stage, tx);
                    }
                })
                .on_double_press(|s: &mut Player, tx: &mut Tx| {
                    s.reveal(tx);
                    tx.toggle_full_screen();
                })
        };
        root = root.child(screen);
        if s.pip {
            root = root.child(pip::view(s, w, h, theme));
        } else if !s.settings_ui.is_open() && !s.omni_overlay && !s.playlist_picker {
            let switching_track =
                s.switching_media || matches!(s.toast, Some((Feedback::Track { .. }, _)));
            if s.sidebar_open() && (s.media.loaded() || switching_track) && sidebar::is_compact_overlay(w) {
                root = root.child(sidebar::compact_scrim(w, h, theme));
            }
            if s.controls.visible() && !full && !s.island.quiet_chrome {
                root = root
                    .child(
                        el().key("shade")
                            .size(w, h.min(112.))
                            .absolute(0., 0.)
                            .transition_motion(
                                Curve::tween(0.2, Easing::ENTER),
                                Curve::ease_in_out(crate::FADE_OUT),
                            )
                            .gradient(Color::srgb(0x030609).alpha(0.69), Color::TRANSPARENT),
                    )
                    .child(floating(
                        header(
                            Header::Player {
                                chapters_open: s.sidebar_open(),
                            },
                            s.is_audio_media(),
                            s.settings.minimize_to_mini,
                            w,
                            cx.is_maximized(),
                            full,
                            theme,
                        ),
                        -9.,
                    ));
            }
            let dock_visible = (s.controls.visible() || audio) && !sidebar::hides_dock(s, w, h);
            if (s.media.loaded() || switching_track) && dock_visible {
                let stage_x = sidebar::right_stage_inset(s, w, full);
                let stage_w = (w - stage_x).max(0.);
                let width = if stage_x > 0. {
                    transport::width(stage_w).max(344.0_f32.min((w - 24.).max(200.)))
                } else {
                    transport::width(w)
                };
                let x = if stage_x > 0. {
                    if stage_w >= width + 12. {
                        stage_x + (stage_w - width) * 0.5
                    } else {
                        (w - width - 10.).max(10.)
                    }
                } else {
                    (w - width) * 0.5
                };
                let y = transport::dock_top_for_width(width, h);
                root = root.child(dock(s, width, x, y, full, theme));
                if s.controls.visible()
                    && let Some(overlay) = above_dock(s, theme, width, x, y, full)
                {
                    root = root.child(overlay);
                }
            } else if !s.media.loaded() {
                root = root.child(
                    el().key("loading")
                        .size(w, 48.)
                        .absolute(0., (h - 48.) / 2.)
                        .center()
                        .child(styled_text(if audio { "正在打开音频…" } else { "正在打开视频…" }, theme.ty_body())),
                );
            }
            if s.sidebar_open() && (s.media.loaded() || switching_track) {
                root = root.child(sidebar::view(s, w, h, full, theme));
            }
        }
    }

    // Rune retires a removed subtree as a unit. Keep the host mounted so
    // scrims and glass surfaces can enter and exit independently.
    if !s.pip && !s.is_audio_island() {
        let host = el()
            .key("overlay-host")
            .absolute(0., 0.)
            .size(w, h)
            .transition(Transition::none());
        root = root.child(if s.settings_ui.is_open() {
            appearance::dialog(host, s, w, h, theme)
        } else if !s.showing_home() && s.omni_overlay {
            home::omni_overlay_view(host, s, w, h, theme)
        } else if !s.showing_home() && s.playlist_picker {
            home::picker_overlay(host, s, w, h, theme)
        } else {
            host
        });
    }

    let allow_update_island = !s.pip
        && !s.is_audio_island()
        && !full
        && (s.showing_home()
            || s.controls.visible()
            || s.settings_ui.is_open()
            || s.updater.expanded);
    if allow_update_island
        && let Some((scrim, island)) = update_island::view(s, w, h, theme)
    {
        if let Some(scrim) = scrim {
            root = root.child(scrim);
        }
        root = root.child(island);
    }

    // Persistent host with `Transition::none()` prevents Rune from wrapping retiring
    // context menus in an isolated offscreen opacity layer that breaks live window backdrop.
    let ctx_host = el()
        .key("context-menu-host")
        .absolute(0., 0.)
        .size(w, h)
        .transition(Transition::none());
    root = root.child(context_menu::view(ctx_host, s, w, h, full, theme));

    if let Some((feedback, _)) = &s.toast
        && !matches!(feedback, Feedback::Message(msg) if s.showing_home()
            && s.home_drawer.is_none() && s.home_search.text.is_empty()
            && s.error.as_ref() == Some(msg))
    {
        root = root.child(feedback_view(feedback, w, h, !s.showing_home(), theme));
    }
    root
}

fn feedback_view(feedback: &Feedback, w: f32, h: f32, playing: bool, theme: Theme) -> El {
    let Feedback::Message(msg) = feedback else {
        return el();
    };
    let toast = el()
        .key("toast")
        .size(w, 42.)
        .absolute(0., (h * 0.155).max(56.))
        .center()
        .child(
            el().px(16.)
                .h(38.)
                .center()
                .fill(Color::srgb(0x141518).alpha(0.76))
                .radius(12.)
                .border(1., white().alpha(0.14))
                .shadow(5., 16., Color::BLACK.alpha(0.24))
                .child(
                    styled_text(msg, theme.compact_scale().ty_body())
                        .max_w(w - 52.)
                        .truncate_fade(),
                ),
        );
    if playing {
        zoom_popup(toast, 1.04, theme)
    } else {
        floating(toast, -6.)
    }
}

pub(crate) fn pip_subtitle_position(h: f32, _expanded: bool) -> u8 {
    // The PiP Dynamic Island stays a single-row 32–34pt height in both states,
    // so subtitles stay comfortably low and never bounce vertically on hover.
    (100. * (h - 54.) / h).clamp(62., 88.) as u8
}

pub(crate) fn subtitle_position(w: f32, h: f32, expanded: bool) -> u8 {
    // mpv's sub-pos is a percentage of the video output height. The dock's
    // height is in window points and takes a larger fraction in a small window.
    // When collapsed, only the 36pt mini capsule is visible, so keep subtitles
    // closer to their resting position instead of jumping above the full dock.
    if expanded {
        (100. * (dock_top(w, h) - FILE_RISE - 10.) / h).clamp(45., 88.) as u8
    } else {
        (100. * (transport::mini_top(w, h) - 10.) / h).clamp(55., 92.) as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Key, Runtime};

    // Check the actual paint stream. A glass child inside a fading parent can
    // have the right bounds and a valid backdrop but sample an empty layer.
    fn window_glass<S: 'static>(rt: &Runtime<S>, key: &str) -> Option<f32> {
        // Account for anchor rounding and per-edge snapping in device pixels.
        let edges = |[x, y, w, h]: [f32; 4]| [x, y, x + w, y + h];
        let rect = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))?
            .rect;
        let mut depth = 0;
        for instance in &rt.instances {
            match instance.kind() {
                Some(rune::render::Kind::Layer) => depth += 1,
                Some(rune::render::Kind::LayerEnd) => depth -= 1,
                _ => {}
            }
            if depth == 0
                && instance.effect_mark() == Some(glass_compositor::LIQUID_GLASS_MARK)
                && edges(instance.rect)
                    .iter()
                    .zip(edges(rect))
                    .all(|(px, pt)| (px - pt * rt.env.scale).abs() <= 1.)
            {
                return Some(instance.fill[3]);
            }
        }
        None
    }

    fn fixture(size: (f32, f32)) -> Runtime<Player> {
        let mut s = Player::new(None);
        s.media.phase = ktp_core::Phase::Playing;
        s.media.duration = 56.;
        s.media.time = 21.;
        s.media.file = Some(std::path::Path::new("video.mkv").into());
        s.media.tracks = vec![ktp_core::Track {
            id: 3,
            title: "中英双语".into(),
            audio: false,
        }]
        .into();
        window(s, size)
    }

    fn window(s: Player, size: (f32, f32)) -> Runtime<Player> {
        let mut rt = Runtime::with_text(
            s,
            view,
            size,
            Env {
                system_dark: true,
                scale: 1.25,
            },
            rune::text::TextSystem::new(crate::system_font::FONTS, crate::system_font::families()),
        );
        rt.on_key = Some(Player::key);
        rt.poll = Some(Player::poll);
        rt.set_tab_visits_controls(true);
        rt.frame(0.);
        rt
    }
    fn tap(rt: &mut Runtime<Player>, key: &str) {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.1);
    }

    #[test]
    fn home_has_one_open_action_and_no_video() {
        for size in [(992., 558.), (400., 280.)] {
            let mut rt = window(Player::new(None), size);
            assert!(rt.state.media.file.is_none() && rt.state.engine.is_none());
            for key in ["file-info", "screen", "dock", "open", "home", "loading", "shortcuts"] {
                assert!(rt.find(key).is_none(), "unexpected {key} on home");
            }
            assert!(rt.find("home-search-box").is_some());
            assert!(rt.find("home-action-dock").is_some());
            assert!(rt.find("tab-recent").is_some());
            assert!(rt.find("source-picker").is_some());
            assert!(rt.find("welcome-new-playlist").is_none());
            assert!(rt.find("pick-file").is_none());
            // Opening New Playlist (e.g. when pinned or triggered) also exposes "仅打开文件".
            rt.update(|s, tx| s.toggle_home_drawer(crate::HomeDrawer::NewPlaylist, tx));
            rt.frame(0.25);
            assert!(rt.find("drawer-pick-file").is_some());
            tap(&mut rt, "drawer-pick-file");
            assert!(rt.file_dialog().is_some());
            rt.resolve_file_dialog(None).unwrap();
            rt.frame(0.2);
            assert!(rt.state.media.file.is_none() && rt.file_dialog().is_none());
            rt.key(Key::Escape.into());
            rt.frame(0.2);
            // F1 opens the unified Liquid Glass Settings modal directly on the Help tab.
            rt.key(Key::Function(1).into());
            rt.frame(0.2);
            assert!(
                rt.state.settings_ui.is_open()
                    && rt.state.settings_ui.tab == crate::SettingsTab::Help
                    && rt.find("settings-dialog").is_some()
                    && window_glass(&rt, "settings-dialog").is_some()
                    && rt.find("settings-page").is_some()
                    && rt.find("settings-search").is_some()
                    && rt.find("key-guide").is_some()
            );
            rt.key(Key::Escape.into());
            rt.frame(0.3);
            assert!(!rt.state.settings_ui.is_open() && rt.find("key-guide").is_none());
            rt.key(Key::Command('o').into());
            rt.frame(0.4);
            assert!(rt.file_dialog().is_some());
        }
    }

    #[test]
    fn home_search_filters_the_visible_source_and_opens_the_original_item() {
        for size in [(992., 558.), (400., 280.)] {
            let mut s = Player::new(None);
            s.ready = true;
            let clip = std::path::Path::new("潮汐 · 第十二集.MKV");
            s.library.record_recent(clip, 10., 76.);
            s.library
                .record_recent(std::path::Path::new("Intro.mp4"), 2., 30.);
            let mut rt = window(s, size);
            rt.window_focus(true);
            // Open the Recent drawer via the right-side Recent icon button.
            tap(&mut rt, "tab-recent");
            rt.frame(0.3);
            let search = rt.find("home-search").unwrap();
            assert!(search.1 < rt.find("recent-0").unwrap().1);
            let frame = |key: &str| {
                rt.elements()
                    .iter()
                    .find(|e| e.key.as_deref() == Some(key))
                    .unwrap()
                    .rect
            };
            let [_, y, _, height] = frame("home-list");
            let [_, bottom_row, _, row_height] = frame("recent-1");
            assert!(bottom_row + row_height <= y + height);
            rt.key(Key::Command('f').into());
            rt.frame(0.1);
            rt.key(Key::Text("潮汐  .mkv".into()).into());
            rt.frame(0.3);
            assert!(rt.find("home-omni-results").is_some() && rt.find("omni-hit-0").is_some());
            assert!(rt.find("clear-recent").is_none());
            rt.key(Key::Text("zzzz-no-match".into()).into());
            rt.frame(0.1);
            assert!(rt.find("home-no-results").is_some());
            rt.key(Key::Enter.into());
            rt.frame(0.1);
            assert!(rt.state.media.file.is_none());
            rt.key(Key::Escape.into());
            rt.frame(0.1);
            assert!(rt.state.home_search.text.is_empty() && rt.find("recent-0").is_some());
            tap(&mut rt, "home-search");
            rt.key(Key::Text("十二".into()).into());
            rt.frame(0.1);
            rt.key(Key::Enter.into());
            rt.frame(0.2);
            assert_eq!(rt.state.media.file.as_deref(), Some(clip));
            assert_eq!(rt.state.queue.index, 1);
            assert_eq!(rt.state.queue.items.len(), 2);
            assert!(rt.state.home_search.text.is_empty());
        }
    }

    #[test]
    fn home_toolbar_fills_row_and_keeps_a_square_icon_and_folder_menu() {
        for size in [(400., 280.), (454., 550.), (992., 558.)] {
            let mut s = Player::new(None);
            s.library
                .record_recent(std::path::Path::new("Sample.mp4"), 4., 60.);
            let mut rt = window(s, size);
            let rect = |rt: &Runtime<Player>, key: &str| {
                rt.elements()
                    .iter()
                    .find(|e| e.key.as_deref() == Some(key))
                    .unwrap()
                    .rect
            };
            // Default Home search bar pins ONLY Recent and Playlist inside `home-action-dock`;
            // New Playlist and Open File are opt-in in Settings ("四大金刚").
            let default_pinned = rt.state.settings.home_pinned_actions;
            assert!(
                default_pinned.recent
                    && default_pinned.playlist
                    && !default_pinned.new_playlist
                    && !default_pinned.open_file
            );
            assert!(rt.find("home-action-dock").is_some());
            assert!(rt.find("tab-recent").is_some());
            assert!(rt.find("source-picker").is_some());
            assert!(rt.find("welcome-new-playlist").is_none());
            assert!(rt.find("pick-file").is_none());

            // Unpinning all 4 icons yields a 100% pure Home search capsule with no action dock.
            rt.update(|s, tx| {
                s.settings.home_pinned_actions = crate::settings::HomePinnedActions::NONE;
                tx.animated();
            });
            rt.frame(0.2);
            assert!(rt.find("home-action-dock").is_none());

            // Pinning all 4 icons puts all 4 square icons cleanly inside `home-search-box`.
            rt.update(|s, tx| {
                s.settings.home_pinned_actions = crate::settings::HomePinnedActions::ALL;
                tx.animated();
            });
            rt.frame(0.3);
            let [search_x, search_y, search_w, search_h] = rect(&rt, "home-search-box");
            let [dock_x, dock_y, dock_w, dock_h] = rect(&rt, "home-action-dock");
            let [input_x, _, input_w, _] = rect(&rt, "home-search");
            let recent_r = rect(&rt, "tab-recent");
            let playlist_r = rect(&rt, "source-picker");
            let new_r = rect(&rt, "welcome-new-playlist");
            let open_r = rect(&rt, "pick-file");
            assert!(open_r[0] > new_r[0] && open_r[0] + open_r[2] <= search_x + search_w + 0.5);
            assert_eq!(search_h, dock_h);
            assert!((search_y - dock_y).abs() < 0.5);
            assert!(
                dock_x >= search_x && dock_x + dock_w <= search_x + search_w + 0.5,
                "action icons must sit INSIDE the unified search capsule: box {search_x}..{}, dock {dock_x}..{}",
                search_x + search_w,
                dock_x + dock_w
            );
            assert!(
                input_x + input_w <= dock_x,
                "search input must not overlap integrated action icons: input ends at {}, dock starts at {dock_x}",
                input_x + input_w
            );
            for btn in [recent_r, playlist_r, new_r] {
                assert!((btn[2] - btn[3]).abs() < 0.5, "action icon must stay square: {btn:?}");
                assert!(
                    btn[0] >= search_x && btn[0] + btn[2] <= search_x + search_w + 0.5,
                    "icon {btn:?} must remain inside unified search box"
                );
            }
            assert!(recent_r[0] < playlist_r[0] && playlist_r[0] < new_r[0]);

            // Open the Playlist drawer and test the playlist switcher dropdown + new playlist modal.
            tap(&mut rt, "source-picker");
            rt.frame(0.3);
            assert!(rt.find("home-drawer-card").is_some());
            tap(&mut rt, "source-caret");
            rt.frame(0.4);
            assert!(rt.find("source-add-playlist").is_some());
            rt.key(Key::Escape.into());
            rt.frame(0.4);
            assert!(!rt.state.source_menu);
            tap(&mut rt, "source-caret");
            rt.frame(0.4);
            tap(&mut rt, "source-add-playlist");
            rt.frame(0.3);
            assert!(rt.find("playlist-modal").is_some());
            assert!(!rt.state.source_menu);
            rt.key(Key::Escape.into());
            rt.frame(0.3);
            assert!(rt.find("playlist-modal").is_none());
        }
    }

    #[test]
    fn home_background_press_returns_to_idle_in_one_click() {
        for size in [(992., 558.), (400., 280.)] {
            let mut rt = window(Player::new(None), size);
            let dismiss = |rt: &mut Runtime<Player>| {
                rt.pointer_down(4., size.1 * 0.5);
                rt.pointer_up(4., size.1 * 0.5);
                rt.frame(0.5);
                assert!(rt.state.home_search.text.is_empty());
                assert!(rt.state.home_drawer.is_none() && !rt.state.source_menu);
                assert!(rt.state.playlist_modal.is_none());
                assert!(rt.find("home-hero-header").is_some());
            };
            tap(&mut rt, "tab-recent");
            rt.frame(0.5);
            tap(&mut rt, "home-search");
            rt.key(Key::Text("no-such-file".into()).into());
            rt.frame(0.5);
            tap(&mut rt, "home-no-results");
            assert!(rt.find("home-omni-results").is_some());
            dismiss(&mut rt);
            rt.key(Key::Text("x".into()).into());
            rt.frame(0.1);
            assert!(rt.state.home_search.text.is_empty());
            tap(&mut rt, "source-picker");
            rt.frame(0.5);
            tap(&mut rt, "source-caret");
            rt.frame(0.5);
            assert!(rt.state.source_menu);
            dismiss(&mut rt);
            rt.update(|s, tx| {
                s.settings.home_pinned_actions = crate::settings::HomePinnedActions::ALL;
                tx.animated();
            });
            rt.frame(0.3);
            tap(&mut rt, "welcome-new-playlist");
            rt.frame(0.5);
            assert!(rt.state.playlist_modal.is_some());
            dismiss(&mut rt);
        }
    }

    #[test]
    fn home_outside_click_respects_search_and_dropdown_regions() {
        fn click_at(rt: &mut Runtime<Player>, x: f32, y: f32) {
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.5);
        }

        fn rect_of(rt: &Runtime<Player>, key: &str) -> [f32; 4] {
            rt.elements()
                .iter()
                .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
                .unwrap_or_else(|| panic!("missing {key}"))
                .rect
        }

        fn is_focused(rt: &Runtime<Player>, key: &str) -> bool {
            rt.elements()
                .iter()
                .any(|e| e.key.as_deref() == Some(key) && e.focused && !e.exiting)
        }

        fn blank_point(rt: &Runtime<Player>, container: &str, avoid_dropdown: bool) -> (f32, f32) {
            let r = rect_of(rt, container);
            let area = r[2] * r[3];
            let els = rt.elements();
            let dropdown = els
                .iter()
                .find(|e| e.key.as_deref() == Some("source-dropdown") && !e.exiting)
                .map(|e| e.rect);
            let inside = |b: [f32; 4], x: f32, y: f32| {
                x >= b[0] && x <= b[0] + b[2] && y >= b[1] && y <= b[1] + b[3]
            };
            for iy in 0..70 {
                for ix in 0..90 {
                    let x = r[0] + 14. + ix as f32 * 5.;
                    let y = r[1] + 14. + iy as f32 * 5.;
                    if x > r[0] + r[2] - 14. || y > r[1] + r[3] - 14. {
                        continue;
                    }
                    let on_control = els.iter().any(|e| {
                        (e.focusable
                            || matches!(
                                e.role,
                                "button"
                                    | "menuitem"
                                    | "textbox"
                                    | "switch"
                                    | "checkbox"
                                    | "slider"
                            ))
                            && e.rect[2] * e.rect[3] < area - 4.
                            && inside(e.rect, x, y)
                    });
                    let in_dropdown =
                        avoid_dropdown && dropdown.is_some_and(|d| inside(d, x, y));
                    if !on_control && !in_dropdown {
                        return (x, y);
                    }
                }
            }
            panic!("no blank point inside {container}");
        }

        for size in [(992., 558.), (400., 280.)] {
            let mut rt = window(Player::new(None), size);
            let assert_idle = |rt: &Runtime<Player>| {
                assert!(rt.state.home_search.text.is_empty(), "query should be cleared");
                assert_eq!(rt.state.home_search_scope, SearchScope::All);
                assert!(rt.state.home_drawer.is_none(), "drawer should be closed");
                assert!(!rt.state.source_menu, "switcher should be closed");
                assert!(rt.state.playlist_modal.is_none(), "draft should be closed");
                assert!(rt.find("home-omni-results").is_none());
                assert!(rt.find("home-drawer-card").is_none());
                assert!(rt.find("source-dropdown").is_none());
                assert!(rt.find("home-hero-header").is_some(), "idle hero should return");
            };

            // 1. Search results: inner blanks / seam / search capsule never reset; outside does.
            tap(&mut rt, "home-search");
            rt.key(Key::Text("no-such-file".into()).into());
            rt.frame(0.5);
            assert!(rt.find("home-omni-results").is_some());
            let (rx, ry) = blank_point(&rt, "home-omni-results", false);
            click_at(&mut rt, rx, ry);
            assert_eq!(rt.state.home_search.text, "no-such-file");
            assert!(rt.find("home-omni-results").is_some());
            let [x, y, w, h] = rect_of(&rt, "home-search-box");
            click_at(&mut rt, x + w * 0.5, y + h);
            assert_eq!(rt.state.home_search.text, "no-such-file");
            assert!(rt.find("home-omni-results").is_some());
            let bar = rect_of(&rt, "home-search-box");
            click_at(&mut rt, bar[0] + 3., bar[1] + bar[3] * 0.5);
            rt.frame(0.2);
            assert_eq!(rt.state.home_search.text, "no-such-file");
            assert!(is_focused(&rt, "home-search"), "home-search should hold focus");
            tap(&mut rt, "omni-scope-settings");
            assert_eq!(rt.state.home_search_scope, SearchScope::Settings);
            assert_eq!(rt.state.home_search.text, "no-such-file");

            click_at(&mut rt, 4., size.1 * 0.5);
            assert_idle(&rt);
            rt.key(Key::Text("x".into()).into());
            rt.frame(0.1);
            assert!(rt.state.home_search.text.is_empty(), "outside click must blur search");

            // 2. Drawer card: interior blank keeps drawer open; right-side outside closes it.
            tap(&mut rt, "tab-recent");
            rt.frame(0.5);
            assert!(rt.state.home_drawer == Some(crate::HomeDrawer::Recent));
            let (dx, dy) = blank_point(&rt, "home-drawer-card", false);
            click_at(&mut rt, dx, dy);
            assert!(rt.state.home_drawer == Some(crate::HomeDrawer::Recent));
            let [x, y, w, h] = rect_of(&rt, "home-search-box");
            click_at(&mut rt, x + w * 0.5, y + h);
            assert!(rt.state.home_drawer == Some(crate::HomeDrawer::Recent));
            click_at(&mut rt, size.0 - 4., size.1 * 0.5);
            assert_idle(&rt);

            // 3. Source switcher dropdown: inner menu blank keeps it open; drawer blank closes
            //    only the switcher; outside click restores idle Home in one click.
            tap(&mut rt, "source-picker");
            rt.frame(0.5);
            tap(&mut rt, "source-caret");
            rt.frame(0.5);
            assert!(rt.state.source_menu && rt.find("source-dropdown").is_some());
            let d = rect_of(&rt, "source-dropdown");
            click_at(&mut rt, d[0] + d[2] * 0.5, d[1] + d[3] - 3.);
            assert!(rt.state.source_menu && rt.find("source-dropdown").is_some());

            let (px, py) = blank_point(&rt, "home-drawer-card", true);
            click_at(&mut rt, px, py);
            assert!(!rt.state.source_menu, "drawer interior click closes switcher");
            assert!(rt.state.home_drawer == Some(crate::HomeDrawer::Playlist));
            assert!(rt.find("home-hero-header").is_none());

            tap(&mut rt, "source-caret");
            rt.frame(0.3);
            assert!(rt.state.source_menu);
            click_at(&mut rt, 4., size.1 * 0.5);
            assert_idle(&rt);

            // 4. While switcher is open, clicking the search input focuses it (and closes the
            //    switcher); clicking a search-bar dock button immediately runs that button.
            tap(&mut rt, "source-picker");
            rt.frame(0.5);
            tap(&mut rt, "source-caret");
            rt.frame(0.3);
            assert!(rt.state.source_menu);
            tap(&mut rt, "home-search");
            rt.frame(0.3);
            assert!(!rt.state.source_menu, "input focus dismisses switcher");
            assert!(is_focused(&rt, "home-search"), "home-search should hold focus");
            assert!(rt.state.home_drawer == Some(crate::HomeDrawer::Playlist));

            tap(&mut rt, "source-caret");
            rt.frame(0.3);
            assert!(rt.state.source_menu);
            tap(&mut rt, "tab-recent");
            rt.frame(0.3);
            assert!(!rt.state.source_menu);
            assert!(
                rt.state.home_drawer == Some(crate::HomeDrawer::Recent),
                "dock button click must not be swallowed by open switcher"
            );
            click_at(&mut rt, 4., size.1 * 0.5);
            assert_idle(&rt);

            // 5. New Playlist form: typing and interior blank clicks keep the draft; outside
            //    click discards it and returns to idle Home in one step.
            rt.update(|s, tx| s.toggle_home_drawer(crate::HomeDrawer::NewPlaylist, tx));
            rt.frame(0.5);
            tap(&mut rt, "playlist-name-input");
            rt.key(Key::Text("draft".into()).into());
            rt.frame(0.3);
            assert!(rt
                .state
                .playlist_modal
                .as_ref()
                .is_some_and(|draft| draft.name.text == "draft"));
            let (nx, ny) = blank_point(&rt, "playlist-modal", false);
            click_at(&mut rt, nx, ny);
            assert!(rt
                .state
                .playlist_modal
                .as_ref()
                .is_some_and(|draft| draft.name.text == "draft"));
            click_at(&mut rt, 4., size.1 * 0.5);
            assert_idle(&rt);
        }
    }

    #[test]
    fn home_empty_welcome_page_shows_brand_actions_and_full_backdrop() {
        let mut rt = window(Player::new(None), (992., 558.));
        assert!(rt.find("home-backdrop").is_some());
        assert!(rt.find("home-brand-logo").is_some());
        assert!(rt.find("home-hero-header").is_some());
        assert!(rt.find("home-search-box").is_some());
        assert!(rt.find("home-action-dock").is_some());
        assert!(rt.find("home-omni-badge").is_none(), "Search Everything graduated from experimental");
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.text.as_deref() == Some("Player Land")),
            "expected Player Land headline"
        );
        assert!(rt.find("tab-recent").is_some());
        assert!(rt.find("source-picker").is_some());
        assert!(rt.find("welcome-new-playlist").is_none());
        assert!(rt.find("pick-file").is_none());

        // Enabling all 4 pinned actions brings "+ 新建" and "打开文件" right into the bar,
        // and clicking "+ 新建" unfolds the New Playlist drawer with "仅打开文件" bottom-left.
        rt.update(|s, tx| {
            s.settings.home_pinned_actions = crate::settings::HomePinnedActions::ALL;
            tx.animated();
        });
        rt.frame(0.3);
        assert!(rt.find("welcome-new-playlist").is_some() && rt.find("pick-file").is_some());
        tap(&mut rt, "welcome-new-playlist");
        rt.frame(0.3);
        assert!(rt.find("playlist-modal").is_some());
        assert!(rt.find("home-drawer-card").is_some());
        assert!(rt.find("playlist-modal-scrim").is_none());
        let rect_of = |rt: &Runtime<Player>, key: &str| {
            rt.elements()
                .iter()
                .find(|e| e.key.as_deref() == Some(key))
                .unwrap()
                .rect
        };
        let search_r = rect_of(&rt, "home-search-box");
        let drawer_r = rect_of(&rt, "home-drawer-card");
        assert!(
            (drawer_r[1] - search_r[1] - search_r[3]).abs() < 1.,
            "new-playlist drawer ({drawer_r:?}) should expand directly below search box ({search_r:?})"
        );
        let open_r = rect_of(&rt, "drawer-pick-file");
        let cancel_r = rect_of(&rt, "cancel-playlist-modal");
        assert!(
            open_r[0] + open_r[2] < cancel_r[0] && (open_r[1] - cancel_r[1]).abs() < 2.,
            "仅打开文件 ({open_r:?}) must sit at the bottom-left opposite Cancel ({cancel_r:?})"
        );
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.text.as_deref() == Some("仅打开文件"))
        );
        // No keyboard shortcut hint pills on Home search bar.
        assert!(
            !rt.elements()
                .iter()
                .any(|e| e.text.as_deref().is_some_and(|t| t.contains("Ctrl+F") || t.contains("Ctrl + F"))),
            "shortcut hints should be hidden on Home"
        );
        // Clicking "仅打开文件" inside the New Playlist drawer opens the media file dialog.
        tap(&mut rt, "drawer-pick-file");
        assert!(rt.file_dialog().is_some());
        rt.resolve_file_dialog(None).unwrap();
        rt.frame(0.2);

        rt.key(Key::Escape.into());
        rt.frame(0.3);
        assert!(rt.find("playlist-modal").is_none());

        // Clicking the right-side "最近播放" icon toggles the Recent drawer; "清空记录" clears it.
        rt.update(|s, tx| {
            s.library
                .record_recent(std::path::Path::new("WelcomeDemo.mp4"), 8., 90.);
            tx.instant();
        });
        rt.frame(0.2);
        tap(&mut rt, "tab-recent");
        rt.frame(0.3);
        assert!(rt.find("home-drawer-card").is_some());
        assert!(rt.find("recent-0").is_some());
        tap(&mut rt, "clear-recent");
        rt.frame(0.3);
        assert!(rt.find("home-drawer-empty").is_some());
        assert!(rt.find("close-home-drawer").is_none());
        tap(&mut rt, "tab-recent");
        rt.frame(0.3);
        assert!(rt.find("home-hero-header").is_some());
    }

    #[test]
    fn first_tab_reaches_the_open_button() {
        let mut s = Player::new(None);
        s.settings.home_pinned_actions = crate::settings::HomePinnedActions::ALL;
        s.library
            .record_recent(std::path::Path::new("Sample.mp4"), 3., 60.);
        let mut rt = window(s, (992., 558.));
        rt.window_focus(true);
        // Tab walks cleanly from the giant search input across all 4 pinned icons
        // (Recent -> Playlist -> New -> Open File); pressing Enter opens the file dialog.
        for _ in 0..5 {
            rt.key(Key::Tab.into());
            rt.frame(0.05);
        }
        assert!(rt.has_focus());
        rt.key(Key::Enter.into());
        rt.frame(0.25);
        assert!(rt.file_dialog().is_some());
    }

    #[test]
    fn drag_feedback_clears_on_leave_and_unattached_subtitle() {
        let mut rt = window(Player::new(None), (400., 280.));
        let point = Some((155., 119.));
        let file = std::path::PathBuf::from("subtitles.srt");
        rt.drag_files(vec![file.clone()], point);
        rt.frame(0.1);
        assert!(rt.state.dragging && rt.find("drop-highlight").is_some());
        rt.drag_files_leave();
        rt.frame(0.2);
        assert!(!rt.state.dragging);
        rt.drop_files(vec![file], point);
        rt.frame(0.3);
        assert!(rt.state.toast.is_some() && rt.state.media.file.is_none());
        assert!(rt.state.engine.is_none() && !rt.state.dragging);
    }

    #[test]
    fn back_clears_current_media_and_playback_inputs() {
        for size in [(992., 558.), (400., 280.)] {
            let mut rt = fixture(size);
            // Returning home keeps playback alive inside the persistent background island,
            // while clearing playback-stage controls and ignoring stage-only hotkeys.
            tap(&mut rt, "home");
            rt.frame(0.3);
            assert!(rt.find("tab-recent").is_some() && rt.find("source-picker").is_some());
            assert!(rt.find("welcome-new-playlist").is_none() && rt.find("pick-file").is_none());
            assert!(rt.find("pip").is_some(), "Home titlebar must offer mini-player when background playback is active");
            assert!(rt.find("home-search-box").is_some());
            assert!(rt.find("bg-player-island").is_some());
            assert!(rt.find("screen").is_none() && rt.find("dock").is_none());
            assert!(rt.state.showing_home() && rt.state.has_background_playback());
            rt.key(Key::Text("s".into()).into());
            rt.frame(0.2);
            assert!(rt.state.panel.is_none());

            // Hovering the collapsed background island expands it; clicking close stops playback.
            let (ix, iy) = rt.find("bg-player-island").unwrap();
            rt.pointer_move(ix, iy);
            rt.frame(0.25);
            tap(&mut rt, "bg-island-close");
            rt.frame(0.3);
            assert!(
                rt.state.media.file.is_none()
                    && !rt.state.media.loaded()
                    && rt.state.media.tracks.is_empty()
                    && !rt.state.has_background_playback()
                    && rt.find("bg-player-island").is_none()
            );
        }
    }
    #[test]
    fn choose_track_and_speed() {
        for size in [(992., 558.), (424., 304.)] {
            let mut rt = fixture(size);
            tap(&mut rt, "subs");
            assert!(rt.state.panel == Some(Panel::Tracks));
            tap(&mut rt, "sid-3");
            assert!(rt.state.panel.is_none());
            tap(&mut rt, "speed");
            assert!(rt.state.panel == Some(Panel::Speed));
            tap(&mut rt, "speed-1.25");
            assert!(rt.state.panel.is_none());
            tap(&mut rt, "chapters");
            assert!(rt.state.panel == Some(Panel::Chapters));
        }
    }
    #[test]
    fn progress_and_volume_have_independent_hit_areas() {
        let mut rt = fixture((992., 558.));
        let (x, y) = rt.find("seek").unwrap();
        rt.pointer_down(x, y);
        rt.frame(0.1);
        assert!((rt.state.scrub.unwrap().time - 28.).abs() < 0.15);
        rt.pointer_up(x, y);
        rt.frame(0.1);
        assert!(rt.state.scrub.is_none());
        // Click the collapsed volume pill to expand it, then drag/tap the slider.
        tap(&mut rt, "volume-pill");
        rt.frame(0.45);
        tap(&mut rt, "volume");
        assert!((rt.state.media.volume - 50.).abs() <= 2.);
    }

    #[test]
    fn idle_on_the_bar_hides_until_a_real_move() {
        for full in [false, true] {
            let mut rt = fixture((992., 558.));
            rt.set_full_screen(full);
            rt.frame(0.2);
            let (x, y) = rt.find("seek").unwrap();
            rt.pointer_move(x, y);
            rt.frame(0.01);
            assert!(rt.find("preview").is_some());
            rt.frame(2.);
            assert!(rt.find("dock").is_some());
            rt.pointer_move(x, y);
            rt.frame(0.6);
            rt.frame(0.3);
            assert!(rt.find("dock").is_none() && rt.find("titlebar").is_none());
            assert!(rt.state.seek_hover.is_none());
            assert_eq!(rt.cursor(), Cursor::Hidden);
            rt.pointer_move(x + 1., y - 1.);
            rt.frame(0.1);
            assert!(rt.find("dock").is_none());
            rt.pointer_move(x + 10., y - 32.);
            rt.frame(0.01);
            assert!(rt.find("dock").is_some());
            assert_eq!(rt.find("titlebar").is_some(), !full);
            assert_ne!(rt.cursor(), Cursor::Hidden);
        }
    }

    #[test]
    fn single_press_toggles_overlays_even_when_paused_and_double_requests_full_screen() {
        let mut rt = fixture((400., 280.));
        rt.state.media.phase = ktp_core::Phase::Paused;
        rt.frame(5.);
        assert!(rt.find("dock").is_some());
        tap(&mut rt, "screen");
        rt.frame(0.7);
        assert!(rt.find("dock").is_none());
        assert!(rt.take_full_screen_request().is_none());
        tap(&mut rt, "screen");
        rt.frame(0.7);
        assert!(rt.find("dock").is_some());
        tap(&mut rt, "screen");
        tap(&mut rt, "screen");
        assert!(rt.take_full_screen_request().is_some());
        assert!(rt.find("dock").is_some());
    }

    #[test]
    fn reversing_a_fade_cancels_the_subtitle_move_and_restores_hit_targets() {
        let mut rt = fixture((992., 558.));
        tap(&mut rt, "screen");
        assert!(matches!(rt.state.controls, crate::Controls::Leaving { .. }));
        rt.pointer_move(532., 290.);
        rt.frame(0.03);
        rt.frame(0.4);
        assert!(rt.state.controls.visible() && rt.find("mini").is_some());
        rt.pointer_move(550., 520.);
        rt.frame(0.4);
        tap(&mut rt, "subs");
        assert!(rt.state.panel == Some(Panel::Tracks));
        tap(&mut rt, "screen");
        assert!(rt.state.controls.visible() && rt.state.panel.is_none());
        rt.frame(3.);
        rt.frame(0.25);
        assert!(matches!(rt.state.controls, crate::Controls::Hidden));
    }

    #[test]
    fn play_feedback_stays_on_the_collapsed_island_and_never_duplicates_expanded_dock() {
        let mut rt = fixture((992., 558.));
        rt.update(|s, tx| s.feedback(Feedback::Paused, 0.56, tx));
        rt.set_full_screen(true);
        rt.frame(0.1);
        // Expanded dock already shows the center Play/Pause morph button: no duplicate pause pill above.
        assert!(rt.find("paused").is_none());
        assert!(rt.find("file-info").is_some());
        // Collapsed mini island shows the play/pause status icon on the left of all text,
        // and briefly shows live play/pause feedback on state changes.
        rt.pointer_move(496., 270.);
        rt.frame(0.1);
        rt.frame(0.45);
        rt.frame(0.15);
        assert!(rt.find("mini").is_some() && rt.find("mini-status").is_some());
        let elements = rt.elements();
        let status = elements
            .iter()
            .find(|e| e.key.as_deref() == Some("mini-status"))
            .unwrap()
            .rect;
        let name = elements
            .iter()
            .find(|e| e.key.as_deref() == Some("mini-name"))
            .unwrap()
            .rect;
        assert!(
            status[0] + status[2] <= name[0],
            "mini-status should sit to the left of mini-name: {status:?} vs {name:?}"
        );
        rt.update(|s, tx| s.feedback(Feedback::Playing, 0.56, tx));
        rt.frame(0.15);
        assert!(rt.find("playing").is_some() && rt.find("mini").is_some());
        tap(&mut rt, "screen");
        assert!(!rt.state.controls.visible() && rt.state.toast.is_none());
    }

    #[test]
    fn holds_and_menus_suspend_idle_until_released() {
        let mut rt = fixture((992., 558.));
        for key in ["seek", "volume"] {
            rt.pointer_move(460., 513.);
            rt.frame(0.36);
            if key == "volume" {
                tap(&mut rt, "volume-pill");
                rt.frame(0.45);
            }
            let (x, y) = rt.find(key).unwrap();
            rt.pointer_down(x, y);
            rt.frame(0.05);
            rt.pointer_move(x - 16., y - 82.);
            rt.frame(0.05);
            rt.frame(4.);
            assert!(rt.find(key).is_some(), "hidden during {key} drag");
            rt.pointer_up(x - 16., y - 82.);
            rt.frame(0.05);
            assert!(rt.state.scrub.is_none() && !rt.state.adjusting_volume);
            rt.frame(1.);
            assert!(rt.find("dock").is_some());
        }
        rt.pointer_move(420., 530.);
        rt.frame(0.36);
        tap(&mut rt, "speed");
        rt.frame(4.);
        assert!(rt.find("flyout").is_some());
        tap(&mut rt, "screen");
        assert!(rt.state.panel.is_none() && rt.find("dock").is_some());
        rt.frame(3.);
        assert!(rt.find("dock").is_none());
    }

    #[test]
    fn tab_can_recover_hidden_playback_controls() {
        let mut rt = fixture((992., 558.));
        rt.window_focus(true);
        rt.frame(3.);
        assert!(rt.find("dock").is_none());
        rt.key(Key::Tab.into());
        rt.frame(0.1);
        assert!(rt.has_focus() && rt.find("play").is_some());
        rt.frame(4.);
        assert!(rt.find("dock").is_some());
    }
    #[test]
    fn capsule_removes_transport_targets_until_the_pointer_returns() {
        for (w, h) in [(400., 280.), (992., 558.), (1920., 1080.)] {
            let mut rt = fixture((w, h));
            let play = rt.find("play").unwrap();
            rt.pointer_move(w / 2., h / 2.);
            rt.frame(0.1);
            assert!(rt.find("seek").is_some());
            rt.frame(0.5);
            assert!(rt.find("mini").is_some() && rt.find("mini-time").is_some());
            assert!(rt.find("mini-progress").is_none());
            for key in [
                "seek",
                "back",
                "play",
                "next",
                "filename",
                "file-info",
                "open",
            ] {
                assert!(
                    rt.find(key).is_none(),
                    "{key} remained active in the capsule"
                );
            }
            rt.pointer_move(w / 2., h - 28.);
            rt.frame(0.1);
            assert_eq!(rt.find("play"), Some(play));
            assert!(rt.find("seek").is_some());
            rt.pointer_move(w / 2., 58.);
            rt.frame(0.1);
            rt.pointer_move(w / 2., h - 28.);
            rt.frame(0.4);
            assert!(rt.find("seek").is_some());
        }
    }

    #[test]
    fn capsule_reserves_the_clock_and_only_shortens_the_filename() {
        let mut rt = fixture((400., 280.));
        let title = "潮汐之外 · 海岸观测记录 第十二集 4K HEVC 中文字幕";
        rt.state.media.file =
            Some(std::path::PathBuf::from(format!("C:/Videos/{title}.mkv")).into());
        rt.state.media.time = 3723.;
        rt.state.media.duration = 7200.;
        rt.pointer_move(200., 110.);
        rt.frame(0.45);
        rt.frame(0.45);
        let elements = rt.elements();
        let by_key = |key: &str| {
            elements
                .iter()
                .find(|e| e.key.as_deref() == Some(key))
                .unwrap()
        };
        let name = by_key("mini-name");
        let stamp = by_key("mini-time");
        assert_eq!(name.text, Some(format!("{title}.mkv")));
        assert_eq!(stamp.text.as_deref(), Some("1:02:03"));
        assert!(name.rect[0] + name.rect[2] + 42. <= stamp.rect[0]);
        let [x, _, w, h] = by_key("mini").rect;
        assert!(w <= 248. && h <= 36. && stamp.rect[0] + stamp.rect[2] < x + w);
        rt.key(Key::Right.into());
        rt.frame(0.2);
        // Live jump telemetry is displayed directly on the mini island.
        assert!(rt.find("level").is_some() && rt.find("mini").is_some());
        rt.frame(1.1);
        assert!(rt.find("mini-name").is_some());
        rt.update(|s, _| s.media.duration = 0.);
        rt.frame(0.1);
        assert!(rt.find("mini-progress").is_none() && rt.find("mini-time").is_some());
        tap(&mut rt, "mini");
        assert!(rt.find("play").is_some() && rt.find("mini").is_none());
    }

    #[test]
    fn short_capsule_grows_with_the_title_without_changing_the_gap() {
        let mut rt = fixture((992., 558.));
        rt.state.media.phase = ktp_core::Phase::Paused;
        rt.pointer_move(496., 270.);
        rt.frame(0.5);
        let mut last_width = 0.;
        for file in ["A.mp4", "OpenAI V4 - 4K.mp4", "OpenAI V4 - 4K 完整版.mp4"] {
            rt.update(|s, _| s.media.file = Some(std::path::Path::new(file).into()));
            rt.frame(0.4);
            rt.frame(0.4);
            let elements = rt.elements();
            let rect = |key: &str| {
                elements
                    .iter()
                    .find(|e| e.key.as_deref() == Some(key))
                    .unwrap()
                    .rect
            };
            let [left, _, name_w, _] = rect("mini-name");
            let gap = rect("mini-time")[0] - left - name_w;
            assert!((42.0..=50.0).contains(&gap), "{file} gap {gap}");
            let width = rect("mini")[2];
            assert!(width > last_width);
            last_width = width;
        }
    }

    #[test]
    fn file_details_animate_only_when_motion_is_enabled() {
        for enabled in [true, false] {
            let mut rt = fixture((992., 558.));
            rt.update(|s, _| {
                s.settings.motion = enabled;
                s.media.video = Some(ktp_core::VideoInfo {
                    width: 1920,
                    height: 1080,
                    codec: "H264".into(),
                    fps: Some(24.),
                    decoder: Some("d3d11va".into()),
                });
            });
            rt.frame(0.4);
            let rect = |rt: &Runtime<Player>| {
                rt.elements()
                    .iter()
                    .find(|e| e.key.as_deref() == Some("file-capsule"))
                    .unwrap()
                    .rect
            };
            let before = rect(&rt);
            let (x, y) = rt.find("file-info").unwrap();
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.01);
            if !enabled {
                // With motion disabled, the window surface and its content land together with no delay.
                assert!(rt.find("info-window").is_some());
            }
            rt.frame(0.08);
            let during = rect(&rt);
            rt.frame(1.1);
            let after = rect(&rt);
            assert!(before[2] < after[2] && before[3] < after[3]);
            // Bottom edge stays anchored right above the dock while the window grows upward.
            assert!(((before[1] + before[3]) - (after[1] + after[3])).abs() < 1.);
            if !enabled {
                assert_eq!(during[2], after[2]);
                assert_eq!(during[3], after[3]);
            } else {
                assert!(
                    before[2] < during[2] && during[2] < after[2],
                    "width: {} -> {} -> {}",
                    before[2],
                    during[2],
                    after[2]
                );
                assert!(
                    before[3] < during[3] && during[3] < after[3],
                    "height: {} -> {} -> {}",
                    before[3],
                    during[3],
                    after[3]
                );
            }
            // Closing morphs smoothly back down to the capsule.
            tap(&mut rt, "file-info");
            rt.frame(1.1);
            let closed = rect(&rt);
            assert!((closed[2] - before[2]).abs() < 1. && (closed[3] - before[3]).abs() < 1.);
        }
    }

    #[test]
    fn filename_returns_to_recent_from_a_folder_and_records_the_playhead() {
        for (size, motion) in [((400., 280.), false), ((992., 558.), true)] {
            let mut rt = fixture(size);
            rt.update(|s, _| {
                s.settings.motion = motion;
                s.library.playlists.push(crate::library::Playlist {
                    name: "收藏".into(),
                    folders: vec!["收藏".into()],
                    files: Vec::new(),
                    excluded: Vec::new(),
                });
                s.library.source = crate::library::HomeSource::Playlist(0);
                s.library.record_recent("another.mp4".as_ref(), 11., 40.);
                s.media.time = 21.625;
                s.media.file = Some(
                    std::path::Path::new("远方的海岸线 · 一个很长很长的视频文件名 4K.mkv").into(),
                );
            });
            rt.frame(0.5);
            let name = rt.state.name();
            tap(&mut rt, "home");
            rt.frame(0.3);
            assert!(rt.state.showing_home() && rt.state.has_background_playback());
            assert!(rt.find("bg-player-island").is_some() && rt.file_dialog().is_none());
            assert!(rt.find("info-window").is_none());
            let item = &rt.state.library.recent[0];
            assert_eq!(item.path.to_string_lossy(), name);
            assert_eq!(rt.state.library.frame_ms(&item.path), Some(21625));
            assert_eq!(item.duration, 56.);
        }
    }

    #[test]
    fn filename_and_details_share_one_centered_capsule_with_distinct_targets() {
        for (w, h, full) in [
            (400., 280., false),
            (992., 558., false),
            (1920., 1080., true),
        ] {
            let mut rt = fixture((w, h));
            rt.set_full_screen(full);
            rt.update(|s, _| {
                s.media.video = Some(ktp_core::VideoInfo {
                    width: 3840,
                    height: 2160,
                    codec: "HEVC".into(),
                    fps: Some(59.94),
                    decoder: Some("d3d11va".into()),
                });
            });
            rt.frame(0.4);
            let (x, y) = rt.find("file-info").unwrap();
            assert!((y + 26. - dock_top(w, h)).abs() < 1.);
            assert!(rt.find("filename").is_none());
            assert!(rt.find("open").is_none());
            assert!(rt.find("mini").is_none());
            let labels = rt.elements();
            let rect = |key: &str| {
                labels
                    .iter()
                    .find(|e| e.key.as_deref() == Some(key))
                    .unwrap()
                    .rect
            };
            let [btn_left, btn_top, btn_w, btn_h] = rect("file-info");
            let [pill_left, pill_top, pill_width, pill_height] = rect("file-capsule");
            assert!((2. * pill_left + pill_width - w).abs() < 1.);
            assert!((btn_left - pill_left).abs() < 1.);
            assert!((btn_top - pill_top).abs() < 1.);
            assert!((btn_w - pill_width).abs() < 1. && (btn_h - pill_height).abs() < 1.);
            assert_eq!(
                labels
                    .iter()
                    .filter(|e| e.text.as_deref() == Some("video.mkv"))
                    .count(),
                1
            );
            let (sx, sy) = rt.find("seek").unwrap();
            rt.pointer_move(sx, sy);
            rt.frame(0.12);
            assert!(rt.find("preview").is_some() && rt.find("file-capsule").is_none());
            rt.pointer_move(x, y);
            rt.frame(0.1);
            rt.frame(0.5);
            // Clicking anywhere on the unified capsule (even near its left edge) opens info-window.
            rt.pointer_down(pill_left + 14., pill_top + pill_height * 0.5);
            rt.pointer_up(pill_left + 14., pill_top + pill_height * 0.5);
            rt.frame(0.5);
            assert!(rt.find("info-window").is_some());
            assert!(
                rt.find("open").is_none(),
                "info window must no longer show the folder/open-file button"
            );
            let elements = rt.elements();
            let card = elements
                .iter()
                .find(|e| e.key.as_deref() == Some("file-capsule"))
                .unwrap()
                .rect;
            assert!(
                card[3] > 80.,
                "info window did not expand vertically: {card:?}"
            );
            assert!(
                card[1] >= if full { 14. } else { 54. },
                "info window overlapped titlebar: {card:?}"
            );
            assert!(
                card[1] + card[3] <= dock_top(w, h) - 7.,
                "info window overlapped dock: {card:?}"
            );
            let joined: String = elements
                .iter()
                .filter_map(|e| e.text.as_deref())
                .collect::<Vec<_>>()
                .join(" ");
            assert!(
                joined.contains("3840 × 2160")
                    && joined.contains("HEVC")
                    && joined.contains("59.94 fps")
                    && joined.contains("硬解 D3D11VA"),
                "missing metadata in info window: {joined}"
            );
            // Hovering the seek bar does not dismiss or collide with the open info window.
            rt.pointer_move(sx, sy);
            rt.frame(0.12);
            assert!(rt.find("info-window").is_some() && rt.find("preview").is_none());
            tap(&mut rt, "file-info");
            rt.frame(0.5);
            assert!(rt.find("info-window").is_none());
        }
    }

    #[test]
    fn popup_glass_samples_the_window_throughout_its_fade() {
        fn check_entrance(rt: &mut Runtime<Player>, key: &str) {
            let mut saw_fade = false;
            for _ in 0..8 {
                rt.frame(1. / 60.);
                let alpha = window_glass(rt, key)
                    .unwrap_or_else(|| panic!("{key} lost its window backdrop during entry"));
                saw_fade |= alpha > 0. && alpha < 1.;
            }
            assert!(saw_fade, "{key} must apply its own fade");
            rt.frame(0.6);
            assert!(window_glass(rt, key).is_some_and(|a| a >= 0.999), "{key}");
        }

        let size = (992., 558.);
        let mut home = window(Player::new(None), size);
        home.update(|s, tx| s.open_settings(crate::SettingsTab::Appearance, tx));
        check_entrance(&mut home, "settings-dialog");
        home.update(|s, tx| {
            s.settings_ui.open_dropdown = Some("text-scale");
            tx.animated();
        });
        check_entrance(&mut home, "text-scale-menu");
        home.update(|s, tx| s.appearance(false, tx));
        home.frame(0.5);
        let rect = |rt: &Runtime<Player>, key: &str| {
            rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).unwrap().rect
        };
        let mut height = rect(&home, "home-omnibox-glass")[3];
        home.update(|s, tx| s.toggle_home_drawer(crate::HomeDrawer::Recent, tx));
        for _ in 0..8 {
            home.frame(1. / 60.);
            let glass = rect(&home, "home-omnibox-glass");
            let bar = rect(&home, "home-search-box");
            let panel = rect(&home, "home-drawer-card");
            assert!((bar[1] + bar[3] - panel[1]).abs() <= 1.);
            assert_eq!(glass, rect(&home, "home-omnibox-clip"));
            assert!(window_glass(&home, "home-omnibox-glass").is_some_and(|a| a >= 0.999));
            assert!(glass[3] >= height);
            height = glass[3];
        }
        home.frame(0.6);
        assert!(height < rect(&home, "home-omnibox-glass")[3]);

        let mut video = fixture(size);
        video.update(|s, tx| s.toggle_sidebar_pinned(tx));
        check_entrance(&mut video, "left-sidebar");
        video.update(|s, tx| s.open_omni_overlay(tx));
        check_entrance(&mut video, "home-omnibox-glass");
        video.update(|s, tx| s.close_omni_overlay(tx));
        video.frame(0.5);
        video.update(|s, tx| s.open_settings(crate::SettingsTab::Appearance, tx));
        check_entrance(&mut video, "settings-dialog");
        video.update(|s, tx| s.appearance(false, tx));
        video.frame(0.04);
        assert!(window_glass(&video, "settings-dialog").is_some_and(|a| a > 0. && a < 1.));
    }

    #[test]
    fn background_playback_returns_to_an_opaque_home_on_the_first_frame() {
        let mut rt = fixture((992., 558.));
        rt.update(|s, tx| s.home(tx));
        rt.frame(1. / 60.);
        assert!(rt.state.has_background_playback());
        assert!(rt.find("screen").is_none());
        let nodes = rt.elements();
        for key in ["home-page", "home-flow-backdrop"] {
            let node = nodes.iter().find(|e| e.key.as_deref() == Some(key)).unwrap();
            assert_eq!(node.opacity * node.layer_opacity, 1., "{key}");
        }
    }

    #[test]
    fn settings_dialog_stays_inside_video_and_intercepts_input() {
        for (w, h) in [(992., 558.), (400., 280.)] {
            let mut rt = fixture((w, h));
            rt.window_focus(true);
            rt.key(Key::Function(2).into());
            rt.frame(0.4);
            let rect = |key: &str| {
                rt.elements()
                    .iter()
                    .find(|e| e.key.as_deref() == Some(key))
                    .unwrap()
                    .rect
            };
            let [left, top, width, height] = rect("settings-dialog");
            assert!(left > 0. && top > 0. && left + width < w && top + height < h);
            assert_eq!(rect("screen"), [0., 0., w, h]);
            assert!(rt.find("close").is_none() && rt.find("play").is_none());
            assert!(rt.find("dismiss-settings").is_some());
            let volume = rt.state.media.volume;
            rt.wheel_event(
                rune::WheelEvent::new(0., 48.)
                    .at(left * 0.5, h * 0.5)
                    .notch(true),
            );
            rt.frame(0.1);
            assert_eq!(volume, rt.state.media.volume);
            assert!(rt.state.settings_ui.is_open());
            rt.key(Key::Command('f').into());
            rt.frame(0.1);
            rt.key(Key::Text("音量".into()).into());
            rt.frame(0.1);
            assert_eq!(rt.state.settings_ui.search.text, "音量");
            rt.key(Key::Escape.into());
            rt.frame(0.2);
            assert!(
                rt.state.settings_ui.is_open() && rt.state.settings_ui.search.text.is_empty()
            );
            tap(&mut rt, "dismiss-settings");
            rt.frame(0.3);
            assert!(!rt.state.settings_ui.is_open() && rt.state.media.playing());
            rt.key(Key::Function(2).into());
            rt.frame(0.4);
            rt.pointer_down(left * 0.5, h * 0.5);
            rt.pointer_up(left * 0.5, h * 0.5);
            rt.frame(0.4);
            assert!(!rt.state.settings_ui.is_open() && rt.state.controls.visible());
            assert!(rt.find("screen").is_some() && rt.find("dock").is_some());
            assert!(rt.state.media.playing());
        }
    }

    #[test]
    fn settings_page_supports_navigation_search_and_playback_preferences() {
        let mut rt = window(Player::new(None), (992., 558.));
        tap(&mut rt, "settings");
        rt.frame(0.5);
        assert!(
            rt.find("settings-dialog").is_some()
                && window_glass(&rt, "settings-dialog").is_some()
                && rt.find("settings-page").is_some()
                && rt.find("settings-search").is_some()
        );
        // Home remains mounted beneath the floating Liquid Glass modal; clicking the scrim dismisses it.
        assert!(rt.find("home-page").is_some() && rt.find("dock").is_none());
        let modal_rect = rt
            .elements()
            .iter()
            .find(|e| e.key.as_deref() == Some("settings-dialog"))
            .unwrap()
            .rect;
        assert!(
            modal_rect[0] > 0.
                && modal_rect[1] > 0.
                && modal_rect[0] + modal_rect[2] < 992.
                && modal_rect[1] + modal_rect[3] < 558.
        );
        rt.pointer_down(modal_rect[0] * 0.5, 280.);
        rt.pointer_up(modal_rect[0] * 0.5, 280.);
        rt.frame(0.35);
        assert!(!rt.state.settings_ui.is_open() && rt.find("settings-dialog").is_none());

        // Re-open via F2 and verify Ctrl+1..6 tab shortcuts and Island dropdown Esc layering.
        rt.key(Key::Function(2).into());
        rt.frame(0.4);
        rt.key(Key::Command('2').into());
        rt.frame(0.2);
        assert_eq!(rt.state.settings_ui.tab, crate::SettingsTab::Island);
        assert!(rt.find("delay-dropdown").is_some());
        tap(&mut rt, "delay-dropdown");
        rt.frame(0.15);
        assert!(rt.find("delay-menu").is_some());
        rt.key(Key::Escape.into());
        rt.frame(0.15);
        assert!(rt.state.settings_ui.is_open() && rt.find("delay-menu").is_none());
        tap(&mut rt, "delay-dropdown");
        rt.frame(0.15);
        tap(&mut rt, "delay-3");
        rt.frame(0.15);
        assert_eq!(rt.state.settings.delay_ms, 6000);
        assert!(rt.find("delay-menu").is_none());
        tap(&mut rt, "start-expanded");
        assert!(rt.state.settings.start_expanded);

        // Playback tab: play order, jump step, volume step & EQ scope all use aligned native dropdowns.
        tap(&mut rt, "tab-playback");
        rt.frame(0.2);
        let rect_of = |rt: &Runtime<Player>, key: &str| {
            rt.elements()
                .iter()
                .find(|e| e.key.as_deref() == Some(key))
                .unwrap_or_else(|| panic!("missing {key}"))
                .rect
        };
        let order_r = rect_of(&rt, "order-dropdown");
        let jump_r = rect_of(&rt, "jump-dropdown");
        let vol_r = rect_of(&rt, "volstep-dropdown");
        let scope_r = rect_of(&rt, "eq-scope-mode-dropdown");
        assert!(
            (order_r[0] - jump_r[0]).abs() < 1.5
                && (jump_r[0] - vol_r[0]).abs() < 1.5
                && (vol_r[0] - scope_r[0]).abs() < 1.5,
            "all Playback dropdown triggers should align cleanly on the right edge"
        );
        tap(&mut rt, "order-dropdown");
        rt.frame(0.15);
        tap(&mut rt, "order-2");
        rt.frame(0.15);
        assert_eq!(
            rt.state.settings.play_order,
            crate::settings::PlayOrder::LoopOne
        );
        tap(&mut rt, "jump-dropdown");
        rt.frame(0.15);
        tap(&mut rt, "jump-3");
        rt.frame(0.15);
        assert_eq!(rt.state.settings.jump_secs, 30);
        tap(&mut rt, "jump-dropdown");
        rt.frame(0.15);
        tap(&mut rt, "jump-2");
        rt.frame(0.15);
        assert_eq!(rt.state.settings.jump_secs, 15);
        tap(&mut rt, "volstep-dropdown");
        rt.frame(0.15);
        tap(&mut rt, "volstep-2");
        rt.frame(0.15);
        assert_eq!(rt.state.settings.volume_step, 10);

        // Sidebar search replaces category tabs directly with exact sub-item matches,
        // allows clicking any sub-item to focus it, and Esc clears search first.
        tap(&mut rt, "settings-search");
        rt.key(Key::Text("外观".into()).into());
        rt.frame(0.15);
        assert_eq!(rt.state.settings_ui.search.text, "外观");
        assert!(rt.find("settings-search-sidebar").is_some());
        assert!(rt.find("tab-appearance").is_none());
        // All 4 Appearance sub-items (窗口主题, 强调色, 透明材质, 界面动效) appear directly in the sidebar.
        for idx in 0..4 {
            assert!(
                rt.find(&format!("search-nav-{idx}")).is_some(),
                "expected exact sub-item search-nav-{idx} in sidebar"
            );
        }
        tap(&mut rt, "search-nav-2");
        rt.frame(0.15);
        assert_eq!(rt.state.settings_ui.focused_item, Some(2));
        assert!(rt.find("search-focus-2").is_some() && rt.find("glass").is_some());
        tap(&mut rt, "show-all-search-results");
        rt.frame(0.15);
        assert!(rt.state.settings_ui.focused_item.is_none() && rt.find("search-results").is_some());
        rt.key(Key::Escape.into());
        rt.frame(0.15);
        assert!(
            rt.state.settings_ui.is_open()
                && rt.state.settings_ui.search.text.is_empty()
                && rt.find("tab-appearance").is_some()
        );

        tap(&mut rt, "tab-help");
        rt.frame(0.2);
        assert!(rt.find("key-guide").is_some());
        tap(&mut rt, "tab-about");
        rt.frame(0.2);
        assert!(
            rt.find("about-page").is_some()
                && rt.find("about-open-repo").is_some()
                && rt.find("about-open-github").is_some()
        );
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.text.as_deref() == Some("https://github.com/zhangyuzhangyu233/Player-Land"))
        );
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.text.as_deref() == Some("Kennie · https://github.com/zhangyuzhangyu233"))
        );
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.text.as_deref() == Some("Player Land · Made by Kennie"))
        );
        tap(&mut rt, "tab-appearance");
        rt.frame(0.2);
        tap(&mut rt, "motion");
        assert!(!rt.state.settings.motion);
        tap(&mut rt, "accent-3");
        assert_eq!(rt.state.settings.accent, Accent::Custom);
        tap(&mut rt, "channel-R");
        assert!((126..=129).contains(&(rt.state.settings.custom >> 16)));
        rt.key(Key::Escape.into());
        rt.frame(0.2);
        assert!(!rt.state.settings_ui.is_open());
        assert!(rt.find("home-page").is_some());
    }

    #[test]
    fn wheel_and_keys_use_the_island_when_hidden() {
        let mut rt = fixture((992., 558.));
        rt.state.media.volume = 50.;
        rt.frame(3.);
        rt.wheel_event(rune::WheelEvent::new(0., 48.).at(400., 310.).notch(true));
        rt.frame(0.1);
        assert!(rt.state.media.volume > 50.);
        assert!(rt.find("mini").is_some() && matches!(rt.state.toast, Some((Feedback::Volume, _))));
        assert!(rt.find("live-volume").is_some());
        rt.key(Key::Right.into());
        rt.frame(0.15);
        assert!(matches!(
            rt.state.toast,
            Some((Feedback::Jump(delta), _)) if (delta - 10.).abs() < 1e-3
        ));
        // Rapid consecutive seeks accumulate cleanly on the island.
        rt.key(Key::Right.into());
        rt.frame(0.15);
        assert!(matches!(
            rt.state.toast,
            Some((Feedback::Jump(delta), _)) if (delta - 20.).abs() < 1e-3
        ));
        assert!(rt.find("live-jump").is_some());
        rt.frame(1.2);
        assert!(rt.state.toast.is_none());
    }

    #[test]
    fn expanded_dock_deduplicates_speed_play_volume_and_shows_number_only_jump() {
        let mut rt = fixture((992., 558.));
        rt.update(|s, _| s.media.volume = 64.);
        rt.frame(0.4);
        let texts = |rt: &Runtime<Player>| -> String {
            rt.elements()
                .iter()
                .filter_map(|e| e.text.as_deref())
                .collect::<Vec<_>>()
                .join(" ")
        };
        // At rest on wide dock, volume is collapsed to an icon-only pill (no percentage by default).
        assert!(rt.find("volume-pill").is_some() && rt.find("volume").is_none());
        assert!(!texts(&rt).contains("64%"));

        // Volume key while expanded expands the dock's own volume pod instead of spawning a duplicate island above.
        rt.key(Key::Up.into());
        rt.frame(0.45);
        let vol_text = texts(&rt);
        assert!(
            rt.find("volume").is_some()
                && rt.find("live-volume").is_none()
                && vol_text.contains("69%"),
            "{vol_text}"
        );
        // Mute updates the dock's volume pod without duplicating above.
        rt.key(Key::Text("m".into()).into());
        rt.frame(0.2);
        assert!(texts(&rt).contains("静音") && rt.find("live-volume").is_none());

        // Rewind while expanded shows ONLY the accumulated delta number above (no duplicate arrow icon inside live-jump).
        rt.key(Key::Left.into());
        rt.frame(0.15);
        let jump_text = texts(&rt);
        assert!(
            rt.find("live-jump").is_some()
                && jump_text.contains("-10s")
                && !jump_text.contains("快退"),
            "{jump_text}"
        );
        // Speed stepping while expanded updates the dock speed button directly, with no duplicate speed island above.
        rt.key(Key::Text("]".into()).into());
        rt.frame(0.15);
        let speed_text = texts(&rt);
        assert!(
            rt.find("live-speed").is_none()
                && rt.find("file-info").is_some()
                && speed_text.contains("1.25×"),
            "{speed_text}"
        );
        tap(&mut rt, "settings");
        rt.frame(0.2);
        assert!(rt.state.settings_ui.is_open() && rt.find("settings-dialog").is_some());
        assert!(rt.find("screen").is_some() && rt.find("dock").is_none());
        tap(&mut rt, "tab-island");
        rt.frame(0.2);
        tap(&mut rt, "volume-percent");
        assert!(rt.state.settings.volume_percent);
        tap(&mut rt, "volume-compact");
        assert!(!rt.state.settings.volume_compact);
        rt.key(Key::Escape.into());
        rt.frame(0.45);
        assert!(!rt.state.settings_ui.is_open() && rt.state.island.expanded);
        assert!(
            rt.find("volume").is_some()
                && rt.find("dock-vol-fill").is_some()
                && rt.find("dock-clock").is_some()
                && rt.find("volume-pill").is_none()
        );
    }

    #[test]
    fn volume_pod_expands_on_hover_and_rubber_bands_past_bounds() {
        let mut rt = fixture((992., 558.));
        rt.state.media.volume = 100.;
        rt.frame(0.4);
        let pod_rect = |rt: &Runtime<Player>| {
            rt.elements()
                .iter()
                .find(|e| e.key.as_deref() == Some("volume-pod"))
                .unwrap()
                .rect
        };
        let collapsed = pod_rect(&rt);
        let order = rt.find("play-order").unwrap();
        assert!(order.0 < rt.find("prev-video").unwrap().0);
        assert!(rt.find("dock-clock").is_some());
        // Hovering the volume pill expands it into the full-capsule liquid-fill style and hides the adjacent clock.
        let (px, py) = rt.find("volume-pill").unwrap();
        rt.pointer_move(px, py);
        rt.frame(0.5);
        assert!(
            rt.state.island.volume_expanded
                && rt.find("volume").is_some()
                && rt.find("dock-vol-fill").is_some()
                && rt.find("dock-clock").is_none()
        );
        let expanded = pod_rect(&rt);
        assert!(
            expanded[2] > collapsed[2] + 60.,
            "expected volume pod to expand: {collapsed:?} -> {expanded:?}"
        );
        // Dragging past 100% rubber-bands the volume pod and snaps back on release.
        let (vx, vy) = rt.find("volume").unwrap();
        rt.pointer_down(vx + 36., vy);
        rt.frame(0.3);
        rt.pointer_move(vx + 110., vy);
        rt.frame(0.3);
        let pulled_high = pod_rect(&rt);
        assert_eq!(rt.find("play-order").unwrap(), order);
        assert!(pulled_high[0] + pulled_high[2] < order.0 - 18.);
        assert!(rt.state.island.volume_stretch > 0.3);
        assert!(
            pulled_high[2] > expanded[2] + 3. && pulled_high[3] < expanded[3] - 0.5,
            "expected rubber-band stretch on volume pod: {expanded:?} -> {pulled_high:?}"
        );
        rt.pointer_up(vx + 110., vy);
        rt.frame(0.95);
        assert_eq!(rt.state.island.volume_stretch, 0.);
        // Leaving hover collapses volume pod smoothly and restores the adjacent clock.
        rt.pointer_move(496., 520.);
        rt.frame(0.5);
        assert!(
            !rt.state.island.volume_expanded
                && rt.find("volume-pill").is_some()
                && rt.find("dock-clock").is_some()
        );
    }

    #[test]
    fn collapsing_after_expanded_speed_or_volume_change_never_replays_toast_on_mini_island() {
        let mut rt = fixture((992., 558.));
        rt.frame(0.2);
        // Adjust speed from the expanded dock's flyout, then leave the dock immediately.
        tap(&mut rt, "speed");
        rt.frame(0.2);
        tap(&mut rt, "speed-1.25");
        assert!(matches!(rt.state.toast, Some((Feedback::Speed(_), _))));
        rt.pointer_move(496., 220.);
        rt.frame(0.1);
        rt.frame(0.35);
        assert!(
            !rt.state.island.expanded
                && rt.state.toast.is_none()
                && rt.find("live-speed").is_none()
                && rt.find("mini-name").is_some(),
            "collapsing after speed change replayed stale speed pill"
        );

        // Same when adjusting speed via keyboard while expanded, then leaving.
        rt.pointer_move(496., 520.);
        rt.frame(0.2);
        assert!(rt.state.island.expanded);
        rt.key(Key::Text("]".into()).into());
        rt.frame(0.05);
        rt.pointer_move(496., 220.);
        rt.frame(0.1);
        rt.frame(0.35);
        assert!(
            !rt.state.island.expanded
                && rt.state.toast.is_none()
                && rt.find("live-speed").is_none()
                && rt.find("mini-name").is_some()
        );

        // Same when adjusting volume while expanded, then leaving.
        rt.pointer_move(496., 520.);
        rt.frame(0.2);
        rt.key(Key::Up.into());
        rt.frame(0.05);
        rt.pointer_move(496., 220.);
        rt.frame(0.1);
        rt.frame(0.35);
        assert!(
            !rt.state.island.expanded
                && rt.state.toast.is_none()
                && rt.find("live-volume").is_none()
                && rt.find("mini-name").is_some()
        );
    }

    #[test]
    fn opening_video_starts_collapsed_and_space_when_hidden_stays_quiet() {
        let dir = std::env::temp_dir().join(format!("ktp-open-state-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let clip = dir.join("sample.mp4");
        std::fs::write(&clip, b"0000").unwrap();

        let mut rt = window(Player::new(None), (992., 558.));
        rt.update(|s, _| {
            s.ready = true;
            s.library.record_recent(&clip, 0., 60.);
        });
        rt.frame(0.1);
        tap(&mut rt, "tab-recent");
        rt.frame(0.2);
        tap(&mut rt, "recent-0");
        assert!(
            rt.state.media.file.is_some() && !rt.state.island.expanded,
            "clicking a video from Home should start in the collapsed mini island"
        );
        // Simulate playback becoming loaded -> mini island displays without jumping to full dock.
        rt.update(|s, tx| {
            let mut snap = s.media.clone();
            snap.phase = ktp_core::Phase::Playing;
            snap.duration = 60.;
            s.update_playback(snap, tx);
        });
        rt.frame(0.2);
        assert!(rt.find("mini").is_some() && !rt.state.island.expanded);

        // Let overlays auto-hide, then press Space -> wakes ONLY the quiet mini island (no titlebar).
        rt.frame(3.0);
        rt.frame(0.25);
        assert!(rt.find("dock").is_none() && rt.find("titlebar").is_none());
        rt.key(Key::Text(" ".into()).into());
        rt.update(|s, tx| {
            let mut snap = s.media.clone();
            snap.phase = ktp_core::Phase::Paused;
            s.update_playback(snap, tx);
        });
        rt.frame(0.1);
        assert!(
            rt.find("mini").is_some()
                && rt.find("paused").is_some()
                && rt.find("titlebar").is_none(),
            "Space while hidden should wake only the bottom mini island"
        );

        // Hiding while a collapse timer is pending must clear the timer so a quick bottom tap stays expanded.
        rt.pointer_move(496., 520.);
        rt.frame(0.1);
        assert!(rt.state.island.expanded);
        rt.pointer_move(496., 220.);
        rt.frame(0.05);
        tap(&mut rt, "screen");
        rt.frame(0.25);
        assert!(matches!(rt.state.controls, crate::Controls::Hidden));
        // Move to the bottom island zone (real pointer travel) and wait past the old collapse deadline.
        rt.pointer_move(496., 520.);
        rt.frame(0.1);
        rt.frame(0.4);
        assert!(
            rt.state.island.expanded && rt.find("seek").is_some(),
            "stale collapse timer should not collapse a newly expanded dock"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn archives_and_non_media_files_are_rejected_strictly() {
        let dir = std::env::temp_dir().join(format!("ktp-archive-check-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let zip_file = dir.join("movie.zip");
        std::fs::write(&zip_file, b"PK\x03\x04fake-zip-payload").unwrap();
        let disguised_mp4 = dir.join("disguised.mp4");
        std::fs::write(&disguised_mp4, b"PK\x03\x04disguised-zip-inside-mp4").unwrap();
        let rar_file = dir.join("episode.rar");
        std::fs::write(&rar_file, b"Rar!\x1a\x07\x01\x00fake-rar").unwrap();
        let txt_file = dir.join("readme.txt");
        std::fs::write(&txt_file, b"plain text").unwrap();

        let mut rt = window(Player::new(None), (992., 558.));
        for bad in [&zip_file, &disguised_mp4, &rar_file, &txt_file] {
            rt.drop_files(vec![bad.clone()], Some((400., 280.)));
            rt.frame(0.1);
            assert!(
                rt.state.media.file.is_none()
                    && rt.state.engine.is_none()
                    && rt.state.library.recent.is_empty(),
                "should reject non-media/archive file: {bad:?}"
            );
            assert!(rt.state.error.is_some() && rt.state.toast.is_some());
        }
        // CLI launch with an archive must also refuse to enter Opening.
        let cli_player = Player::new(Some(zip_file.clone()));
        assert!(cli_player.media.file.is_none() && cli_player.error.is_some());

        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn captions_clear_the_dock() {
        for (w, h) in [(400., 280.), (992., 558.), (1920., 1080.), (3840., 2160.)] {
            let y = subtitle_position(w, h, true) as f32 * h / 100.;
            assert!(y <= dock_top(w, h) - FILE_RISE - 9.);
            let mini_y = subtitle_position(w, h, false) as f32 * h / 100.;
            assert!(
                mini_y > y && mini_y <= transport::mini_top(w, h) - 9.,
                "{w}x{h}: expanded={y}, mini={mini_y}, mini_top={}",
                transport::mini_top(w, h)
            );
        }
    }

    #[test]
    fn hidden_ignores_micro_jitter_and_quiet_telemetry_keeps_titlebar_hidden() {
        let mut rt = fixture((992., 558.));
        rt.pointer_move(496., 280.);
        rt.frame(0.05);
        rt.frame(3.);
        assert!(rt.find("dock").is_none() && rt.find("titlebar").is_none());
        // A 7pt micro-jitter while completely hidden must not wake overlays.
        rt.pointer_move(502., 283.);
        rt.frame(0.1);
        assert!(rt.find("dock").is_none() && rt.find("titlebar").is_none());
        // Quiet telemetry via keyboard or wheel wakes only the bottom mini island.
        rt.key(Key::Right.into());
        rt.frame(0.1);
        assert!(rt.find("mini").is_some() && rt.find("live-jump").is_some());
        assert!(rt.find("titlebar").is_none());
        rt.wheel_event(rune::WheelEvent::new(0., 48.).at(496., 280.).notch(true));
        rt.frame(0.1);
        assert!(rt.find("live-volume").is_some() && rt.find("titlebar").is_none());
        // A deliberate pointer move restores full chrome including the titlebar.
        rt.pointer_move(560., 280.);
        rt.frame(0.1);
        assert!(rt.find("titlebar").is_some());
    }

    #[test]
    fn bottom_tap_from_hidden_expands_dock_directly() {
        let mut rt = fixture((992., 558.));
        // Park pointer in the middle of the frame, let overlays auto-hide, then click in place.
        rt.pointer_move(496., 220.);
        rt.frame(0.05);
        rt.frame(3.);
        rt.frame(0.25);
        assert!(rt.find("dock").is_none());
        rt.pointer_down(496., 220.);
        rt.pointer_up(496., 220.);
        rt.frame(0.1);
        rt.frame(0.2);
        assert!(rt.find("mini").is_some() && !rt.state.island.expanded);
        // Park pointer in the bottom island zone, let overlays auto-hide, then click in place -> expands directly.
        rt.pointer_move(496., 520.);
        rt.frame(0.1);
        rt.frame(3.);
        rt.frame(0.25);
        assert!(rt.find("dock").is_none());
        rt.pointer_down(496., 520.);
        rt.pointer_up(496., 520.);
        rt.frame(0.1);
        rt.frame(0.2);
        assert!(rt.state.island.expanded && rt.find("seek").is_some());
    }

    #[test]
    fn vertical_fine_scrubbing_scales_precision_without_jumping() {
        let mut rt = fixture((992., 558.));
        rt.state.media.duration = 7200.;
        rt.state.media.time = 3600.;
        rt.frame(0.1);
        let (x, y) = rt.find("seek").unwrap();
        rt.pointer_down(x, y);
        rt.frame(0.05);
        let start_time = rt.state.scrub.unwrap().time;
        // Pull upward 110pt into Quarter (0.25x) fine-scrubbing zone without horizontal move -> no jump.
        rt.pointer_move(x, y - 110.);
        rt.frame(0.05);
        let sc_still = rt.state.scrub.unwrap();
        assert_eq!(sc_still.precision, crate::island::ScrubPrecision::Quarter);
        assert!((sc_still.time - start_time).abs() < 0.01);
        let joined: String = rt
            .elements()
            .iter()
            .filter_map(|e| e.text.as_deref())
            .collect::<Vec<_>>()
            .join(" ");
        assert!(
            joined.contains("精调 0.25×"),
            "missing fine badge: {joined}"
        );
        // Horizontal drag in 0.25x zone moves at 1/4 of normal rate.
        let normal_delta = 80. / (transport::width(992.) - 44. - 12.) as f64 * 7200.;
        rt.pointer_move(x + 80., y - 110.);
        rt.frame(0.05);
        let moved = rt.state.scrub.unwrap().time - start_time;
        assert!(
            (moved - normal_delta * 0.25).abs() < 1.0,
            "expected ~{}, got {moved}",
            normal_delta * 0.25
        );
        // Pulling higher into 0.1x Fine zone scales further without any discontinuity.
        let before_fine = rt.state.scrub.unwrap().time;
        rt.pointer_move(x + 160., y - 180.);
        rt.frame(0.05);
        let fine_moved = rt.state.scrub.unwrap().time - before_fine;
        assert_eq!(
            rt.state.scrub.unwrap().precision,
            crate::island::ScrubPrecision::Fine
        );
        assert!(
            (fine_moved - normal_delta * 0.1).abs() < 1.0,
            "expected ~{}, got {fine_moved}",
            normal_delta * 0.1
        );
        rt.pointer_up(x + 160., y - 180.);
        rt.frame(0.05);
        assert!(rt.state.scrub.is_none());
    }
    #[test]
    fn sliding_hover_plate_glides_across_row_and_column_button_groups() {
        // Horizontal row with mixed widths: dock-search (36) -> speed (50) -> subs (36)
        let mut rt = fixture((992., 558.));
        rt.frame(0.3);
        let (cx, cy) = rt.find("dock-search").unwrap();
        let (sx, sy) = rt.find("speed").unwrap();
        let (tx, ty) = rt.find("subs").unwrap();
        let plate_rect = |rt: &Runtime<Player>, key: &str| {
            rt.elements()
                .iter()
                .find(|e| e.key.as_deref() == Some(key))
                .map(|e| e.rect)
        };
        rt.pointer_move(cx, cy);
        rt.frame(0.05);
        rt.frame(0.3);
        let at_chap = plate_rect(&rt, "transport-right-hover").unwrap();
        assert!((at_chap[2] - 36.).abs() < 1.);
        rt.pointer_move(sx, sy);
        rt.frame(0.06);
        let mid_glide = plate_rect(&rt, "transport-right-hover").unwrap();
        rt.frame(0.35);
        let at_speed = plate_rect(&rt, "transport-right-hover").unwrap();
        assert!(
            at_chap[0] < mid_glide[0] && mid_glide[0] < at_speed[0],
            "expected smooth horizontal slide: {at_chap:?} -> {mid_glide:?} -> {at_speed:?}"
        );
        assert!((at_speed[2] - 50.).abs() < 1.);
        rt.pointer_move(tx, ty);
        rt.frame(0.35);
        let at_subs = plate_rect(&rt, "transport-right-hover").unwrap();
        assert!(at_subs[0] > at_speed[0] && (at_subs[2] - 36.).abs() < 1.);
        // Leaving the button row fades out the plate.
        rt.pointer_move(496., 200.);
        rt.frame(0.3);
        assert!(plate_rect(&rt, "transport-right-hover").is_none());

        // Vertical column: flyout speed options slide smoothly downward.
        rt.pointer_move(sx, sy);
        rt.frame(0.1);
        tap(&mut rt, "speed");
        rt.frame(0.25);
        let (r0x, r0y) = rt.find("speed-0.5").unwrap();
        let (r1x, r1y) = rt.find("speed-2").unwrap();
        rt.pointer_move(r0x, r0y);
        rt.frame(0.3);
        let at_top = plate_rect(&rt, "flyout-hover").unwrap();
        rt.pointer_move(r1x, r1y);
        rt.frame(0.06);
        let mid_col = plate_rect(&rt, "flyout-hover").unwrap();
        rt.frame(0.35);
        let at_bot = plate_rect(&rt, "flyout-hover").unwrap();
        assert!(
            at_top[1] < mid_col[1] && mid_col[1] < at_bot[1],
            "expected smooth vertical slide: {at_top:?} -> {mid_col:?} -> {at_bot:?}"
        );
    }

    #[test]
    fn animated_island_icons_reflect_volume_waves_jump_impulse_and_speed_gears() {
        // 1. Apple-style progressive volume waves (1 -> 2 -> 3) and mute cross at 0% or muted.
        let mut rt = fixture((992., 558.));
        rt.update(|s, tx| s.change_volume(0., tx));
        rt.frame(0.1);
        let texts = |rt: &Runtime<Player>| -> String {
            rt.elements()
                .iter()
                .filter_map(|e| e.text.as_deref())
                .collect::<Vec<_>>()
                .join(" ")
        };
        assert!(rt.find("vol-cone").is_some());
        assert!(rt.find("vol-wave-1").is_none() && rt.find("vol-mute-x").is_some());
        let zero_expanded = texts(&rt);
        assert!(
            zero_expanded.contains("静音") && !zero_expanded.contains("0%"),
            "0% in expanded dock should show 静音 instead of 0%: {zero_expanded}"
        );
        // Collapsed mini island at 0% also shows 静音 + mute icon.
        rt.pointer_move(496., 220.);
        rt.frame(0.1);
        rt.frame(0.4);
        rt.update(|s, tx| s.change_volume(0., tx));
        rt.frame(0.1);
        let zero_mini = texts(&rt);
        assert!(
            rt.find("live-volume").is_some()
                && rt.find("vol-mute-x").is_some()
                && zero_mini.contains("静音")
                && !zero_mini.contains("0%"),
            "0% on collapsed island should show 静音 instead of 0%: {zero_mini}"
        );
        rt.pointer_move(496., 520.);
        rt.frame(0.1);

        rt.update(|s, tx| s.change_volume(20., tx));
        rt.frame(0.1);
        assert!(
            rt.find("vol-wave-1").is_some()
                && rt.find("vol-wave-2").is_none()
                && rt.find("vol-mute-x").is_none()
        );

        rt.update(|s, tx| s.change_volume(50., tx));
        rt.frame(0.1);
        assert!(
            rt.find("vol-wave-1").is_some()
                && rt.find("vol-wave-2").is_some()
                && rt.find("vol-wave-3").is_none()
        );

        rt.update(|s, tx| s.change_volume(85., tx));
        rt.frame(0.1);
        assert!(rt.find("vol-wave-3").is_some());

        rt.key(Key::Text("m".into()).into());
        rt.frame(0.1);
        assert!(rt.find("vol-mute-x").is_some() && rt.find("vol-wave-1").is_none());

        // 2. Only the arrow pointing in the direction of travel receives an impulse.
        rt.key(Key::Right.into());
        rt.frame(0.04);
        assert_eq!(rt.state.island.jump_impulse, 1.);
        assert!(rt.find("jump-arrow").is_some() && rt.find("jump-step").is_some());
        rt.frame(0.2);
        assert_eq!(rt.state.island.jump_impulse, 0.);
        rt.key(Key::Left.into());
        rt.frame(0.04);
        assert_eq!(rt.state.island.jump_impulse, -1.);

        // 3. Speedometer gauge needle maps every gear monotonically with 1.0x straight up (0°).
        assert_eq!(motion_icons::speed_angle_deg(0.5), -110.);
        assert_eq!(motion_icons::speed_angle_deg(0.75), -55.);
        assert_eq!(motion_icons::speed_angle_deg(1.0), 0.);
        assert_eq!(motion_icons::speed_angle_deg(1.25), 37.);
        assert_eq!(motion_icons::speed_angle_deg(1.5), 74.);
        assert_eq!(motion_icons::speed_angle_deg(2.0), 110.);
        // On collapsed mini island, speed stepping shows the animated speedometer gauge.
        rt.pointer_move(496., 220.);
        rt.frame(0.1);
        rt.frame(0.45);
        rt.key(Key::Text("]".into()).into());
        rt.frame(0.1);
        assert!(
            rt.find("speed-dial").is_some()
                && rt.find("speed-fill").is_some()
                && rt.find("speed-needle").is_some()
                && rt.find("speed-hub").is_some()
        );
    }

    #[test]
    fn home_centered_list_supports_recent_linked_folders_and_sliding_hover() {
        let dir = std::env::temp_dir().join(format!("ktp-home-ui-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let clip_a = dir.join("01_Intro.mp4");
        let clip_b = dir.join("02_Demo.mkv");
        std::fs::write(&clip_a, b"aaaa").unwrap();
        std::fs::write(&clip_b, b"bbbbbbbb").unwrap();

        let mut rt = window(Player::new(None), (992., 558.));
        assert!(rt.find("home-hero-header").is_some());
        // Window caption trio has no sliding hover plate.
        let (mx, my) = rt.find("min").unwrap();
        rt.pointer_move(mx, my);
        rt.frame(0.1);
        assert!(rt.find("header-win-hover").is_none());

        // Seed recent history, open the Recent drawer, and verify sliding vertical hover plate.
        rt.update(|s, _| {
            s.library.record_recent(&clip_a, 12., 120.);
            s.library.record_recent(&clip_b, 45., 300.);
        });
        rt.frame(0.1);
        tap(&mut rt, "tab-recent");
        rt.frame(0.3);
        assert!(rt.find("recent-0").is_some() && rt.find("recent-1").is_some());
        let (r0x, r0y) = rt.find("recent-0").unwrap();
        let (r1x, r1y) = rt.find("recent-1").unwrap();
        rt.pointer_move(r0x, r0y);
        rt.frame(0.25);
        let at_r0 = rt
            .elements()
            .iter()
            .find(|e| e.key.as_deref() == Some("home-list-hover"))
            .unwrap()
            .rect;
        rt.pointer_move(r1x, r1y);
        rt.frame(0.06);
        let mid = rt
            .elements()
            .iter()
            .find(|e| e.key.as_deref() == Some("home-list-hover"))
            .unwrap()
            .rect;
        rt.frame(0.3);
        let at_r1 = rt
            .elements()
            .iter()
            .find(|e| e.key.as_deref() == Some("home-list-hover"))
            .unwrap()
            .rect;
        assert!(at_r0[1] < mid[1] && mid[1] < at_r1[1]);

        // Pin "+ 新建" and click it inside the Home search bar to open the Create Playlist drawer.
        rt.update(|s, tx| {
            s.settings.home_pinned_actions.new_playlist = true;
            tx.animated();
        });
        rt.frame(0.2);
        tap(&mut rt, "welcome-new-playlist");
        rt.frame(0.3);
        assert!(rt.find("playlist-modal").is_some());
        tap(&mut rt, "playlist-name-input");
        rt.key(Key::Text("我的影单".into()).into());
        rt.frame(0.1);
        // Add a local folder source inside the modal.
        tap(&mut rt, "playlist-add-source");
        assert!(rt.file_dialog().is_some());
        rt.resolve_file_dialog(Some(dir.clone())).unwrap();
        rt.frame(0.2);
        assert!(rt.find("draft-folder-0").is_some());
        // Switch source kind to Stream URL directly via the 3-way segmented bar.
        tap(&mut rt, "source-kind-stream");
        rt.frame(0.2);
        tap(&mut rt, "playlist-url-input");
        rt.key(Key::Text("https://cdn.example.com/live/demo.m3u8".into()).into());
        rt.frame(0.1);
        tap(&mut rt, "playlist-add-url");
        rt.frame(0.2);
        assert!(rt.find("draft-file-0").is_some());
        // Confirm creation -> modal closes and Playlist drawer opens with stream + folder items.
        tap(&mut rt, "confirm-playlist-modal");
        rt.frame(0.3);
        assert!(rt.find("playlist-modal").is_none());
        assert_eq!(rt.state.library.playlists.len(), 1);
        assert_eq!(rt.state.library.playlists[0].name, "我的影单");
        assert!(
            rt.find("playlist-item-0").is_some()
                && rt.find("playlist-item-1").is_some()
                && rt.find("playlist-item-2").is_some()
        );
        // Drawer header offers "管理来源" to edit the active playlist.
        tap(&mut rt, "edit-playlist");
        rt.frame(0.3);
        assert!(
            rt.find("playlist-modal").is_some()
                && rt.state.playlist_modal.as_ref().unwrap().editing == Some(0)
        );
        tap(&mut rt, "cancel-playlist-modal");
        rt.frame(0.3);

        // Create a second playlist from the dropdown menu.
        let second = dir.join("电影原声");
        std::fs::create_dir(&second).unwrap();
        std::fs::write(second.join("原声带.FLAC"), b"audio").unwrap();
        tap(&mut rt, "source-caret");
        rt.frame(0.3);
        tap(&mut rt, "source-add-playlist");
        rt.frame(0.3);
        tap(&mut rt, "playlist-add-source");
        rt.resolve_file_dialog(Some(second)).unwrap();
        rt.frame(0.2);
        tap(&mut rt, "confirm-playlist-modal");
        rt.frame(0.4);
        assert_eq!(rt.state.library.selected_playlist_index(), Some(1));
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.text.as_deref() == Some("原声带.FLAC"))
        );
        tap(&mut rt, "source-caret");
        rt.frame(0.3);
        tap(&mut rt, "source-playlist-0");
        rt.frame(0.4);
        assert!(rt.find("playlist-item-2").is_some());

        // Giant Omnibox Search Everything matches across ALL playlists & media simultaneously!
        tap(&mut rt, "home-search");
        rt.key(Key::Text("DEMO .mkv".into()).into());
        rt.frame(0.2);
        assert!(rt.find("home-omni-results").is_some() && rt.find("omni-hit-0").is_some());
        tap(&mut rt, "clear-home-search");
        rt.frame(0.2);
        assert!(rt.find("playlist-item-0").is_some());

        // Switching to the Recent drawer works cleanly while the playlist selection is remembered.
        tap(&mut rt, "source-picker");
        rt.frame(0.2);
        tap(&mut rt, "tab-recent");
        rt.frame(0.2);
        assert!(rt.find("recent-0").is_some());
        assert_eq!(rt.state.library.selected_playlist_index(), Some(0));
        assert!(rt.state.home_search.text.is_empty());

        // Re-opening Playlist drawer & switcher dropdown supports switching & deleting.
        tap(&mut rt, "tab-recent");
        rt.frame(0.2);
        tap(&mut rt, "source-picker");
        rt.frame(0.2);
        tap(&mut rt, "source-caret");
        rt.frame(0.2);
        assert!(rt.find("source-dropdown").is_some() && rt.find("source-playlist-0").is_some());
        tap(&mut rt, "source-playlist-0");
        rt.frame(0.2);
        assert!(rt.find("source-dropdown").is_none() && rt.find("playlist-item-0").is_some());

        tap(&mut rt, "source-caret");
        rt.frame(0.2);
        tap(&mut rt, "remove-playlist-1");
        rt.frame(0.3);
        assert_eq!(rt.state.library.playlists.len(), 1);
        tap(&mut rt, "remove-playlist-0");
        rt.frame(0.2);
        assert!(rt.state.library.playlists.is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn progress_labels() {
        assert_eq!(super::clock(59.8), "00:59");
        assert_eq!(super::clock(3600.), "1:00:00");
        assert_eq!(super::clock(6618.), "1:50:18");
    }

    #[test]
    fn expanded_order_feedback_tracks_the_latest_selection_then_restores_the_filename() {
        use crate::settings::PlayOrder;
        for (w, h) in [
            (400., 280.),
            (628., 380.),
            (720., 440.),
            (992., 558.),
            (1920., 1080.),
        ] {
            let mut rt = fixture((w, h));
            rt.set_full_screen(w > 1500.);
            rt.update(|s, _| s.settings.motion = w != 628.);
            rt.frame(0.5);
            let (x, y) = rt.find("file-info").unwrap();
            for (order, glyph) in [
                (PlayOrder::LoopAll, "order-loop-all"),
                (PlayOrder::LoopOne, "order-loop-one"),
                (PlayOrder::Shuffle, "order-shuffle"),
                (PlayOrder::Sequential, "order-seq"),
            ] {
                tap(&mut rt, "play-order");
                rt.frame(0.23);
                assert_eq!(rt.state.settings.play_order, order, "width {w}");
                assert!(rt.find("file-info").is_none() && rt.find("seek").is_some());
                let (cx, cy) = rt.find("live-order").unwrap();
                assert!((cx - w * 0.5).abs() < 1. && (cy - y).abs() < 1.);
                let els = rt.elements();
                assert!(
                    els.iter()
                        .any(|el| el.text.as_deref() == Some(order.label()))
                );
                assert_eq!(
                    els.iter()
                        .filter(|el| el.key.as_deref() == Some(glyph))
                        .count(),
                    2
                );
            }
            rt.frame(1.3);
            assert!(rt.find("live-order").is_none() && rt.find("file-info").is_some());
            assert!((rt.find("file-info").unwrap().0 - x).abs() < 1.);
            let (sx, sy) = rt.find("seek").unwrap();
            rt.pointer_move(sx, sy);
            rt.frame(0.2);
            rt.key(Key::Text("l".into()).into());
            rt.frame(0.2);
            assert!(rt.find("live-order").is_some() && rt.find("preview").is_none());
            rt.frame(1.25);
            assert!(rt.find("live-order").is_none() && rt.find("preview").is_some());
        }
    }

    #[test]
    fn playback_queue_prev_next_order_auto_advance_and_ab_loop() {
        use crate::settings::PlayOrder;
        let dir = std::env::temp_dir().join(format!("ktp-queue-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let a = dir.join("01_First.mp4");
        let b = dir.join("02_Second.mp4");
        let c = dir.join("03_Third.mp4");
        for f in [&a, &b, &c] {
            std::fs::write(f, b"0000").unwrap();
        }

        let mut rt = fixture((992., 558.));
        rt.update(|s, _| {
            s.ready = true;
            s.queue.items = vec![a.clone(), b.clone(), c.clone()];
            s.queue.index = 0;
            s.queue.label = Some("剧集".into());
            s.media.file = Some(a.clone().into());
            s.media.phase = ktp_core::Phase::Playing;
            s.media.duration = 120.;
            s.media.time = 10.;
        });
        rt.frame(0.2);
        assert!(
            rt.find("prev-video").is_some()
                && rt.find("next-video").is_some()
                && rt.find("play-order").is_some()
                && rt.find("pip").is_some()
        );

        // Next button advances queue and shows live-track pill with directional impulse.
        tap(&mut rt, "next-video");
        rt.frame(0.05);
        assert_eq!(rt.state.queue.index, 1);
        assert_eq!(rt.state.name(), "02_Second.mp4");
        assert!(rt.find("live-track").is_some());

        // Simulate loaded on track 2, then press Prev key (PageUp) -> returns to track 1.
        rt.update(|s, _| {
            s.media.phase = ktp_core::Phase::Playing;
            s.media.duration = 120.;
            s.media.time = 10.;
        });
        rt.frame(0.1);
        rt.key(Key::PageUp.into());
        rt.frame(0.05);
        assert_eq!(rt.state.queue.index, 0);
        assert_eq!(rt.state.name(), "01_First.mp4");

        // Cycle PlayOrder via dock button (Sequential -> LoopAll -> LoopOne -> Shuffle).
        rt.update(|s, _| {
            s.media.phase = ktp_core::Phase::Playing;
            s.media.duration = 120.;
            s.media.time = 10.;
        });
        rt.frame(0.1);
        tap(&mut rt, "play-order");
        assert_eq!(rt.state.settings.play_order, PlayOrder::LoopAll);
        assert!(rt.find("live-order").is_some() && rt.find("file-info").is_none());
        // On collapsed mini island, L key shows the animated live-order island pill.
        rt.pointer_move(496., 220.);
        rt.frame(0.1);
        rt.frame(0.45);
        rt.key(Key::Text("l".into()).into());
        rt.frame(0.1);
        assert_eq!(rt.state.settings.play_order, PlayOrder::LoopOne);
        assert!(rt.find("live-order").is_some() && rt.find("order-loop-one").is_some());

        // Switch to Shuffle and verify auto-advance on Phase::Ended picks a different video.
        rt.key(Key::Text("l".into()).into());
        rt.frame(0.1);
        assert_eq!(rt.state.settings.play_order, PlayOrder::Shuffle);
        rt.update(|s, tx| {
            let mut snap = s.media.clone();
            snap.phase = ktp_core::Phase::Ended;
            snap.time = 120.;
            s.update_playback(snap, tx);
        });
        rt.frame(0.1);
        assert_ne!(rt.state.queue.index, 0, "shuffle should advance to another track");

        // Rotate, FrameStep, and A-B loop each render expressive Dynamic Island feedback.
        rt.update(|s, _| {
            s.media.phase = ktp_core::Phase::Playing;
            s.media.duration = 120.;
            s.media.time = 15.;
        });
        rt.frame(0.1);
        rt.key(Key::Text("r".into()).into());
        rt.frame(0.1);
        assert_eq!(rt.state.rotation, 90);
        assert!(rt.find("live-rotate").is_some());

        rt.key(Key::Text(".".into()).into());
        rt.frame(0.1);
        assert!(rt.find("live-step").is_some());

        rt.key(Key::Text("a".into()).into());
        rt.frame(0.1);
        assert!(matches!(rt.state.ab_loop, crate::AbLoop::PointA(_)));
        assert!(rt.find("live-ab").is_some());
        rt.state.media.time = 35.;
        rt.key(Key::Text("a".into()).into());
        rt.frame(0.1);
        assert!(matches!(rt.state.ab_loop, crate::AbLoop::Range { .. }));
        rt.key(Key::Text("a".into()).into());
        rt.frame(0.1);
        assert_eq!(rt.state.ab_loop, crate::AbLoop::Off);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pip_volume_uses_the_entire_island_and_releases_controls_after_hover() {
        for (size, compact) in [((420., 236.), true), ((256., 144.), false)] {
            let mut rt = fixture(size);
            rt.update(|s, tx| {
                s.settings.volume_compact = compact;
                s.enter_mini(tx);
                s.expand(tx);
                s.toast = None;
            });
            rt.frame(0.5);
            let play = rt.find("pip-play").unwrap();
            let (x, y) = rt.find("pip-mute").unwrap();
            rt.pointer_move(x, y);
            rt.frame(0.06);
            assert!(rt.find("pip-volume-fill").is_some() && rt.find("pip-controls").is_none());
            rt.frame(0.35);
            assert_eq!(rt.find("pip-mute").unwrap(), (x, y));
            tap(&mut rt, "pip-mute");
            assert!(rt.state.media.muted);
            let (mid, y) = rt.find("pip-volume").unwrap();
            assert_eq!((mid, y), play);
            rt.pointer_down(x, y);
            rt.pointer_move(mid, y);
            rt.frame(0.1);
            assert!(rt.state.adjusting_volume);
            rt.pointer_up(mid, y);
            rt.frame(0.1);
            assert!(!rt.state.media.muted && (rt.state.media.volume - 50.).abs() < 2.);
            rt.pointer_move(mid, y);
            rt.frame(1.4);
            assert!(rt.find("pip-volume").is_some());
            rt.pointer_down(mid, y);
            rt.frame(0.1);
            assert!(rt.state.adjusting_volume && !rt.state.media.muted);
            assert!((rt.state.media.volume - 50.).abs() < 2.);
            rt.pointer_move(mid + 120., y);
            rt.frame(0.5);
            assert_eq!(rt.state.media.volume, 100.);
            assert!(rt.find("pip-volume").is_some());
            rt.pointer_up(mid, y);
            rt.frame(0.1);
            assert!(!rt.state.adjusting_volume);
            let before = rt.state.media.volume;
            rt.wheel_event(rune::WheelEvent::new(0., 48.).at(mid, y).notch(true));
            rt.frame(0.1);
            assert!(rt.state.media.volume > before);
            assert!(rt.find("pip-volume").is_some());
            rt.pointer_move(mid, y - 26.);
            rt.frame(0.6);
            rt.frame(0.3);
            assert!(rt.find("pip-volume").is_none());
            assert!(rt.find("pip-controls").is_some() && rt.find("pip-order").is_some());
        }
    }

    #[test]
    fn failed_mini_queue_item_restores_home_on_eof_and_manual_skip() {
        for (current, broken) in [("film.mp4", "bad.mp3"), ("song.flac", "bad.mp4")] {
            for automatic in [true, false] {
                let mut rt = fixture((992., 558.));
                rt.update(|s, tx| {
                    s.ready = true;
                    s.settings.play_order = crate::PlayOrder::Sequential;
                    s.settings.online_lyrics = false;
                    s.media.file = Some(std::path::Path::new(current).into());
                    s.queue.items = vec![current.into(), broken.into()];
                    s.enter_mini(tx);
                });
                rt.frame(0.4);
                let mode = rt.state.mini_mode;
                assert!(rt.state.is_mini());
                rt.update(|s, tx| {
                    if automatic {
                        let mut ended = s.media.clone();
                        ended.phase = ktp_core::Phase::Ended;
                        s.update_playback(ended, tx);
                    } else {
                        s.next_video(tx);
                    }
                    assert_eq!(s.media.phase, ktp_core::Phase::Opening);
                    assert_eq!(s.mini_mode, mode);
                    assert_eq!(s.queue.index, 1);
                    s.update_playback(ktp_core::Snapshot {
                        phase: ktp_core::Phase::Failed("invalid stream".into()),
                        ..Default::default()
                    }, tx);
                });
                rt.frame(0.1);
                let s = &rt.state;
                assert!(s.showing_home() && s.media.file.is_none() && s.error.is_some());
                assert!(!s.is_mini() && !s.pip && !s.main_window_mini_shaped);
                assert!(s.pip_restore.is_none());
                assert!(rt.find("home-search-box").is_some() && rt.find("screen").is_none());
            }
        }
    }

    #[test]
    fn pip_controls_land_inside_the_first_resized_frame() {
        let mut rt = fixture((992., 558.));
        rt.update(|s, tx| {
            s.settings.motion = true;
            s.enter_mini(tx);
        });
        rt.frame(0.016);
        rt.set_viewport((420., 236.), 1.);
        rt.frame(0.016);
        let (x, y) = rt.find("pip-island-surface").unwrap();
        assert!((x - 210.).abs() < 1. && (200.0..215.0).contains(&y), "island at {x}, {y}");
        let (x, y) = rt.find("pip-close").unwrap();
        assert!(x > 370. && x < 420. && y < 40.);
    }

    #[test]
    fn pip_can_return_home_or_go_fullscreen_immediately_with_motion_enabled() {
        let mut rt = fixture((992., 558.));
        rt.update(|s, tx| {
            s.settings.motion = true;
            s.enter_mini(tx);
            assert!(s.pip);
            s.queue.items = vec!["video.mkv".into(), "archive.zip".into()];
            s.open_queue_index(1, None, tx);
        });
        assert!(rt.state.showing_home() && rt.state.error.is_some());
        assert!(!rt.state.is_mini() && rt.state.pip_restore.is_none());

        let mut rt = fixture((992., 558.));
        rt.update(|s, tx| {
            s.settings.motion = true;
            s.enter_mini(tx);
        });
        rt.key(Key::Text("f".into()).into());
        rt.frame(0.01);
        assert!(!rt.state.is_mini() && rt.state.pip_restore.is_none());
        assert!(rt.take_full_screen_request().is_some());
    }

    #[test]
    fn picture_in_picture_lives_in_titlebar_and_uses_island_centric_controls() {
        let mut rt = fixture((992., 558.));
        rt.state.media.video = Some(ktp_core::VideoInfo {
            width: 1920,
            height: 1080,
            codec: "H264".into(),
            fps: Some(24.),
            decoder: Some("d3d11va".into()),
        });
        rt.frame(0.2);
        // PiP button lives in the top titlebar (y < 54), not duplicated in the bottom dock.
        let (_, pip_y) = rt.find("pip").unwrap();
        assert!(pip_y < 54., "expected pip in top titlebar, got y={pip_y}");

        tap(&mut rt, "pip");
        rt.frame(0.2);
        assert!(rt.state.pip && !rt.state.island.expanded);
        assert!(
            rt.find("pip-overlay").is_some()
                && rt.find("pip-island-surface").is_some()
                && rt.find("pip-live-island").is_some()
                && rt.find("live-pip").is_some()
                && rt.find("pip-controls").is_none()
                && rt.find("dock").is_none()
                && rt.find("titlebar").is_none()
        );
        // The resting PiP island keeps the file name and elapsed time.
        rt.frame(1.1);
        assert!(
            rt.find("pip-mini").is_some()
                && rt.find("pip-mini-name").is_some()
                && rt.find("pip-mini-time").is_some()
                && rt.find("pip-mini-progress").is_none()
                && rt.find("live-pip").is_none()
        );
        // One transport row below the video, window controls at the top right.
        tap(&mut rt, "pip-island-surface");
        rt.frame(0.3);
        assert!(
            rt.state.island.expanded
                && rt.find("pip-expanded").is_some()
                && rt.find("pip-sat-left").is_none()
                && rt.find("pip-sat-right").is_none()
                && rt.find("pip-seek").is_some()
                && rt.find("pip-mute").is_some()
                && rt.find("pip-order").is_some()
                && rt.find("pip-prev").is_some()
                && rt.find("pip-play").is_some()
                && rt.find("pip-next").is_some()
                && rt.find("pip-exit").is_some()
                && rt.find("pip-close").is_some()
        );
        let exit = rt.find("pip-exit").unwrap();
        let close = rt.find("pip-close").unwrap();
        assert!(exit.0 < close.0 && exit.1 < 40. && close.1 < 40.);
        let buttons = ["pip-mute", "pip-prev", "pip-play", "pip-next", "pip-order"]
            .map(|key| rt.find(key).unwrap());
        assert!(buttons.windows(2).all(|pair| pair[0].0 < pair[1].0
            && (pair[0].1 - pair[1].1).abs() <= 1.));
        // Jump feedback can borrow the island. Order and volume keep their targets.
        rt.key(Key::Right.into());
        rt.frame(0.1);
        assert!(
            rt.find("pip-live-island").is_some()
                && rt.find("live-jump").is_some()
                && rt.find("pip-controls").is_none()
        );
        rt.frame(1.1);
        assert!(rt.find("pip-controls").is_some() && rt.find("pip-live-island").is_none());
        rt.frame(0.3);
        let order = rt.state.settings.play_order;
        tap(&mut rt, "pip-order");
        rt.frame(0.1);
        assert_ne!(rt.state.settings.play_order, order);
        assert!(rt.find("pip-live-island").is_none() && rt.find("pip-controls").is_some());

        // Exiting via pip-exit returns cleanly to normal player chrome.
        tap(&mut rt, "pip-exit");
        rt.frame(0.2);
        assert!(!rt.state.pip && rt.find("pip-overlay").is_none() && rt.find("dock").is_some());
        // Keyboard P enters PiP and Esc exits PiP cleanly.
        rt.key(Key::Text("p".into()).into());
        rt.frame(0.15);
        assert!(rt.state.pip);
        rt.key(Key::Escape.into());
        rt.frame(0.15);
        assert!(!rt.state.pip);
    }

    #[test]
    fn in_player_playlist_switcher_reuses_home_card_without_corner_badge() {
        let dir = std::env::temp_dir().join(format!("ktp-picker-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let clip_a = dir.join("01_Alpha.mp4");
        let clip_b = dir.join("02_Beta.mkv");
        std::fs::write(&clip_a, b"aaaa").unwrap();
        std::fs::write(&clip_b, b"bbbb").unwrap();

        let mut rt = fixture((992., 558.));
        rt.update(|s, _| {
            s.ready = true;
            s.library.record_recent(&clip_a, 10., 120.);
            s.library.create_playlist("测试合集".into(), vec![dir.clone()], vec![]);
        });
        rt.frame(0.2);

        let rect_of = |rt: &Runtime<Player>, key: &str| {
            rt.elements()
                .iter()
                .find(|e| e.key.as_deref() == Some(key))
                .unwrap_or_else(|| panic!("missing {key}"))
                .rect
        };

        // 1. Clicking top-left `chapters` opens the minimalist full-height Liquid Glass left
        //    sidebar in Pinned mode AND keeps/expands the bottom dock simultaneously!
        rt.update(|s, _| {
            s.island.expanded = false;
            s.queue.items = vec![clip_a.clone(), clip_b.clone()];
            s.queue.label = Some("最近播放".into());
        });
        rt.frame(0.15);
        tap(&mut rt, "chapters");
        rt.frame(0.45);
        assert!(
            rt.state.sidebar_open()
                && rt.state.sidebar.mode == crate::ui::SidebarMode::Pinned
                && rt.state.island.expanded
                && rt.find("left-sidebar").is_some()
                && window_glass(&rt, "left-sidebar").is_some()
                && rt.find("left-sidebar-peek-handle").is_none()
                && rt.find("sidebar-search").is_some()
                && rt.find("sidebar-source-trigger").is_some()
                && rt.find("sidebar-close").is_none()
                && rt.find("queue-order").is_none()
                && rt.find("switch-playlist").is_none()
                && rt.find("browse").is_none()
        );
        // Search box sits above the single playlist switcher pill.
        let search_r = rect_of(&rt, "sidebar-search-box");
        let trigger_r = rect_of(&rt, "sidebar-source-trigger");
        assert!(
            search_r[1] + search_r[3] <= trigger_r[1] + 2.,
            "sidebar search ({search_r:?}) must sit above playlist switcher ({trigger_r:?})"
        );
        // Full-height sidebar fills below the top bar to the bottom, and the bottom dock yields rightward!
        // While the sidebar is open, the resting title capsule above the dock stays hidden; ONLY
        // transient play-order, jump, and speed live pills appear above the progress bar!
        let side_r = rect_of(&rt, "left-sidebar");
        let dock_r = rect_of(&rt, "dock");
        assert!(
            side_r[1] <= 56. && side_r[1] + side_r[3] >= 558. - 20.,
            "left sidebar must fill full height below top bar: {side_r:?}"
        );
        assert!(
            dock_r[0] >= side_r[0] + side_r[2],
            "bottom dock ({dock_r:?}) must yield rightward clear of full-height sidebar ({side_r:?})"
        );
        assert!(
            rt.find("file-info").is_none() && rt.find("file-capsule").is_none(),
            "resting title pill above dock must stay hidden while left sidebar is open"
        );
        rt.key(Key::Text("l".into()).into());
        rt.frame(0.15);
        assert!(
            rt.state.sidebar_open() && rt.find("live-order").is_some(),
            "play-order live pill should appear above dock while sidebar stays open"
        );
        rt.key(Key::Right.into());
        rt.frame(0.15);
        assert!(
            rt.state.sidebar_open() && rt.find("live-jump").is_some(),
            "jump live pill should appear above dock while sidebar stays open"
        );
        rt.key(Key::Text("]".into()).into());
        rt.frame(0.15);
        assert!(
            rt.state.sidebar_open() && rt.find("live-speed").is_some(),
            "speed live pill should appear above dock while sidebar stays open"
        );
        rt.frame(1.4);
        assert!(
            rt.find("file-info").is_none() && rt.find("file-capsule").is_none(),
            "after live feedback expires, resting title pill must stay hidden while sidebar is open"
        );

        // Clicking `sidebar-source-trigger` unfolds the Search-Everything-style dropdown inside
        // the sidebar with deduplicated "最近播放" (never duplicated!) and live dock.
        tap(&mut rt, "sidebar-source-trigger");
        rt.frame(0.25);
        assert!(
            rt.state.sidebar.switcher_open
                && rt.find("sidebar-source-dropdown").is_some()
                && rt.find("sidebar-src-playlist-0").is_some()
                && rt.find("playlist-picker-scrim").is_none()
                && rt.find("dock").is_some()
                && rt.state.media.loaded()
        );
        let recent_entries = rt
            .elements()
            .iter()
            .filter(|e| e.key.as_deref() == Some("sidebar-src-queue") || e.key.as_deref() == Some("sidebar-src-recent"))
            .count();
        assert_eq!(
            recent_entries, 1,
            "最近播放 must be deduplicated when active queue is already 最近播放"
        );

        // Clicking "+ 新建播放列表…" reuses the Search Everything unfolding Liquid Glass drawer
        // (`omni-overlay-scrim` + `home-drawer-card` + Cancel/Create buttons) — NEVER the old modal!
        tap(&mut rt, "sidebar-add-playlist");
        rt.frame(0.3);
        assert!(
            rt.state.omni_overlay
                && rt.find("omni-overlay-scrim").is_some()
                && rt.find("home-search-box").is_some()
                && rt.find("home-drawer-card").is_some()
                && rt.find("playlist-modal").is_some()
                && rt.find("cancel-playlist-modal").is_some()
                && rt.find("confirm-playlist-modal").is_some()
                && rt.find("playlist-modal-scrim").is_none()
        );
        rt.key(Key::Escape.into());
        rt.frame(0.2);
        assert!(
            !rt.state.omni_overlay
                && rt.state.playlist_modal.is_none()
                && rt.find("home-drawer-card").is_none()
        );

        // First Esc closes the unfolding dropdown; second Esc closes the sidebar cleanly.
        tap(&mut rt, "chapters");
        rt.frame(0.2);
        tap(&mut rt, "sidebar-source-trigger");
        rt.frame(0.2);
        rt.key(Key::Escape.into());
        rt.frame(0.2);
        assert!(!rt.state.sidebar.switcher_open && rt.state.sidebar_open());
        rt.key(Key::Escape.into());
        rt.frame(0.2);
        assert!(!rt.state.sidebar_open() && rt.find("left-sidebar").is_none());

        // 2. Hovering near the left edge opens the sidebar in `EdgePeek` mode (distinct magnetic
        //    animation + left grip handle), expands the bottom dock, and auto-collapses after leaving!
        rt.pointer_move(6., 240.);
        rt.frame(0.2);
        assert!(
            rt.state.sidebar.mode == crate::ui::SidebarMode::EdgePeek
                && rt.state.island.expanded
                && rt.find("left-sidebar").is_some()
                && rt.find("left-sidebar-peek-handle").is_some()
        );
        rt.pointer_move(560., 240.);
        rt.frame(0.05);
        rt.frame(0.35);
        assert!(
            !rt.state.sidebar_open() && rt.find("left-sidebar").is_none(),
            "EdgePeek sidebar should auto-collapse after grace delay"
        );

        // 3. Open sidebar, switch to custom playlist via unfolding dropdown, filter via built-in
        //    search box, and click matching item to switch playback!
        tap(&mut rt, "chapters");
        rt.frame(0.2);
        tap(&mut rt, "sidebar-source-trigger");
        rt.frame(0.25);
        tap(&mut rt, "sidebar-src-playlist-0");
        rt.frame(0.2);
        assert!(rt.find("playlist-item-0").is_some() && rt.find("playlist-item-1").is_some());
        tap(&mut rt, "sidebar-search");
        rt.key(Key::Text("Beta".into()).into());
        rt.frame(0.2);
        assert!(rt.find("playlist-item-0").is_none() && rt.find("playlist-item-1").is_some());
        tap(&mut rt, "playlist-item-1");
        rt.frame(0.2);
        assert_eq!(rt.state.name(), "02_Beta.mkv");

        // 4. Multi-breakpoint responsive adaptive layout:
        //    - SideSplit (640x420, 1280x720, 1920x1080): full-height sidebar on left, dock & music
        //      stage yield rightward with zero overlap, and width scales up smoothly on wide screens.
        for (mw, mh) in [(640., 420.), (1280., 720.), (1920., 1080.)] {
            let mut music_rt = music_window((mw, mh), "[00:05.00]江南\n");
            music_rt.frame(0.3);
            let x_closed = rect_of(&music_rt, "music-stage")[0];
            tap(&mut music_rt, "chapters");
            music_rt.frame(0.5);
            let x_open = rect_of(&music_rt, "music-stage")[0];
            let m_side = rect_of(&music_rt, "left-sidebar");
            let m_dock = rect_of(&music_rt, "dock");
            assert!(
                music_rt.find("sidebar-compact-scrim").is_none(),
                "SideSplit ({mw}x{mh}) should not show compact overlay scrim"
            );
            assert!(
                x_open > x_closed + 30.,
                "Music stage ({mw}x{mh}) should shift rightward when left sidebar opens: closed={x_closed}, open={x_open}"
            );
            assert!(
                m_side[1] + m_side[3] >= mh - 20.,
                "Sidebar ({mw}x{mh}) must fill full height down to bottom: {m_side:?}"
            );
            assert!(
                m_dock[0] >= m_side[0] + m_side[2],
                "Music dock ({mw}x{mh}) {m_dock:?} must yield clear of full-height sidebar {m_side:?}"
            );
            if mw >= 1900. {
                assert!(
                    m_side[2] >= 320.,
                    "Wide 1080p sidebar should scale up to Spacious width, got {:?}",
                    m_side
                );
            }
        }

        //    - CompactAboveDock (420x600 tall narrow window): full-width sidebar stacks cleanly
        //      ABOVE the unobstructed bottom dock over a soft blurred scrim with ZERO overlap!
        let mut narrow_rt = music_window((420., 600.), "[00:05.00]江南\n");
        narrow_rt.frame(0.3);
        tap(&mut narrow_rt, "chapters");
        narrow_rt.frame(0.4);
        let n_side = rect_of(&narrow_rt, "left-sidebar");
        let n_dock = rect_of(&narrow_rt, "dock");
        assert!(
            narrow_rt.find("sidebar-compact-scrim").is_some()
                && n_side[2] >= 390.
                && n_side[1] + n_side[3] <= n_dock[1] + 1.,
            "420x600 compact sidebar ({n_side:?}) must span full width cleanly above dock ({n_dock:?})"
        );

        //    - CompactFull (400x280 minimum window): full-width full-height sheet, dock yields cleanly.
        let mut mini_rt = music_window((400., 280.), "[00:05.00]江南\n");
        mini_rt.frame(0.3);
        tap(&mut mini_rt, "chapters");
        mini_rt.frame(0.4);
        let u_side = rect_of(&mini_rt, "left-sidebar");
        assert!(
            mini_rt.find("sidebar-compact-scrim").is_some()
                && mini_rt.find("dock").is_none()
                && u_side[2] >= 370.
                && u_side[3] >= 200.,
            "400x280 compact sheet ({u_side:?}) should use full width & height with dock yielded"
        );

        // 5. Short title + very long artist (e.g. "SUPERPOWER · 无畏契约&쥴리 (KISS OF LIFE)/...")
        //    must flow unused title budget to the artist so there is NO dead blank whitespace gap!
        let mut long_rt = music_window((992., 558.), "[00:05.00]Pain is my superpower\n");
        long_rt.update(|s, tx| {
            s.lyrics.query = Some(crate::lyrics::SongQuery {
                title: "SUPERPOWER".into(),
                artist: Some(
                    "无畏契约&쥴리 (KISS OF LIFE)/나띠 (KISS OF LIFE)/段宜恩 (MARK)".into(),
                ),
                album: None,
                duration: 182.,
            });
            tx.instant();
        });
        long_rt.frame(0.25);
        let pill_r = rect_of(&long_rt, "file-info");
        let artist_r = rect_of(&long_rt, "file-artist");
        let right_gap = (pill_r[0] + pill_r[2]) - (artist_r[0] + artist_r[2]);
        assert!(
            right_gap <= 48.,
            "artist text ({artist_r:?}) inside file-info ({pill_r:?}) left dead blank gap of {right_gap}px"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn text_scale_setting_scales_typography_and_layout_proportionally() {
        let dir = std::env::temp_dir().join(format!("ktp-text-scale-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let clip = dir.join("01_Sample.mp4");
        std::fs::write(&clip, b"abcd").unwrap();

        let mut rt = window(Player::new(None), (992., 558.));
        rt.update(|s, _| {
            s.library.record_recent(&clip, 24., 180.);
        });
        rt.frame(0.15);
        tap(&mut rt, "tab-recent");
        rt.frame(0.2);

        let rect_of = |rt: &Runtime<Player>, key: &str| {
            rt.elements()
                .iter()
                .find(|e| e.key.as_deref() == Some(key))
                .unwrap()
                .rect
        };
        let home_row_std = rect_of(&rt, "recent-0")[3];
        let omnibox_h_std = rect_of(&rt, "home-search-box")[3];

        // Open Settings -> Appearance and inspect default Standard scale.
        tap(&mut rt, "settings");
        rt.frame(0.25);
        assert_eq!(rt.state.settings.text_scale, crate::settings::TextScale::Standard);
        let nav_h_std = rect_of(&rt, "tab-appearance")[3];
        let search_h_std = rect_of(&rt, "settings-search-box")[3];
        assert!(rt.find("text-scale-dropdown").is_some());

        // Select Large from the native text-scale dropdown (1.24x text, 1.18x clamped layout scale).
        tap(&mut rt, "text-scale-dropdown");
        rt.frame(0.15);
        assert!(rt.find("text-scale-menu").is_some());
        tap(&mut rt, "text-scale-3");
        rt.frame(0.2);
        assert_eq!(rt.state.settings.text_scale, crate::settings::TextScale::Large);
        let nav_h_large = rect_of(&rt, "tab-appearance")[3];
        let search_h_large = rect_of(&rt, "settings-search-box")[3];
        assert!(
            nav_h_large > nav_h_std + 4. && search_h_large > search_h_std + 4.,
            "expected proportional growth: nav {nav_h_std} -> {nav_h_large}, search {search_h_std} -> {search_h_large}"
        );

        // Search "字号" in Settings sidebar -> finds SettingItem::TextScale (INDEX[4]).
        tap(&mut rt, "settings-search");
        rt.key(Key::Text("字号".into()).into());
        rt.frame(0.15);
        assert!(rt.find("search-nav-4").is_some());
        tap(&mut rt, "search-nav-4");
        rt.frame(0.15);
        assert!(rt.find("search-focus-4").is_some());

        // Return Home and verify drawer row height and Omnibox capsule scaled cleanly.
        tap(&mut rt, "dismiss-settings");
        rt.frame(0.25);
        let home_row_large = rect_of(&rt, "recent-0")[3];
        let omnibox_h_large = rect_of(&rt, "home-search-box")[3];
        assert!(
            home_row_large > home_row_std + 6.,
            "expected Home row growth: {home_row_std} -> {home_row_large}"
        );
        assert!(
            omnibox_h_large > omnibox_h_std + 3.,
            "expected Omnibox growth: {omnibox_h_std} -> {omnibox_h_large}"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn home_marks_the_current_file_independently_of_pointer_and_list_order() {
        for size in [(992., 558.), (400., 280.)] {
            let mut rt = music_window(size, "");
            rt.update(|s, tx| {
                s.home(tx);
                s.library.record_recent(std::path::Path::new("other/潮汐之外.flac"), 0., 120.);
                s.toggle_home_drawer(crate::HomeDrawer::Recent, tx);
                s.media.time = 32.;
            });
            rt.frame(0.5);
            let first = rt.find("recent-0").unwrap();
            let second = rt.find("recent-1").unwrap();
            rt.pointer_move(first.0, first.1);
            rt.frame(0.4);
            assert!((rt.find("home-now-playing").unwrap().1 - second.1).abs() < 1.);
            assert!(rt.elements().iter().any(|e| e.text.as_deref() == Some("00:32 / 02:00")));
            rt.update(|s, _| {
                s.media.file = Some(std::path::Path::new("other/潮汐之外.flac").into());
                s.media.phase = ktp_core::Phase::Paused;
            });
            rt.frame(0.4);
            assert!((rt.find("home-now-playing").unwrap().1 - first.1).abs() < 1.);
            rt.update(|s, _| {
                s.library.playlists.push(crate::library::Playlist {
                    name: "收藏".into(),
                    ..Default::default()
                });
                s.library.source = crate::library::HomeSource::Playlist(0);
                s.library.playlist_media = vec![crate::library::PlaylistMedia {
                    path: "other/潮汐之外.flac".into(),
                    name: "潮汐之外.flac".into(),
                    size: 256,
                    is_stream: false,
                }];
                s.home_drawer = Some(crate::HomeDrawer::Playlist);
            });
            rt.frame(0.5);
            let item = rt.find("playlist-item-0").unwrap();
            assert!((rt.find("home-now-playing").unwrap().1 - item.1).abs() < 1.);
            rt.update(|s, tx| s.stop_background(tx));
            rt.frame(0.4);
            assert!(rt.find("home-now-playing").is_none());
        }
    }

    #[test]
    fn background_playback_persists_island_on_home_resumes_stops_and_settles_idle() {
        let mut rt = music_window((992., 558.), "[00:05.00]第一句歌词\n[00:10.00]正在播放的歌词\n");
        rt.state.media.time = 11.0;
        rt.frame(0.2);

        // Returning home keeps audio playing inside the collapsed resting background island
        // matching the playback page's collapsed pill (`bg-mini-status`, `bg-mini-name`,
        // `bg-mini-time`, `PILL_HEIGHT = 40pt`), and expands smoothly on hover!
        tap(&mut rt, "home");
        rt.frame(0.3);
        assert!(rt.state.showing_home() && rt.state.has_background_playback());
        assert!(rt.find("home-flow-backdrop").is_some());
        assert!(rt.find("bg-player-island").is_some());
        assert!(rt.find("bg-island-glass").is_some());
        assert!(rt.find("bg-island-resting").is_some());
        assert!(rt.find("bg-mini-status").is_some());
        assert!(rt.find("bg-mini-name").is_some());
        assert!(rt.find("bg-mini-time").is_some());
        assert!(rt.find("bg-island-ring").is_none());
        let pill_rect = rt
            .elements()
            .iter()
            .find(|e| e.key.as_deref() == Some("bg-player-island"))
            .unwrap()
            .rect;
        assert!(
            (pill_rect[3] - transport::PILL_HEIGHT).abs() < 0.5,
            "Home collapsed island height should match playback mini pill: {pill_rect:?}"
        );

        // Hovering expands the resting pill into full controls!
        let (ix, iy) = rt.find("bg-player-island").unwrap();
        rt.pointer_move(ix, iy);
        rt.frame(0.3);
        assert!(rt.find("bg-island-open").is_some());
        assert!(rt.find("bg-island-play").is_some());
        assert!(rt.find("bg-island-close").is_some());
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.text.as_deref() == Some("正在播放的歌词")),
            "expected live lyric inside expanded background island"
        );

        // Opening the Recent drawer while background playback runs must never overlap the island.
        rt.update(|s, _| {
            for i in 0..10 {
                s.library.record_recent(
                    std::path::Path::new(&format!("track_{i:02}.flac")),
                    10.,
                    180.,
                );
            }
        });
        tap(&mut rt, "tab-recent");
        rt.frame(0.3);
        let rect_of = |rt: &Runtime<Player>, key: &str| {
            rt.elements()
                .iter()
                .find(|e| e.key.as_deref() == Some(key))
                .unwrap()
                .rect
        };
        let drawer_r = rect_of(&rt, "home-drawer-card");
        let island_r = rect_of(&rt, "bg-player-island");
        assert!(
            drawer_r[1] + drawer_r[3] <= island_r[1] + 1.,
            "Home drawer ({drawer_r:?}) overlapped background island ({island_r:?})"
        );

        // Clicking the resting or expanded island returns seamlessly to the full playback stage.
        let (ix, iy) = rt.find("bg-player-island").unwrap();
        rt.pointer_move(ix, iy);
        rt.frame(0.25);
        tap(&mut rt, "bg-island-open");
        rt.frame(0.3);
        assert!(!rt.state.showing_home() && !rt.state.has_background_playback());
        assert!(rt.find("music-page").is_some() && rt.find("bg-player-island").is_none());

        // Return to Home again, pause playback, and verify 0 idle GPU redraws after decay settles.
        rt.key(Key::Command('w').into());
        rt.frame(0.2);
        assert!(rt.state.has_background_playback() && rt.find("bg-player-island").is_some());
        rt.state.media.phase = ktp_core::Phase::Paused;
        rt.state.media.music = Default::default();
        rt.state.toast = None;
        for step in 0..80 {
            rt.frame(0.05 * (step as f64 + 1.));
        }
        assert!(
            !rt.state.music_light.advance(0.03, Default::default()),
            "paused background music light must settle to 0 idle redraws"
        );

        // Hovering and clicking close on the background island stops playback cleanly.
        let (ix, iy) = rt.find("bg-player-island").unwrap();
        rt.pointer_move(ix, iy);
        rt.frame(0.25);
        tap(&mut rt, "bg-island-close");
        rt.frame(0.3);
        assert!(
            rt.state.media.file.is_none()
                && !rt.state.has_background_playback()
                && rt.find("bg-player-island").is_none()
        );

        // Settings -> Island tab now hosts the graduated background-playback toggle and applies live.
        tap(&mut rt, "settings");
        rt.frame(0.2);
        tap(&mut rt, "tab-island");
        rt.frame(0.2);
        let host_rect = rt
            .elements()
            .iter()
            .find(|e| e.key.as_deref() == Some("settings-scroll-host"))
            .unwrap()
            .rect;
        rt.wheel_event(
            rune::WheelEvent::new(0., -360.)
                .at(host_rect[0] + host_rect[2] * 0.5, host_rect[1] + host_rect[3] * 0.5)
                .notch(true),
        );
        rt.frame(0.25);
        assert!(rt.find("background-playback").is_some());
        tap(&mut rt, "background-playback");
        rt.frame(0.2);
        assert!(!rt.state.settings.background_playback);
    }

    #[test]
    fn video_background_playback_shows_collapsed_island_and_adaptive_flow_backdrop() {
        let mut rt = fixture((992., 558.));
        tap(&mut rt, "home");
        rt.frame(0.3);
        assert!(rt.state.showing_home() && rt.state.has_background_playback());
        assert!(rt.find("home-flow-backdrop").is_some());
        assert!(rt.find("bg-island-resting").is_some());
        assert!(rt.find("bg-island-video-thumb").is_some());
        assert!(rt.find("bg-island-ring").is_none());

        // Hovering expands into full controls; moving away collapses back after grace period.
        let (ix, iy) = rt.find("bg-player-island").unwrap();
        rt.pointer_move(ix, iy);
        rt.frame(0.3);
        assert!(rt.find("bg-island-open").is_some() && rt.find("bg-island-close").is_some());
        rt.pointer_move(20., 20.);
        rt.frame(0.4);
        assert!(rt.find("bg-island-resting").is_some());
    }

    #[test]
    fn search_everything_works_in_player_dock_and_desktop_music_island() {
        // 1. In-player UI: Queue/Chapters button sits right next to Return (`←`) in the titlebar,
        //    and the bottom dock's former slot now holds the Search Everything button (`dock-search`).
        let mut rt = fixture((992., 558.));
        rt.frame(0.2);
        let rect_of = |rt: &Runtime<Player>, key: &str| {
            rt.elements()
                .iter()
                .find(|e| e.key.as_deref() == Some(key))
                .unwrap()
                .rect
        };
        let home_r = rect_of(&rt, "home");
        let chap_r = rect_of(&rt, "chapters");
        assert!(
            chap_r[0] > home_r[0] && (chap_r[1] - home_r[1]).abs() < 1.5,
            "chapters button ({chap_r:?}) should sit directly right of home ({home_r:?})"
        );
        assert!(rt.find("dock-search").is_some());

        // Tapping `dock-search` opens the in-player Spotlight Search Everything overlay
        // with a pure Liquid Glass search bar (NEVER showing the 4 Home buttons even if all 4 are pinned).
        rt.state.settings.home_pinned_actions = crate::settings::HomePinnedActions::ALL;
        tap(&mut rt, "dock-search");
        rt.frame(0.25);
        assert!(rt.state.omni_overlay && rt.find("omni-overlay-scrim").is_some());
        assert!(
            rt.find("home-action-dock").is_none(),
            "in-player search bar must stay pure without the 4 Home action icons"
        );
        tap(&mut rt, "home-search");
        rt.key(Key::Text("深色".into()).into());
        rt.frame(0.05);
        let mid_bar = rect_of(&rt, "home-search-box");
        let mid_res = rect_of(&rt, "home-omni-results");
        assert!(
            mid_res[1] >= mid_bar[1] + mid_bar[3] - 24.,
            "results card ({mid_res:?}) must emerge cleanly from beneath search bar ({mid_bar:?}) without jumping above it"
        );
        rt.frame(0.25);
        assert!(rt.find("home-omni-results").is_some());
        rt.key(Key::Escape.into());
        rt.frame(0.15);
        rt.key(Key::Escape.into());
        rt.frame(0.2);
        assert!(!rt.state.omni_overlay && rt.find("omni-overlay-scrim").is_none());

        // Chinese IME preedit + commit in the same frame AND clipboard paste must both animate
        // `home-omni-stack` / `home-omni-results` instead of snapping instantaneously!
        let mut ime_rt = window(Player::new(None), (992., 558.));
        ime_rt.window_focus(true);
        tap(&mut ime_rt, "home-search");
        ime_rt.frame(0.15);
        let idle_bar_y = rect_of(&ime_rt, "home-search-box")[1];
        ime_rt.ime(rune::Ime::Preedit("ye".into(), Some((0, 2)), Vec::new()));
        ime_rt.ime(rune::Ime::Preedit(String::new(), None, Vec::new()));
        ime_rt.ime(rune::Ime::Commit("液态玻璃".into()));
        ime_rt.frame(0.05);
        let mid_bar_y = rect_of(&ime_rt, "home-search-box")[1];
        ime_rt.frame(0.45);
        let settled_bar_y = rect_of(&ime_rt, "home-search-box")[1];
        assert!(
            ime_rt.find("home-omni-results").is_some()
                && mid_bar_y < idle_bar_y
                && mid_bar_y > settled_bar_y + 1.,
            "Chinese IME commit must animate search bar smoothly instead of snapping: idle={idle_bar_y}, mid={mid_bar_y}, settled={settled_bar_y}"
        );
        ime_rt.key(Key::Escape.into());
        ime_rt.frame(0.45);
        let reset_bar_y = rect_of(&ime_rt, "home-search-box")[1];
        ime_rt.paste("均衡器");
        ime_rt.frame(0.05);
        let paste_mid_y = rect_of(&ime_rt, "home-search-box")[1];
        ime_rt.frame(0.45);
        let paste_settled_y = rect_of(&ime_rt, "home-search-box")[1];
        assert!(
            ime_rt.find("home-omni-results").is_some()
                && paste_mid_y < reset_bar_y
                && paste_mid_y > paste_settled_y + 1.,
            "clipboard paste must animate search bar smoothly instead of snapping: reset={reset_bar_y}, mid={paste_mid_y}, settled={paste_settled_y}"
        );

        // 2. Desktop Music Island: Search button sits directly left of Close (`×`) and morphs
        //    the ENTIRE island into a pure Search Island while preserving the exact same Siri
        //    Liquid Glass shell (`music-rim`).
        let mut mi = music_window((AUDIO_OVERLAY_W, AUDIO_OVERLAY_H), "[00:05.00]江南\n");
        mi.update(|s, tx| s.enter_mini(tx));
        mi.frame(0.3);
        let (sx, sy) = mi.find("audio-island-surface").unwrap();
        mi.pointer_move(sx, sy);
        mi.frame(0.35);
        let search_btn = rect_of(&mi, "audio-search");
        let close_btn = rect_of(&mi, "audio-close");
        let before_h = rect_of(&mi, "audio-island-surface")[3];
        assert!(
            search_btn[0] + search_btn[2] <= close_btn[0] + 1.,
            "audio-search ({search_btn:?}) must sit to the left of audio-close ({close_btn:?})"
        );

        tap(&mut mi, "audio-search");
        mi.frame(0.45);
        assert!(mi.find("audio-island-search").is_some());
        assert!(mi.find("music-rim").is_some());
        assert!(
            mi.find("audio-exp-timeline").is_none() && mi.find("audio-play").is_none(),
            "entire Music Island should morph into a pure Search Island when searching"
        );
        let pill_h = rect_of(&mi, "audio-island-surface")[3];
        assert!(
            pill_h < before_h - 40. && pill_h <= 56.,
            "empty Search Island should morph into a compact ~50pt search pill: before={before_h}, pill={pill_h}"
        );

        tap(&mut mi, "audio-island-search");
        mi.key(Key::Text("透明材质".into()).into());
        mi.frame(0.45);
        assert!(mi.find("audio-omni-hit-0").is_some());
        let results_h = rect_of(&mi, "audio-island-surface")[3];
        assert!(
            results_h > pill_h + 30.,
            "typing in Search Island should smoothly expand the same Siri Liquid Glass shell: {pill_h} -> {results_h}"
        );
        tap(&mut mi, "audio-omni-hit-0");
        mi.frame(0.3);
        assert!(
            !mi.state.is_mini()
                && mi.state.settings_ui.is_open()
                && mi.state.settings_ui.focused_item == Some(2),
            "clicking a Settings hit in Desktop Music Island should restore main window and open that setting"
        );
    }

    #[test]
    fn music_island_search_dismisses_on_outside_click_and_window_blur() {
        // 1. Native floating Desktop Music Island Overlay: clicking on the desktop or another
        //    window deactivates the overlay (`window_focus(false)`), cleanly exiting search and
        //    collapsing back to the resting pill.
        let mut overlay = floating_music_window();
        overlay.window_focus(true);
        let (ox, oy) = overlay.find("audio-island-surface").unwrap();
        overlay.pointer_move(ox, oy);
        overlay.frame(0.35);
        overlay.click("audio-search");
        overlay.frame(0.45);
        assert!(overlay.state.search_open);
        assert!(overlay.find("audio-island-search").is_some());
        overlay.click("audio-island-search");
        overlay.key(Key::Text("透明".into()).into());
        overlay.frame(0.3);
        assert!(overlay.state.search_open && !overlay.state.search.text.is_empty());

        // Losing window focus (clicking desktop / taskbar / another window) exits search cleanly.
        overlay.window_focus(false);
        overlay.frame(0.5);
        assert!(
            !overlay.state.search_open && !overlay.state.hovered,
            "overlay losing focus must exit search mode and collapse back to resting pill"
        );
        assert!(overlay.state.search.text.is_empty());
        assert!(overlay.find("audio-island-search").is_none());

        // 2. Single-window Desktop Music Island view: clicking empty canvas outside the pill
        //    exits search mode, while clicking inside the search pill keeps it open.
        let mut mi = music_window((AUDIO_OVERLAY_W, AUDIO_OVERLAY_H), "[00:05.00]江南\n");
        mi.window_focus(true);
        mi.update(|s, tx| s.enter_mini(tx));
        mi.frame(0.3);
        let (sx, sy) = mi.find("audio-island-surface").unwrap();
        mi.pointer_move(sx, sy);
        mi.frame(0.35);
        tap(&mut mi, "audio-search");
        mi.frame(0.45);
        assert!(mi.state.island.audio_island_search_open);

        // Clicking inside the search bar box keeps search open.
        tap(&mut mi, "audio-island-search-box");
        mi.frame(0.15);
        assert!(mi.state.island.audio_island_search_open);

        // Clicking outside the search surface dismisses search and collapses the island.
        mi.pointer_down(8., AUDIO_OVERLAY_H - 8.);
        mi.pointer_up(8., AUDIO_OVERLAY_H - 8.);
        mi.frame(0.5);
        assert!(
            !mi.state.island.audio_island_search_open && !mi.state.island.audio_island_hovered,
            "clicking outside the Music Island search bar must exit search mode"
        );

        // Reopen search and verify window focus loss also dismisses it cleanly.
        let (sx, sy) = mi.find("audio-island-surface").unwrap();
        mi.pointer_move(sx, sy);
        mi.frame(0.35);
        tap(&mut mi, "audio-search");
        mi.frame(0.45);
        assert!(mi.state.island.audio_island_search_open);
        mi.window_focus(false);
        mi.frame(0.5);
        assert!(
            !mi.state.island.audio_island_search_open && !mi.state.island.audio_island_hovered,
            "losing window focus must exit Music Island search mode"
        );
    }

    #[test]
    fn home_offers_mini_playback_for_background_video_and_audio_and_morphs_search_2d() {
        // 1. Video playing in background on Home -> titlebar `pip` launches Video PiP!
        let mut vrt = fixture((992., 558.));
        tap(&mut vrt, "home");
        vrt.frame(0.3);
        assert!(vrt.state.showing_home() && vrt.state.has_background_playback());
        assert!(vrt.find("pip").is_some());
        tap(&mut vrt, "pip");
        vrt.frame(0.3);
        assert_eq!(vrt.state.mini_mode, crate::MiniMode::VideoPip);
        assert!(!vrt.state.showing_home() && vrt.find("pip-overlay").is_some());

        // 2. Music playing in background on Home -> titlebar `pip` (and `bg-island-mini`)
        //    launches Desktop Music Island!
        let mut art = music_window((992., 558.), "[00:05.00]江南\n");
        tap(&mut art, "home");
        art.frame(0.3);
        assert!(art.state.showing_home() && art.state.has_background_playback());
        assert!(art.find("pip").is_some());
        let (ix, iy) = art.find("bg-player-island").unwrap();
        art.pointer_move(ix, iy);
        art.frame(0.3);
        assert!(art.find("bg-island-mini").is_some());
        tap(&mut art, "bg-island-mini");
        art.frame(0.3);
        assert_eq!(art.state.mini_mode, crate::MiniMode::AudioIsland);
        assert!(!art.state.showing_home() && art.find("audio-island").is_some());

        // 3. Home search bar 2D fluid morph: idle pill is subtly narrower than expanded sheet,
        //    blooms smoothly outward when opening Recent, and retracts cleanly back to idle.
        let mut hrt = window(Player::new(None), (992., 558.));
        let box_rect = |rt: &Runtime<Player>| {
            rt.elements()
                .iter()
                .find(|e| e.key.as_deref() == Some("home-search-box"))
                .unwrap()
                .rect
        };
        let idle_w = box_rect(&hrt)[2];
        tap(&mut hrt, "tab-recent");
        hrt.frame(0.6);
        let expanded_w = box_rect(&hrt)[2];
        assert!(
            expanded_w > idle_w + 12.,
            "Home search capsule should bloom outward in 2D when expanding: idle={idle_w}, expanded={expanded_w}"
        );
        tap(&mut hrt, "tab-recent");
        hrt.frame(0.6);
        let settled_w = box_rect(&hrt)[2];
        assert!(
            (settled_w - idle_w).abs() < 1.5,
            "Home search capsule should retract cleanly back to idle width: idle={idle_w}, settled={settled_w}"
        );
        // Quick hint chips ("试试搜 ...") are removed for a pure Spotlight-grade Home screen.
        assert!(
            hrt.find("home-idle-hints").is_none() && hrt.find("hint-glass").is_none(),
            "idle Home must not render cheap suggestion chips below the search capsule"
        );
    }

    #[test]
    fn music_island_cover_art_is_static_rounded_rect_and_glyph_reel_lyrics_are_selectable() {
        // 1. Without album cover art: fallback vinyl disc is present and stays circular.
        let mut no_art = floating_music_window();
        no_art.update(|st, _| {
            st.snap.playing = true;
            st.snap.cover = None;
            st.snap.lyric = Some((0, "江南烟雨".into()));
        });
        no_art.frame(0.3);
        assert!(no_art.find("audio-island-cover").is_some());
        assert!(no_art.find("audio-lyric-0").is_some());
        assert!(no_art.find("audio-lyric-reel").is_none());

        // 2. With album cover art + GlyphReel lyric mode ("逐字轮转"):
        //    cover renders as static rounded rectangle, and lyrics split into per-glyph reel slots
        //    in both resting pill and expanded card!
        let mut with_art = floating_music_window();
        with_art.update(|st, _| {
            st.snap.playing = true;
            st.snap.cover = Some(rune::Pixels::from_rgba(
                2,
                2,
                vec![200, 120, 80, 255, 180, 110, 70, 255, 160, 100, 60, 255, 140, 90, 50, 255],
            ));
            st.snap.settings.lyric_motion = crate::settings::LyricMotion::GlyphReel;
            st.snap.lyric = Some((0, "江南烟雨".into()));
        });
        with_art.frame(0.35);
        assert!(with_art.find("audio-island-cover").is_some());
        assert!(with_art.find("audio-lyric-reel").is_some());
        assert!(with_art.find("audio-lyric-0-g0").is_some());
        assert!(with_art.find("audio-lyric-0-g3").is_some());

        // Advance to next lyric line -> new spatial wave slots mount cleanly!
        with_art.update(|st, tx| {
            st.snap.lyric = Some((1, "风到这里就是粘".into()));
            tx.animated();
        });
        with_art.frame(0.12);
        assert!(with_art.find("audio-lyric-1-g0").is_some());
        assert!(with_art.find("audio-lyric-1-g6").is_some());

        // Expand card -> expanded live lyric replays GlyphReel entrance!
        let (sx, sy) = with_art.find("audio-island-surface").unwrap();
        with_art.pointer_move(sx, sy);
        with_art.frame(0.08);
        assert!(with_art.find("audio-exp-lyric-reel").is_some());
        assert!(with_art.find("audio-exp-lyric-1-g0").is_some());
        with_art.frame(0.4);

        // Collapse back to resting pill -> resting lyric replays GlyphReel entrance too!
        with_art.pointer_move(2., 2.);
        with_art.frame(0.08);
        assert!(with_art.find("audio-lyric-reel").is_some());
        assert!(with_art.find("audio-lyric-1-g0").is_some());

        // 3. Everything Search can find & switch "音乐岛歌词动效" inline ("逐字轮转").
        let mut rt = window(Player::new(None), (992., 558.));
        rt.window_focus(true);
        tap(&mut rt, "home-search");
        rt.key(Key::Text("逐字轮转".into()).into());
        rt.frame(0.3);
        assert!(rt.find("omni-setting-lyric-motion-1").is_some());
        tap(&mut rt, "omni-setting-lyric-motion-1");
        rt.frame(0.2);
        assert_eq!(
            rt.state.settings.lyric_motion,
            crate::settings::LyricMotion::GlyphReel
        );

        // 4. Coverless audio track picks a fresh random hue distinct from the previous track
        //    instead of inheriting the prior track's color!
        let mut art_rt = music_window((992., 558.), "");
        let prev_orange = crate::palette::Palette::flat(Color::srgb(0xf48430));
        let prev_hue = crate::palette::hue_degrees(prev_orange.accent).unwrap();
        art_rt.update(|s, _| {
            s.settings.accent = Accent::Video;
            s.media.album_art_only = false;
            s.audio_palette_path = None;
            s.last_music_hue = Some(prev_hue);
            s.adaptive.set_target(prev_orange, 0.0);
            assert!(s.sync_audio_palette(1.0));
        });
        let next_pal = art_rt.state.adaptive.at(2.0, false);
        let next_hue = crate::palette::hue_degrees(next_pal.accent).unwrap();
        let hue_diff = ((next_hue - prev_hue + 540.0).rem_euclid(360.0) - 180.0).abs();
        assert!(
            hue_diff >= 50.0,
            "coverless track must get a fresh hue instead of previous track's color: prev={prev_hue:.1}°, next={next_hue:.1}°"
        );
    }

    #[test]
    fn normal_window_resizes_persist_while_maximized_fullscreen_and_mini_do_not() {
        let mut rt = window(Player::new(None), (1240., 710.));
        rt.frame(0.1);
        assert_eq!(rt.state.settings.startup_window_size(), (1240., 710.));

        // User drags window to a new normal size -> remembered!
        rt.set_viewport((1360., 780.), 1.);
        rt.frame(0.05);
        rt.frame(0.05);
        assert_eq!(rt.state.settings.startup_window_size(), (1360., 780.));

        // Maximized or fullscreen size must NOT overwrite the remembered normal size!
        rt.update(|s, tx| {
            s.observe_window_size(1920., 1040., true, false, tx);
            s.observe_window_size(1920., 1080., false, true, tx);
        });
        assert_eq!(rt.state.settings.startup_window_size(), (1360., 780.));

        // Mini / PiP mode resize must NOT overwrite the remembered normal size!
        let mut vrt = fixture((1180., 660.));
        vrt.frame(0.1);
        assert_eq!(vrt.state.settings.startup_window_size(), (1180., 660.));
        vrt.update(|s, tx| s.enter_mini(tx));
        vrt.set_viewport((384., 216.), 1.);
        vrt.frame(0.2);
        assert_eq!(vrt.state.settings.startup_window_size(), (1180., 660.));

        // Resetting preferences preserves the user's remembered window size.
        let reset = vrt.state.settings.reset_preferences();
        assert_eq!(reset.startup_window_size(), (1180., 660.));
        assert!(reset.is_default_preferences());
    }

    #[test]
    fn omni_search_everything_finds_cross_playlist_media_settings_urls_and_commands() {
        let dir = std::env::temp_dir().join(format!("ktp-omni-search-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let anime = dir.join("鬼灭之刃_无限城篇_4K.mkv");
        let rock = dir.join("Linkin Park - Numb.flac");
        std::fs::write(&anime, b"video-data").unwrap();
        std::fs::write(&rock, b"audio-data").unwrap();

        let mut s = Player::new(None);
        s.ready = true;
        s.library
            .create_playlist("二次元精选".into(), vec![dir.clone()], Vec::new());
        s.library.select_source(crate::library::HomeSource::Recent);
        let mut rt = window(s, (992., 558.));
        rt.window_focus(true);

        // 1. Cross-playlist media search works even while no drawer is open!
        tap(&mut rt, "home-search");
        rt.key(Key::Text("Linkin".into()).into());
        rt.frame(0.2);
        assert!(rt.find("home-omni-results").is_some());
        assert!(rt.find("omni-scope-all").is_some());
        assert!(rt.find("omni-scope-media").is_some());
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.text.as_deref() == Some("Linkin Park - Numb.flac")),
            "expected cross-playlist media hit in Omnibox results"
        );
        rt.key(Key::Enter.into());
        rt.frame(0.2);
        assert_eq!(rt.state.media.file.as_deref(), Some(rock.as_path()));
        assert!(!rt.state.showing_home());

        // Return home (now running in background!) and search "液态玻璃" -> hits Settings
        // with inline live controls AND clicking the option title opens the Settings dialog!
        rt.state.media.phase = ktp_core::Phase::Playing;
        rt.state.media.duration = 200.;
        tap(&mut rt, "home");
        rt.frame(0.2);
        assert!(rt.state.has_background_playback());

        tap(&mut rt, "home-search");
        rt.key(Key::Text("液态玻璃".into()).into());
        rt.frame(0.2);
        assert!(rt.find("omni-hit-0").is_some());
        // No shortcut hints or bottom count footer caption in Search Everything results card.
        assert!(
            !rt.elements().iter().any(|e| e
                .text
                .as_deref()
                .is_some_and(|t| t.contains("Enter 执行") || t.contains("一切皆可搜 · 共"))),
            "shortcut hint / count footer should be removed from search results dropdown"
        );
        // Scope filter narrows to Settings cleanly, exposing live inline Glass controls!
        tap(&mut rt, "omni-scope-settings");
        rt.frame(0.15);
        assert!(rt.find("omni-hit-0").is_some());
        assert!(rt.find("omni-setting-glass").is_some());
        assert!(rt.find("omni-setting-glass-preset-0").is_some());
        // Adjust preset inline WITHOUT leaving search!
        tap(&mut rt, "omni-setting-glass-preset-0");
        rt.frame(0.15);
        assert_eq!(
            rt.state.settings.glass_tuning,
            crate::settings::LiquidGlassTuning::CLEAR
        );
        assert!(!rt.state.settings_ui.is_open());
        // Toggle glass switch inline WITHOUT leaving search!
        tap(&mut rt, "omni-setting-glass");
        rt.frame(0.15);
        assert!(!rt.state.settings.glass && !rt.state.settings_ui.is_open());
        tap(&mut rt, "omni-setting-glass");
        rt.frame(0.15);
        assert!(rt.state.settings.glass);
        // Clicking the setting option title area opens the Settings UI directly focused here!
        tap(&mut rt, "omni-hit-0");
        rt.frame(0.25);
        assert!(
            rt.state.settings_ui.is_open()
                && rt.state.settings_ui.tab == crate::SettingsTab::Appearance
                && rt.state.settings_ui.focused_item == Some(2),
            "expected Omnibox Settings hit to open Appearance -> Liquid Glass directly"
        );
        rt.key(Key::Escape.into());
        rt.frame(0.15);
        rt.key(Key::Escape.into());
        rt.frame(0.2);
        assert!(!rt.state.settings_ui.is_open());

        // On a tall 1920x1080 window, expanded drawers & search panels center vertically!
        let mut wide_rt = window(Player::new(None), (1920., 1080.));
        wide_rt.update(|s, _| {
            s.library.record_recent(&anime, 12., 120.);
        });
        wide_rt.frame(0.1);
        tap(&mut wide_rt, "tab-recent");
        wide_rt.frame(0.35);
        let box_r = wide_rt
            .elements()
            .iter()
            .find(|e| e.key.as_deref() == Some("home-search-box"))
            .unwrap()
            .rect;
        assert!(
            box_r[1] > 200.,
            "expected expanded Home stack to center vertically on 1080p, got bar_y={}",
            box_r[1]
        );

        // 3. Quick Command search toggles theme cleanly.
        let prev_scheme = rt.state.settings.scheme;
        tap(&mut rt, "home-search");
        rt.key(Key::Text("切换浅色".into()).into());
        rt.frame(0.2);
        rt.key(Key::Enter.into());
        rt.frame(0.2);
        assert_ne!(rt.state.settings.scheme, prev_scheme);

        // 4. Direct stream URL pasted into the giant search box becomes #1 hit & plays on Enter.
        tap(&mut rt, "home-search");
        rt.key(Key::Text("https://cdn.example.com/live/stream.m3u8".into()).into());
        rt.frame(0.2);
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.text.as_deref() == Some("直连流")),
            "expected direct stream badge for pasted URL"
        );
        rt.key(Key::Enter.into());
        rt.frame(0.2);
        assert_eq!(
            rt.state.media.file.as_deref(),
            Some(std::path::Path::new("https://cdn.example.com/live/stream.m3u8"))
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    fn music_window(size: (f32, f32), lrc: &str) -> Runtime<Player> {
        let mut player = Player::new(None);
        player.media.file = Some(std::path::Path::new("潮汐之外.flac").into());
        player.media.duration = 120.;
        player.media.phase = ktp_core::Phase::Playing;
        player.media.time = 11.;
        player.lyrics_key = Some(("潮汐之外.flac".into(), None, None));
        player.lyrics.current = crate::lyrics::parse_lrc(lrc, crate::lyrics::LyricSource::LocalFile);
        player.settings.motion = true;
        let mut rt = window(player, size);
        rt.update(|s, tx| {
            s.reveal(tx);
            s.expand(tx);
        });
        rt.frame(0.9);
        rt
    }

    #[test]
    fn timed_music_lyrics_move_in_sequence_and_follow_the_clock_with_dock_hidden() {
        let mut rt = music_window(
            (994., 558.),
            "[00:01]清晨\n[00:05]小路\n[00:10]风吹来\n[00:15]海浪\n[00:20]树影\n[00:25]远方\n[00:30]回家",
        );
        assert!(rt.find("music-page").is_some() && rt.find("dock").is_some());
        let bounds = |name| {
            rt.elements().into_iter().find(|e| e.key.as_deref() == Some(name)).unwrap().rect
        };
        assert_eq!(bounds("music-atmosphere"), bounds("music-page"));
        assert_eq!(bounds("music-dock-light"), bounds("island-surface"));
        // Audio dock puts timestamps flanking the seek bar on row 1, and mirrors Order & Lyrics around Play.
        let seek_rect = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("seek"))
            .unwrap()
            .rect;
        let cur_clock = rt.find("dock-clock-cur").unwrap();
        let dur_clock = rt.find("dock-clock-dur").unwrap();
        assert!(
            cur_clock.0 < seek_rect[0] && dur_clock.0 > seek_rect[0] + seek_rect[2],
            "audio clocks must flank the progress rail: cur={cur_clock:?} seek={seek_rect:?} dur={dur_clock:?}"
        );
        let order_pt = rt.find("play-order").unwrap();
        let prev_pt = rt.find("prev-video").unwrap();
        let play_pt = rt.find("play").unwrap();
        let next_pt = rt.find("next-video").unwrap();
        let lyrics_pt = rt.find("toggle-lyrics").unwrap();
        assert!(
            order_pt.0 < prev_pt.0 && prev_pt.0 < play_pt.0 && play_pt.0 < next_pt.0 && next_pt.0 < lyrics_pt.0,
            "audio center transport must be symmetric: order={order_pt:?} prev={prev_pt:?} play={play_pt:?} next={next_pt:?} lyrics={lyrics_pt:?}"
        );
        assert!(
            ((play_pt.0 - order_pt.0) - (lyrics_pt.0 - play_pt.0)).abs() < 1.5,
            "order and lyrics buttons must mirror around play: left={} right={}",
            play_pt.0 - order_pt.0,
            lyrics_pt.0 - play_pt.0
        );
        assert!(rt.find("music-title").is_none());
        assert!(rt.find("prev-video").is_some() && rt.find("next-video").is_some());
        tap(&mut rt, "toggle-lyrics");
        rt.frame(0.8);
        assert!(rt.find("music-lyrics").is_none() && rt.find("music-record").is_some());
        tap(&mut rt, "toggle-lyrics");
        rt.update(|s, tx| s.hide(tx));
        rt.frame(0.9);
        // In audio mode, hiding chrome collapses to the permanent bottom capsule rather than disappearing.
        assert!(!rt.state.controls.visible() && !rt.state.island.expanded);
        assert!(rt.find("play").is_none() && rt.find("dock").is_some() && rt.find("mini").is_some());

        let line = |rt: &Runtime<Player>, i| {
            let key = format!("music-line-{i}");
            rt.elements()
                .into_iter()
                .find(|e| e.key.as_deref() == Some(key.as_str()))
                .unwrap()
        };
        let old = line(&rt, 2);
        let next = line(&rt, 3);
        let later = line(&rt, 4);
        // Only the highlighted lyric is full-size bold; inactive lines are smaller Regular.
        assert!(
            old.rect[3] > next.rect[3] + 4. && old.rect[3] > line(&rt, 1).rect[3] + 4.,
            "active lyric must be taller than inactive lines: active={} prev={} next={}",
            old.rect[3],
            line(&rt, 1).rect[3],
            next.rect[3]
        );
        rt.update(|s, tx| {
            let mut update = s.media.clone();
            update.time = 15.1;
            assert!(s.update_playback(update, tx));
        });
        rt.frame(0.14);
        let first_step = old.rect[1] - line(&rt, 2).rect[1];
        let later_step = later.rect[1] - line(&rt, 4).rect[1];
        assert!(first_step > later_step && first_step < next.rect[1] - old.rect[1],
            "expected a staggered scroll: {first_step} vs {later_step}");
        rt.frame(0.9);
        let active = line(&rt, 3);
        assert!((active.rect[1] - old.rect[1]).abs() < 1.);
        assert!(active.opacity > line(&rt, 2).opacity);
        assert!(
            active.rect[3] > line(&rt, 2).rect[3] + 4.,
            "newly highlighted lyric must grow larger than demoted line: active={} old={}",
            active.rect[3],
            line(&rt, 2).rect[3]
        );
        assert!(rt.find("play").is_none() && rt.find("mini").is_some());

        let (x, y) = rt.find("music-line-3").unwrap();
        let volume = rt.state.media.volume;
        rt.wheel_event(rune::WheelEvent::new(0., -48.).at(x, y).notch(true));
        rt.frame(0.85);
        assert_eq!(rt.state.media.volume, volume);
        assert!(line(&rt, 3).rect[1] < active.rect[1] - 10.);
        rt.frame(3.6);
        rt.frame(0.9);
        assert!((line(&rt, 3).rect[1] - active.rect[1]).abs() < 1.);

        // A click follows the exact seek without waiting for the browsing timeout.
        rt.wheel_event(rune::WheelEvent::new(0., -48.).at(x, y).notch(true));
        rt.frame(0.8);
        tap(&mut rt, "music-line-4");
        rt.frame(0.9);
        let (stage_x, stage_y) = rt.find("music-lyrics").unwrap();
        let (_, current_y) = rt.find("music-line-3").unwrap();
        assert!((current_y - stage_y).abs() < 35.,
            "line={current_y} stage={stage_x}, {stage_y} controls={} remaining={:?}",
            rt.state.controls.visible(), line(&rt, 4).opacity);
    }

    #[test]
    fn music_view_wraps_translations_and_browses_untimed_lyrics_without_seeking() {
        let mut rt = music_window((420., 600.),
            "[00:05]山谷\n[00:10]A long line of lyrics that wraps across the narrow screen\n[00:10]谷底传来的回声\n[00:18]下一行");
        assert!(rt.find("music-compact").is_some());
        let line = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("music-line-1")).unwrap();
        let translation = rt.elements().into_iter().find(|e| e.text.as_deref() == Some("谷底传来的回声")).unwrap();
        assert!(translation.rect[1] > line.rect[1] + 35.);
        assert!(translation.rect[1] + translation.rect[3] <= line.rect[1] + line.rect[3]);
        assert!(rt.find("music-lyrics").unwrap().1 < rt.find("dock").unwrap().1);

        rt.update(|s, tx| {
            s.settings.motion = false;
            s.lyrics.current = crate::lyrics::parse_lrc("一\n二\n三\n四\n五\n六", crate::lyrics::LyricSource::LocalFile);
            tx.instant();
        });
        rt.frame(0.1);
        let (x, y) = rt.find("music-line-1").unwrap();
        rt.wheel_event(rune::WheelEvent::new(0., -48.).at(x, y).notch(true));
        rt.frame(0.1);
        assert!(rt.find("music-line-1").unwrap().1 < y);
        assert_eq!(rt.state.media.time, 11.);
    }

    #[test]
    fn music_without_lyrics_centers_artwork_and_keeps_permanent_song_artist_capsule() {
        for size in [(992., 558.), (400., 280.)] {
            let mut rt = music_window(size, "");
            rt.update(|s, tx| {
                s.lyrics.query = Some(crate::lyrics::SongQuery {
                    title: "七秒钟的记忆".into(),
                    artist: Some("徐良".into()),
                    album: Some("北京巷弄".into()),
                    duration: 120.,
                });
                tx.instant();
            });
            rt.frame(0.2);
            assert!(rt.find("music-lyrics").is_none());
            assert!(rt.find("music-record").is_some());
            // Song title lives on the island capsule only — zero duplicate title under the artwork.
            assert!(rt.find("music-title").is_none());
            let (x, y) = rt.find("music-artwork").unwrap();
            if size.0 > 600. {
                assert!((x - size.0 / 2.).abs() < 1.);
            }
            assert!(y < rt.find("file-info").unwrap().1);
            assert!(rt.find("play").is_some());
            let joined = rt
                .elements()
                .iter()
                .filter_map(|e| e.text.as_deref())
                .collect::<Vec<_>>()
                .join(" ");
            assert!(joined.contains("七秒钟的记忆") && joined.contains("徐良"));

            // Hiding chrome collapses to the permanent bottom capsule showing Song · Artist.
            rt.update(|s, tx| s.hide(tx));
            rt.frame(0.5);
            assert!(rt.find("mini").is_some() && rt.find("mini-name").is_some());
            let mini_text = rt
                .elements()
                .iter()
                .filter_map(|e| e.text.as_deref())
                .collect::<Vec<_>>()
                .join(" ");
            assert!(mini_text.contains("七秒钟的记忆") && mini_text.contains("徐良"));
        }
    }

    #[test]
    fn dragging_vinyl_record_scrubs_timeline_clockwise_and_counterclockwise() {
        let mut rt = music_window(
            (992., 558.),
            "[00:05]第一句\n[00:20]第二句\n[00:40]第三句\n[01:00]第四句",
        );
        rt.update(|s, tx| {
            s.media.duration = 200.;
            s.media.time = 40.;
            s.hide(tx);
        });
        rt.frame(0.6);
        let art = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("music-artwork"))
            .unwrap()
            .rect;
        let cx = art[0] + art[2] * 0.5;
        let cy = art[1] + art[3] * 0.5;
        let r = art[2] * 0.36;

        // 1. Clockwise drag from 12 o'clock -> 3 o'clock -> 6 o'clock moves time FORWARD!
        rt.pointer_move(cx, cy - r);
        rt.pointer_down(cx, cy - r);
        rt.frame(0.05);
        rt.pointer_move(cx + r, cy);
        rt.frame(0.05);
        rt.pointer_move(cx, cy + r);
        rt.frame(0.05);
        let fwd_time = rt.state.scrub.map_or(rt.state.media.time, |sc| sc.time);
        assert!(
            fwd_time > 48.,
            "clockwise vinyl drag must advance timeline forward, got {fwd_time}"
        );
        rt.pointer_up(cx, cy + r);
        rt.frame(0.1);
        assert!(rt.state.scrub.is_none());
        assert!(
            rt.state.media.time > 48.,
            "released clockwise scrub must commit forward time, got {}",
            rt.state.media.time
        );

        // 2. Counter-clockwise drag from 3 o'clock -> 12 o'clock -> 9 o'clock rewinds BACKWARD!
        let before_rewind = rt.state.media.time;
        rt.pointer_move(cx + r, cy);
        rt.pointer_down(cx + r, cy);
        rt.frame(0.05);
        rt.pointer_move(cx, cy - r);
        rt.frame(0.05);
        rt.pointer_move(cx - r, cy);
        rt.frame(0.05);
        let rev_time = rt.state.scrub.map_or(rt.state.media.time, |sc| sc.time);
        assert!(
            rev_time < before_rewind - 8.,
            "counter-clockwise vinyl drag must rewind timeline, before={before_rewind} got={rev_time}"
        );
        rt.pointer_up(cx - r, cy);
        rt.frame(0.1);
        assert!(rt.state.media.time < before_rewind - 8.);
    }

    fn floating_music_window() -> Runtime<AudioOverlayState> {
        let mut state = AudioOverlayState::default();
        state.snap.loaded = true;
        state.snap.title = "Lost".into();
        state.snap.settings.motion = true;
        state.snap.settings.volume_compact = true;
        let mut rt = Runtime::with_text(
            state,
            audio_overlay_view,
            (AUDIO_OVERLAY_W, AUDIO_OVERLAY_H),
            Env {
                system_dark: true,
                scale: 1.25,
            },
            rune::text::TextSystem::new(crate::system_font::FONTS, crate::system_font::families()),
        );
        rt.poll = Some(audio_overlay_poll);
        rt.frame(0.);
        rt.frame(1.);
        rt
    }

    #[test]
    fn floating_music_island_opens_smoothly_and_rebounds_after_click() {
        let mut rt = floating_music_window();
        let surface = |rt: &Runtime<AudioOverlayState>| {
            rt.elements()
                .into_iter()
                .find(|e| e.key.as_deref() == Some("audio-island-surface"))
                .unwrap()
        };
        let resting = surface(&rt).rect;
        let (x, y) = rt.find("audio-island-surface").unwrap();
        rt.pointer_move(x, y);
        rt.frame(0.07);
        let opening = surface(&rt).rect;
        let mut peak = opening[3];
        for _ in 0..26 {
            rt.frame(1. / 60.);
            assert!(window_glass(&rt, "audio-island-surface").is_some());
            peak = peak.max(surface(&rt).rect[3]);
        }
        rt.frame(0.9);
        let expanded = surface(&rt).rect;
        assert!((1.0..10.).contains(&(peak - expanded[3])), "height {peak} -> {expanded:?}");
        assert!(resting[3] < opening[3] && opening[3] < expanded[3]);

        // The same surface also handles dragging the floating window.
        rt.pointer_down(x, y);
        rt.frame(0.10);
        // A non-uniform press isolates the glass in a local layer, losing the desktop sample.
        for _ in 0..15 {
            rt.frame(0.033);
            assert!(window_glass(&rt, "audio-island-surface").is_some_and(|a| a > 0.99));
        }
        let pressed = surface(&rt).rect;
        assert!(
            pressed[2] < expanded[2] && pressed[3] < expanded[3],
            "expected a visible press: {expanded:?} -> {pressed:?}"
        );
        rt.pointer_up(x, y);
        rt.frame(0.07);
        let releasing = surface(&rt).rect;
        assert!(
            pressed[2] < releasing[2] && releasing[2] < expanded[2],
            "expected a gradual release: {pressed:?} -> {releasing:?} -> {expanded:?}"
        );
        rt.frame(0.8);
        assert_eq!(surface(&rt).rect, expanded);

        let (mx, my) = rt.find("audio-mute").unwrap();
        rt.pointer_move(mx, my);
        rt.frame(0.5);
        assert!(rt.state.snap.volume_expanded && rt.find("audio-live-volume").is_some());
        rt.pointer_leave();
        rt.frame(0.9);
        assert_eq!(surface(&rt).rect, resting);
    }

    #[test]
    fn floating_island_retargets_from_the_visible_frame_and_respects_reduced_motion() {
        let mut rt = floating_music_window();
        let height = |rt: &Runtime<AudioOverlayState>| {
            rt.elements().into_iter()
                .find(|e| e.key.as_deref() == Some("audio-island-surface"))
                .unwrap().rect[3]
        };
        let resting = height(&rt);
        rt.update(|st, tx| st.reveal(st.snap.clone(), tx));
        for _ in 0..40 {
            rt.frame(1. / 60.);
            assert!(window_glass(&rt, "audio-island-surface").is_some());
        }
        let (x, y) = rt.find("audio-island-surface").unwrap();
        rt.pointer_move(x, y);
        rt.frame(0.09);
        let opening = height(&rt);
        rt.pointer_leave();
        rt.frame(0.001);
        assert!((height(&rt) - opening).abs() < 4.);
        rt.frame(0.085);
        let closing = height(&rt);
        rt.pointer_move(x, y);
        rt.frame(0.001);
        assert!((height(&rt) - closing).abs() < 4.);
        rt.frame(0.8);
        let expanded = height(&rt);
        assert!(resting < opening && opening < expanded);
        rt.set_system_reduced_motion(true);
        rt.pointer_leave();
        rt.frame(1. / 60.);
        assert_eq!(height(&rt), resting);
        rt.pointer_move(x, y);
        rt.frame(1. / 60.);
        assert_eq!(height(&rt), expanded);
    }

    #[test]
    fn music_island_drop_previews_only_inside_and_plays_a_valid_selection() {
        let folder = std::env::temp_dir().join(format!("island-play-{}", std::process::id()));
        std::fs::create_dir(&folder).unwrap();
        let files = vec![folder.join("潮汐.flac"), folder.join("远行.mp4")];
        for path in &files {
            std::fs::write(path, b"media").unwrap();
        }
        let invalid = vec![files[0].clone(), "歌词.txt".into()];
        let mut overlay = floating_music_window();
        let at = overlay.find("audio-island-surface");
        overlay.drag_files(files.clone(), Some((1., 1.)));
        overlay.frame(0.1);
        assert!(overlay.state.drop_intent.is_none());
        overlay.drag_files_to(at);
        overlay.frame(0.5);
        assert_eq!(overlay.state.drop_intent, Some(crate::IslandDrop::Play));
        assert!(overlay.find("audio-drop-hint").is_some());
        let surface_h = |rt: &rune::Runtime<AudioOverlayState>| {
            rt.elements()
                .iter()
                .find(|e| e.key.as_deref() == Some("audio-island-surface"))
                .unwrap()
                .rect[3]
        };
        let drop_h = surface_h(&overlay);
        assert!(
            drop_h <= 54.0,
            "drag preview on Desktop Music Island must be a compact single-row pill: h={drop_h}"
        );
        assert!(
            overlay.find("audio-island-cover").is_none()
                && overlay.find("audio-search").is_none()
                && overlay.find("audio-close").is_none()
                && overlay.find("audio-play").is_none(),
            "drag preview pill must show only the two drop zones without cover, title, or chrome"
        );
        // Even if the island was hovered/expanded right as the drag entered, it still
        // collapses cleanly into the two-zone drop pill.
        overlay.state.hovered = true;
        overlay.frame(0.5);
        let hovered_drop_h = surface_h(&overlay);
        assert!(
            hovered_drop_h <= 54.0 && overlay.find("audio-island-cover").is_none(),
            "hovered island during drag must stay a compact two-zone pill: h={hovered_drop_h}"
        );
        overlay.state.hovered = false;
        let right = overlay.find("audio-drop-queue").unwrap();
        overlay.drag_files_to(Some(right));
        overlay.frame(0.3);
        assert_eq!(overlay.state.drop_intent, Some(crate::IslandDrop::Queue));
        overlay.drag_files_to(overlay.find("audio-drop-play"));
        overlay.frame(0.3);
        assert_eq!(overlay.state.drop_intent, Some(crate::IslandDrop::Play));
        assert!(window_glass(&overlay, "audio-island-surface").is_some());
        overlay.drag_files_leave();
        overlay.frame(0.6);
        assert!(overlay.state.drop_intent.is_none());
        assert!(overlay.find("audio-drop-hint").is_none());
        overlay.drag_files(invalid.clone(), at);
        overlay.frame(0.2);
        assert_eq!(overlay.state.drop_intent, Some(crate::IslandDrop::Unsupported));
        overlay.drop_files(invalid.clone(), at);
        overlay.frame(0.6);
        assert!(overlay.state.drop_intent.is_none());

        let mut rt = music_window((680., 380.), "");
        for target in ["file-capsule", "bg-player-island"] {
            if target == "bg-player-island" {
                tap(&mut rt, "home");
                rt.frame(0.6);
            }
            let point = rt.find(target).expect("music drop surface");
            rt.drag_files(files.clone(), Some(point));
            rt.frame(0.4);
            assert!(rt.find("audio-drop-hint").is_some(), "{target}");
            rt.drag_files_leave();
            rt.frame(0.6);
            assert!(rt.find("audio-drop-hint").is_none());
            assert!(rt.state.island.audio_drop_intent.is_none());
        }
        rt.update(|s, tx| {
            s.ready = true;
            s.resume_stage(tx);
            s.enter_mini(tx);
        });
        rt.frame(0.7);
        let original = rt.state.media.file.clone();
        let at = rt.find("audio-island-surface");
        assert!(at.is_some());
        let archive = folder.join("压缩包.mp4");
        std::fs::write(&archive, b"PK\x03\x04").unwrap();
        for rejected in [invalid, vec![archive], vec![folder.join("已删除.mp3")]] {
            rt.drop_files(rejected, at);
            rt.frame(0.6);
            assert_eq!(rt.state.media.file, original);
            assert!(rt.state.is_audio_island());
        }
        rt.drop_files(files.clone(), Some((1., 1.)));
        rt.frame(0.6);
        assert_eq!(rt.state.media.file, original);
        rt.drop_files(files.clone(), at);
        rt.frame(0.6);
        assert_eq!(rt.state.media.file.as_deref(), Some(files[0].as_path()));
        assert_eq!(rt.state.queue.items, files);
        assert!(rt.state.is_audio_island() && rt.state.island.audio_drop_intent.is_none());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn island_append_preserves_current_track_and_shuffle_history() {
        let mut queue = crate::Queue::default();
        let song = std::path::PathBuf::from("current.mp3");
        queue.set(&song, vec!["first.mp4".into(), song.clone()], None);
        queue.history.push(0);
        let paths = vec![song.clone(), "last.wav".into(), "last.wav".into()];
        assert_eq!(queue.append(Some(&song), paths), 1);
        assert_eq!(queue.index, 1);
        assert_eq!(queue.history, [0]);
        assert_eq!(queue.items[queue.index], song);
        assert_eq!(queue.items.last().unwrap(), std::path::Path::new("last.wav"));
    }

    #[test]
    fn music_island_folder_queue_and_lyrics_preserve_current_playback() {
        let folder = std::env::temp_dir().join(format!("island-drop-{}", std::process::id()));
        std::fs::create_dir(&folder).unwrap();
        let song = folder.join("01.flac");
        let video = folder.join("02.mp4");
        let lyrics = folder.join("sidecar.LRC");
        std::fs::write(&video, b"video").unwrap();
        std::fs::write(&song, b"song").unwrap();
        std::fs::write(&lyrics, "[00:00.00]测试歌词").unwrap();
        let mut rt = music_window((680., 380.), "");
        rt.update(|s, tx| {
            s.ready = true;
            s.enter_mini(tx);
        });
        rt.frame(0.7);
        let original = rt.state.media.file.as_deref().unwrap().to_owned();
        for _ in 0..2 {
            rt.drag_files(vec![folder.clone()], rt.find("audio-island-surface"));
            rt.frame(0.5);
            let right = rt.find("audio-drop-queue").unwrap();
            rt.drop_files(vec![folder.clone()], Some(right));
            rt.frame(1.5);
            assert_eq!(rt.state.media.file.as_deref(), Some(original.as_path()));
            assert_eq!(rt.state.queue.items, [original.clone(), song.clone(), video.clone()]);
            assert_eq!(rt.state.queue.index, 0);
        }
        rt.drag_files(vec![lyrics.clone()], rt.find("audio-island-surface"));
        rt.frame(0.5);
        assert_eq!(rt.state.island.audio_drop_intent, Some(crate::IslandDrop::Lyrics));
        rt.drop_files(vec![lyrics], rt.find("audio-island-surface"));
        rt.frame(1.5);
        assert!(rt.state.lyrics.current.is_some());
        assert_eq!(rt.state.media.file.as_deref(), Some(original.as_path()));
        rt.drag_files(vec![folder.clone()], rt.find("audio-island-surface"));
        rt.frame(0.5);
        rt.drop_files(vec![folder.clone()], rt.find("audio-drop-play"));
        rt.frame(0.5);
        assert_eq!(rt.state.queue.items, [song, video]);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn unified_mini_mode_routes_video_to_pip_and_audio_to_lyric_island() {
        let dir = std::env::temp_dir().join(format!("ktp-audio-island-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let song = dir.join("03. 张震岳 - 爱我别走.flac");
        let clip = dir.join("04. 潮汐之外.mkv");
        std::fs::write(&song, b"flac").unwrap();
        std::fs::write(&clip, b"mkv").unwrap();
        std::fs::write(
            dir.join("03. 张震岳 - 爱我别走.lrc"),
            "[00:18.50]爱我别走\n[00:35.00]\n[00:52.00]我到了这个时候还是一样 夜里的寂寞容易叫人悲伤\n",
        )
        .unwrap();

        let mut rt = fixture((992., 558.));
        // 1. Video routes to VideoPip.
        tap(&mut rt, "pip");
        rt.frame(0.15);
        assert_eq!(rt.state.mini_mode, crate::MiniMode::VideoPip);
        assert!(rt.state.pip && rt.find("pip-overlay").is_some() && rt.find("audio-island").is_none());

        // Exit back to main window and load audio with embedded albumart-only video track.
        rt.key(Key::Escape.into());
        rt.frame(0.15);
        rt.update(|s, tx| {
            s.ready = true;
            s.open(song.clone(), tx);
            s.media.phase = ktp_core::Phase::Playing;
            s.media.duration = 284.;
            s.media.time = 5.0;
            s.media.album_art_only = true;
            s.media.video = Some(ktp_core::VideoInfo {
                width: 600,
                height: 600,
                codec: "MJPEG".into(),
                fps: None,
                decoder: None,
            });
            s.media.audio = Some(ktp_core::AudioInfo {
                title: Some("爱我别走".into()),
                artist: Some("张震岳".into()),
                album: Some("秘密基地".into()),
                codec: Some("FLAC".into()),
                sample_rate: Some(44100),
                channels: Some(2),
                bitrate: Some(942_000),
                embedded_lyrics: None,
            });
            s.sync_audio_assets();
        });
        rt.frame(0.15);
        assert!(rt.state.is_audio_media());
        rt.key(Key::Text("i".into()).into());
        rt.frame(0.8);
        assert!(rt.find("info-audio-codec").is_some() && rt.find("info-resolution").is_none());
        assert!(rt.elements().iter().any(|e| e.text.as_deref() == Some("44100 Hz")));
        rt.key(Key::Escape.into());
        rt.frame(0.5);
        assert!(
            rt.state.lyrics.current.is_some(),
            "expected local lrc loaded for {:?}",
            rt.state.media.file
        );

        // 2. Audio routes to Top Floating Audio Dynamic Island (even with album_art_only!).
        rt.pointer_leave();
        rt.key(Key::Text("p".into()).into());
        rt.frame(0.15);
        assert_eq!(rt.state.mini_mode, crate::MiniMode::AudioIsland);
        assert!(
            !rt.state.pip
                && rt.find("audio-island").is_some()
                && rt.find("audio-island-surface").is_some()
                && rt.find("pip-overlay").is_none()
        );
        assert!(rt.find("audio-island-cover").is_some() && rt.find("audio-island-progress").is_none());

        let joined = |rt: &Runtime<Player>| -> String {
            rt.elements()
                .iter()
                .filter_map(|e| e.text.as_deref())
                .collect::<Vec<_>>()
                .join(" ")
        };
        let rect_of = |rt: &Runtime<Player>, key: &str| -> [f32; 4] {
            rt.elements()
                .iter()
                .find(|e| e.key.as_deref() == Some(key))
                .unwrap_or_else(|| panic!("missing {key}"))
                .rect
        };

        // During intro (5.0s), falls back gracefully to Song Title + Artist.
        let intro = joined(&rt);
        assert!(
            intro.contains("爱我别走") && intro.contains("张震岳"),
            "expected title & artist during intro: {intro}"
        );

        // The inset record stays concentric with the left cap. Lyrics retain their own center.
        rt.update(|s, tx| {
            s.media.time = 19.0;
            tx.instant();
        });
        rt.frame(0.5);
        assert!(
            joined(&rt).contains("爱我别走"),
            "expected short lyric line: {}",
            joined(&rt)
        );
        let canvas_w = rect_of(&rt, "audio-island")[2];
        let short_surf = rect_of(&rt, "audio-island-surface");
        let short_cover = rect_of(&rt, "audio-island-cover");
        let short_stage = rect_of(&rt, "audio-lyric-stage");
        assert!(
            ((short_surf[0] + short_surf[2] * 0.5) - canvas_w * 0.5).abs() <= 1.0,
            "capsule must be horizontally centered on canvas: {short_surf:?} in {canvas_w}"
        );
        assert!(
            (short_cover[0] - short_surf[0] - 5.).abs() <= 0.5
                && (short_cover[1] - short_surf[1] - 5.).abs() <= 0.5
                && (short_cover[2] - 30.).abs() <= 0.5
                && (short_cover[3] - 30.).abs() <= 0.5,
            "expected a 30pt record inset by 5pt: {short_cover:?} in {short_surf:?}"
        );
        // Lyric stage sits optically balanced in the post-disc zone `[disc_right .. surf_right]`
        // (11pt past the 30pt disc right edge, 20pt before the curved right cap).
        let assert_optically_balanced = |surf: [f32; 4], cover: [f32; 4], stage: [f32; 4], tag: &str| {
            let disc_right = cover[0] + cover[2];
            let left_gap = stage[0] - disc_right;
            let right_gap = (surf[0] + surf[2]) - (stage[0] + stage[2]);
            assert!(
                (left_gap - 11.0).abs() <= 1.0 && (right_gap - 20.0).abs() <= 1.0,
                "{tag}: expected optical post-disc margins (left=11, right=20), got left={left_gap}, right={right_gap} (surf={surf:?}, cover={cover:?}, stage={stage:?})"
            );
        };
        assert_optically_balanced(short_surf, short_cover, short_stage, "short lyric");

        // At 40.0s -> empty timestamp interlude resets back to FULL Title + Artist!
        rt.update(|s, tx| {
            s.media.time = 40.0;
            tx.instant();
        });
        rt.frame(0.5);
        assert!(joined(&rt).contains("爱我别走") && joined(&rt).contains("张震岳"));
        let title_surf = rect_of(&rt, "audio-island-surface");
        let title_cover = rect_of(&rt, "audio-island-cover");
        let title_stage = rect_of(&rt, "audio-lyric-stage");
        assert_optically_balanced(title_surf, title_cover, title_stage, "title+artist");

        // At 53.0s -> long lyric dynamically widens the centered pill capsule!
        rt.update(|s, tx| {
            s.media.time = 53.0;
            tx.instant();
        });
        rt.frame(0.5);
        assert!(joined(&rt).contains("我到了这个时候还是一样"));
        let long_surf = rect_of(&rt, "audio-island-surface");
        let long_cover = rect_of(&rt, "audio-island-cover");
        let long_stage = rect_of(&rt, "audio-lyric-stage");
        assert!(
            long_surf[2] > short_surf[2] + 100.,
            "expected capsule width to grow with longer lyric: short={} -> long={}",
            short_surf[2],
            long_surf[2]
        );
        assert!(
            ((long_surf[0] + long_surf[2] * 0.5) - canvas_w * 0.5).abs() <= 1.0,
            "widened capsule must stay centered on canvas: {long_surf:?} in {canvas_w}"
        );
        assert_optically_balanced(long_surf, long_cover, long_stage, "long lyric");

        // Hovering during a short lyric opens the baseline 376px card, and advancing to a long
        // lyric dynamically widens the expanded card in place without truncating!
        rt.update(|s, tx| {
            s.media.time = 19.0;
            tx.instant();
        });
        rt.frame(0.5);
        let short_hover_surf = rect_of(&rt, "audio-island-surface");
        let cx = short_hover_surf[0] + short_hover_surf[2] * 0.5;
        let cy = short_hover_surf[1] + short_hover_surf[3] * 0.5;
        rt.pointer_move(cx, cy);
        rt.frame(0.5);
        let exp_short_surf = rect_of(&rt, "audio-island-surface");
        let exp_cover = rect_of(&rt, "audio-island-cover");
        assert!(
            exp_short_surf[3] >= 120. && exp_short_surf[2] >= 360.,
            "expanded audio island should be a generous card, got {exp_short_surf:?}"
        );
        assert!(
            (exp_cover[2] - exp_cover[3]).abs() <= 0.5 && exp_cover[2] >= 54.,
            "expanded disc must remain a true circular vinyl disc: {exp_cover:?}"
        );
        assert!(
            rt.find("audio-island-controls").is_some()
                && rt.find("audio-scrub").is_some()
                && rt.find("audio-exp-lyric-stage").is_some()
                && rt.find("audio-exit").is_none()
                && rt.find("audio-island-progress").is_none()
        );

        // Let the card finish its entrance before comparing the stationary controls.
        rt.frame(0.6);
        let play = rect_of(&rt, "audio-play");
        let rail = rect_of(&rt, "audio-scrub");
        let mute = rt.find("audio-mute").unwrap();
        rt.pointer_move(mute.0, mute.1);
        rt.frame(0.5);
        let slider = rect_of(&rt, "audio-live-volume");
        assert!(slider[2] > 90. && slider[0] + slider[2] < rect_of(&rt, "audio-prev")[0]);
        assert_eq!(rect_of(&rt, "audio-play"), play);
        assert_eq!(rect_of(&rt, "audio-scrub"), rail);
        assert!(rt.find("audio-exp-vol-fill").is_some());
        let was_muted = rt.state.media.muted;
        tap(&mut rt, "audio-mute");
        assert_ne!(rt.state.media.muted, was_muted);
        let mid = slider[0] + slider[2] * 0.5;
        rt.pointer_move(mid, mute.1);
        rt.pointer_down(mid, mute.1);
        rt.frame(0.1);
        assert!(rt.state.adjusting_volume && (rt.state.media.volume - 50.).abs() <= 1.);
        rt.pointer_move(slider[0] + slider[2] + 24., mute.1);
        rt.frame(0.4);
        assert_eq!(rt.state.media.volume, 100.);
        assert!(rt.state.island.volume_stretch > 0.);
        rt.pointer_up(mid, mute.1);
        rt.frame(0.1);
        assert!(!rt.state.adjusting_volume && rt.state.island.volume_stretch == 0.);
        rt.pointer_move(cx, cy);
        rt.frame(1.5);
        assert!(rt.find("audio-live-volume").is_none() && rt.find("audio-mute").is_some());
        assert_eq!(rect_of(&rt, "audio-scrub"), rail);

        // Advance to long lyric while STILL expanded -> card dynamically widens cleanly!
        rt.update(|s, tx| {
            s.media.time = 53.0;
            tx.instant();
        });
        rt.frame(0.5);
        let exp_surf = rect_of(&rt, "audio-island-surface");
        assert!(joined(&rt).contains("我到了这个时候还是一样"));
        assert!(
            exp_surf[2] > exp_short_surf[2] + 40.,
            "expanded card should dynamically widen for long lyrics: short={} -> long={}",
            exp_short_surf[2],
            exp_surf[2]
        );
        // Never overflows canvas bounds!
        let canvas = rect_of(&rt, "audio-island");
        assert!(
            exp_surf[0] >= 0.
                && exp_surf[1] >= 0.
                && exp_surf[0] + exp_surf[2] <= canvas[2]
                && exp_surf[1] + exp_surf[3] <= canvas[3],
            "expanded audio island must never overflow canvas: {exp_surf:?} in {canvas:?}"
        );

        // Clicking Play Order inside the expanded card NEVER collapses OR shifts the island!
        let before_order_w = exp_surf[2];
        tap(&mut rt, "audio-order");
        rt.frame(0.15);
        let after_order_surf = rect_of(&rt, "audio-island-surface");
        assert!(
            rt.find("audio-island-controls").is_some()
                && rt.find("audio-exp-order-badge").is_some()
                && after_order_surf[3] >= 120.
                && (after_order_surf[2] - before_order_w).abs() < 0.5,
            "switching play order must keep the expanded audio island open & steady: before={before_order_w}, after={after_order_surf:?}"
        );

        // Wheel over the expanded card shows inline liquid volume WITHOUT collapsing the card!
        rt.wheel_event(rune::WheelEvent::new(0., 48.).at(cx, cy).notch(true));
        rt.frame(0.1);
        assert!(
            rt.find("audio-live-volume").is_some()
                && rt.find("audio-scrub").is_some()
                && rt.find("audio-island-controls").is_some()
                && rect_of(&rt, "audio-island-surface")[3] >= 120.
        );

        // Clicking the circular spinning vinyl disc in expanded state returns directly to main window!
        rt.frame(1.5);
        rt.pointer_move(cx, cy);
        rt.frame(0.5);
        tap(&mut rt, "audio-island-cover");
        rt.frame(0.15);
        assert_eq!(rt.state.mini_mode, crate::MiniMode::None);

        // 3. When minimize_to_mini is enabled, clicking "min" while playing audio enters AudioIsland.
        rt.update(|s, _| s.settings.minimize_to_mini = true);
        rt.frame(0.1);
        tap(&mut rt, "min");
        rt.frame(0.15);
        assert_eq!(rt.state.mini_mode, crate::MiniMode::AudioIsland);

        // Stay in the existing window until the incoming stream is confirmed.
        rt.update(|s, tx| {
            s.open(clip.clone(), tx);
            assert_eq!(s.mini_mode, crate::MiniMode::AudioIsland);
            assert_eq!(s.media.phase, ktp_core::Phase::Opening);
            let mut loaded = s.media.clone();
            loaded.phase = ktp_core::Phase::Playing;
            s.update_playback(loaded, tx);
        });
        rt.frame(0.15);
        assert_eq!(rt.state.mini_mode, crate::MiniMode::VideoPip);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn audio_island_edge_aware_expansion_pins_screen_edges_and_never_overflows() {
        let mut rt = window(Player::new(None), (AUDIO_OVERLAY_W, AUDIO_OVERLAY_H));
        rt.update(|s, tx| {
            s.ready = true;
            s.media.file = Some(std::path::Path::new("01. Queen - Bohemian Rhapsody.flac").into());
            s.media.phase = ktp_core::Phase::Playing;
            s.media.duration = 355.;
            s.media.time = 10.;
            s.media.album_art_only = true;
            s.lyrics.query = Some(crate::lyrics::SongQuery {
                title: "Bohemian Rhapsody".into(),
                artist: Some("Queen".into()),
                album: Some("A Night at the Opera".into()),
                duration: 355.,
            });
            s.enter_mini(tx);
        });
        rt.frame(0.3);

        let rect_of = |rt: &Runtime<Player>, key: &str| -> [f32; 4] {
            rt.elements()
                .iter()
                .find(|e| e.key.as_deref() == Some(key))
                .unwrap_or_else(|| panic!("missing {key}"))
                .rect
        };

        // 1. Verify FULL song title + artist are displayed cleanly without chopping artist.
        let stage = rect_of(&rt, "audio-lyric-stage");
        let artist_style = TextStyle::new(12., 400.).lh(17.);
        let expected_w = rune::text::advance("Bohemian Rhapsody", TextStyle::new(14., 450.).lh(20.))
            + 5.
            + rune::text::advance("·", artist_style)
            + 5.
            + rune::text::advance("Queen", artist_style);
        assert!(
            stage[2] >= expected_w,
            "resting stage ({}) must fit full title + artist ({expected_w}) without truncation",
            stage[2]
        );

        // 2. Test all 4 edge anchors: pinned edge must stay fixed while expansion blooms inward!
        for (anchor, pin_left, pin_right, pin_top, pin_bottom) in [
            (DockAnchor { x: AnchorX::Center, y: AnchorY::Top }, false, false, true, false),
            (DockAnchor { x: AnchorX::Center, y: AnchorY::Bottom }, false, false, false, true),
            (DockAnchor { x: AnchorX::Left, y: AnchorY::Top }, true, false, true, false),
            (DockAnchor { x: AnchorX::Right, y: AnchorY::Bottom }, false, true, false, true),
        ] {
            rt.update(|s, tx| {
                s.island.audio_island_anchor = anchor;
                s.island.audio_island_hovered = false;
                s.island.audio_island_hover_w = 0.;
                tx.instant();
            });
            rt.frame(0.5);
            let rest = rect_of(&rt, "audio-island-surface");

            rt.update(|s, tx| {
                s.island.audio_island_hovered = true;
                s.island.audio_island_hover_w = rest[2];
                tx.instant();
            });
            rt.frame(0.5);
            let exp = rect_of(&rt, "audio-island-surface");

            assert!(
                exp[0] >= 0.
                    && exp[1] >= 0.
                    && exp[0] + exp[2] <= AUDIO_OVERLAY_W
                    && exp[1] + exp[3] <= AUDIO_OVERLAY_H,
                "expanded card overflowed canvas for {anchor:?}: {exp:?}"
            );
            if pin_top {
                assert!((exp[1] - rest[1]).abs() < 1.0 && exp[1] + exp[3] > rest[1] + rest[3] + 60.);
            }
            if pin_bottom {
                assert!(
                    ((exp[1] + exp[3]) - (rest[1] + rest[3])).abs() < 1.0 && exp[1] < rest[1] - 60.,
                    "bottom anchor must bloom UPWARD: rest={rest:?} exp={exp:?}"
                );
            }
            if pin_left {
                assert!(
                    (exp[0] - rest[0]).abs() < 1.0 && exp[0] + exp[2] > rest[0] + rest[2] + 40.,
                    "left anchor must bloom RIGHTWARD: rest={rest:?} exp={exp:?}"
                );
            }
            if pin_right {
                assert!(
                    ((exp[0] + exp[2]) - (rest[0] + rest[2])).abs() < 1.0 && exp[0] < rest[0] - 40.,
                    "right anchor must bloom LEFTWARD: rest={rest:?} exp={exp:?}"
                );
            }
        }

        // 3. Verify screen-edge auto-detection & clamping against a 1920x1040 monitor work area.
        let work = [0., 0., 1920., 1040.];
        let (a_top, f_top) = resolve_anchor_and_frame([860., 12., 200., 40.], work, AUDIO_OVERLAY_W, AUDIO_OVERLAY_H);
        assert_eq!(a_top, DockAnchor { x: AnchorX::Center, y: AnchorY::Top });
        assert!(f_top[0] >= 0. && f_top[1] >= 0. && f_top[0] + AUDIO_OVERLAY_W <= 1920.);

        let (a_bot, f_bot) = resolve_anchor_and_frame([860., 1010., 200., 40.], work, AUDIO_OVERLAY_W, AUDIO_OVERLAY_H);
        assert_eq!(a_bot, DockAnchor { x: AnchorX::Center, y: AnchorY::Bottom });
        assert!(f_bot[1] + AUDIO_OVERLAY_H <= 1040. && f_bot[1] >= 0.);

        let (a_left, f_left) = resolve_anchor_and_frame([-40., 300., 200., 40.], work, AUDIO_OVERLAY_W, AUDIO_OVERLAY_H);
        assert_eq!(a_left, DockAnchor { x: AnchorX::Left, y: AnchorY::Top });
        assert!(f_left[0] >= 0.);

        let (a_br, f_br) = resolve_anchor_and_frame([1850., 1020., 200., 40.], work, AUDIO_OVERLAY_W, AUDIO_OVERLAY_H);
        assert_eq!(a_br, DockAnchor { x: AnchorX::Right, y: AnchorY::Bottom });
        assert!(f_br[0] + AUDIO_OVERLAY_W <= 1920. && f_br[1] + AUDIO_OVERLAY_H <= 1040.);
    }

    #[test]
    fn scoped_equalizer_isolates_audio_and_video_settings_and_supports_band_drag() {
        use crate::settings::{EqPreset, EqScope, EqScopeMode};

        // 1. Video playback uses Global Video EQ by default from the expanded dock button.
        let mut rt = fixture((992., 558.));
        rt.frame(0.3);
        assert!(rt.find("equalizer").is_some(), "expanded video dock must expose equalizer button");
        tap(&mut rt, "equalizer");
        rt.frame(0.3);
        assert_eq!(rt.state.panel, Some(Panel::Equalizer));
        assert!(rt.find("equalizer-flyout").is_some());
        assert!(window_glass(&rt, "equalizer-flyout").is_some());
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.text.as_deref() == Some("视频均衡器"))
        );

        tap(&mut rt, "eq-preset-builtin-vocal");
        rt.frame(0.2);
        assert!(rt.state.settings.video_eq.enabled);
        assert_eq!(rt.state.settings.video_eq.preset, EqPreset::Vocal);
        assert!(!rt.state.settings.audio_eq.enabled);

        // 2. Switching to audio media activates Global Audio EQ independently.
        rt.update(|s, tx| {
            s.media.video = None;
            s.media.album_art_only = false;
            s.media.audio = Some(ktp_core::AudioInfo {
                title: Some("潮汐之外".into()),
                artist: Some("测试乐队".into()),
                ..Default::default()
            });
            s.media.tracks = vec![ktp_core::Track {
                id: 1,
                title: "FLAC".into(),
                audio: true,
            }]
            .into();
            tx.instant();
        });
        rt.frame(0.3);
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.text.as_deref() == Some("音乐均衡器"))
        );
        tap(&mut rt, "eq-preset-builtin-bass");
        rt.frame(0.2);
        assert!(rt.state.settings.audio_eq.enabled);
        assert_eq!(rt.state.settings.audio_eq.preset, EqPreset::Bass);
        assert_eq!(rt.state.settings.video_eq.preset, EqPreset::Vocal);

        // 3. Dragging band 0 creates a custom curve -> save it into the preset pool!
        let band0 = rt
            .elements()
            .iter()
            .find(|e| e.key.as_deref() == Some("eq-band-0"))
            .unwrap()
            .rect;
        let bx = band0[0] + band0[2] * 0.5;
        let top_y = band0[1] + 14.;
        rt.pointer_down(bx, top_y);
        rt.pointer_move(bx, top_y);
        rt.pointer_up(bx, top_y);
        rt.frame(0.2);
        assert_eq!(rt.state.settings.audio_eq.preset, EqPreset::Custom);
        assert!(rt.state.settings.audio_eq.bands[0] >= 20);

        tap(&mut rt, "eq-action-save");
        rt.frame(0.2);
        assert!(rt.find("eq-save-drawer").is_some());
        rt.update(|s, _| {
            s.eq_save_input = rune::TextEdit::new("我的深夜调音");
        });
        rt.frame(0.1);
        tap(&mut rt, "eq-save-confirm");
        rt.frame(0.2);
        assert!(
            rt.state
                .eq_store
                .presets
                .iter()
                .any(|p| p.name == "我的深夜调音" && p.bands[0] >= 20),
            "custom preset must be saved to preset pool"
        );

        // 4. Import an AI/JSON preset directly through the inline import drawer!
        tap(&mut rt, "eq-action-import");
        rt.frame(0.2);
        assert!(rt.find("eq-import-drawer").is_some());
        rt.update(|s, _| {
            s.eq_import_input = rune::TextEdit::new(
                r#"{"name": "AI 通透女声", "bands": [-1, 0, 1, 2, 3.5, 4, 3, 2, 1, 0]}"#,
            );
        });
        rt.frame(0.1);
        tap(&mut rt, "eq-import-confirm");
        rt.frame(0.2);
        assert!(
            rt.state
                .eq_store
                .presets
                .iter()
                .any(|p| p.name == "AI 通透女声"),
            "imported AI preset must appear in preset pool"
        );
        assert_eq!(rt.state.settings.audio_eq.bands[5], 8);

        // 5. Manage mode lets users delete built-in presets and restore them cleanly.
        tap(&mut rt, "eq-action-manage");
        rt.frame(0.2);
        tap(&mut rt, "eq-del-builtin-jazz");
        rt.frame(0.2);
        assert!(!rt.state.eq_store.presets.iter().any(|p| p.id == "builtin-jazz"));
        assert!(rt.find("eq-action-restore").is_some());
        tap(&mut rt, "eq-action-restore");
        rt.frame(0.2);
        assert!(rt.state.eq_store.presets.iter().any(|p| p.id == "builtin-jazz"));

        // 6. Settings page supports switching scope mode: Global / Playlist / File.
        rt.key(Key::Function(2).into());
        rt.frame(0.3);
        tap(&mut rt, "settings-search");
        rt.key(Key::Text("均衡器".into()).into());
        rt.frame(0.2);
        assert!(rt.find("settings-equalizer").is_some());
        assert_eq!(rt.state.settings.eq_scope_mode, EqScopeMode::Global);
        tap(&mut rt, "eq-scope-mode-dropdown");
        rt.frame(0.15);
        assert!(rt.find("eq-scope-mode-menu").is_some());
        tap(&mut rt, "eq-scope-mode-1");
        rt.frame(0.2);
        assert_eq!(rt.state.settings.eq_scope_mode, EqScopeMode::Playlist);
        tap(&mut rt, "eq-scope-mode-dropdown");
        rt.frame(0.15);
        tap(&mut rt, "eq-scope-mode-2");
        rt.frame(0.2);
        assert_eq!(rt.state.settings.eq_scope_mode, EqScopeMode::File);
        assert_eq!(rt.state.eq_settings_scope, EqScope::Audio);
        tap(&mut rt, "eq-scope-video");
        rt.frame(0.2);
        assert_eq!(rt.state.eq_settings_scope, EqScope::Video);

        // Per-file scope isolates each file's EQ from global audio_eq!
        rt.update(|s, tx| {
            s.appearance(false, tx);
            s.media.file = Some(std::path::PathBuf::from("C:\\Music\\TrackA.flac").into());
            s.panel = Some(Panel::Equalizer);
            s.eq_panel_mode = crate::EqPanelMode::None;
            tx.instant();
        });
        rt.frame(0.2);
        tap(&mut rt, "eq-preset-builtin-rock");
        rt.frame(0.2);
        assert_eq!(
            rt.state
                .eq_store
                .file_get("c:\\music\\tracka.flac")
                .unwrap()
                .bands,
            EqPreset::Rock.half_db_bands()
        );
        // Global audio_eq stayed on the AI preset and was NOT overwritten by per-file edit!
        assert_eq!(rt.state.settings.audio_eq.bands[5], 8);
    }

    #[test]
    fn stress_state_machine_chaos_and_extreme_viewports() {
        let assert_sane_rects = |rt: &Runtime<Player>, ctx: &str| {
            for e in rt.elements() {
                for v in e.rect {
                    assert!(
                        v.is_finite(),
                        "non-finite rect {:?} on {:?} during {ctx}",
                        e.rect,
                        e.key
                    );
                }
                assert!(
                    e.rect[2] >= 0. && e.rect[3] >= 0.,
                    "negative dimensions {:?} on {:?} during {ctx}",
                    e.rect,
                    e.key
                );
            }
        };

        let mut rt = window(Player::new(None), (992., 558.));
        // 1. Welcome -> New Playlist modal -> close -> Settings all tabs & dropdowns across all TextScales.
        for &scale in &[
            crate::settings::TextScale::Compact,
            crate::settings::TextScale::Standard,
            crate::settings::TextScale::Comfortable,
            crate::settings::TextScale::Large,
        ] {
            rt.update(|s, tx| {
                s.settings.text_scale = scale;
                s.settings.scheme = if matches!(scale, crate::settings::TextScale::Large) {
                    rune::ColorScheme::Dark
                } else {
                    rune::ColorScheme::Light
                };
                s.appearance(true, tx);
            });
            rt.frame(0.15);
            for tab in [
                crate::SettingsTab::Appearance,
                crate::SettingsTab::Island,
                crate::SettingsTab::Playback,
                crate::SettingsTab::Library,
                crate::SettingsTab::Help,
                crate::SettingsTab::About,
            ] {
                rt.update(|s, tx| {
                    s.settings_ui.tab = tab;
                    s.settings_ui.open_dropdown = match tab {
                        crate::SettingsTab::Appearance => Some("text-scale"),
                        crate::SettingsTab::Island => Some("delay"),
                        crate::SettingsTab::Playback => Some("eq-scope-mode"),
                        _ => None,
                    };
                    tx.instant();
                });
                rt.frame(0.1);
                assert_sane_rects(&rt, &format!("settings-{scale:?}-{tab:?}"));
            }
        }

        // 2. Rapidly test extreme viewport sizes across Video, Audio, Settings dialog, EQ, PiP & Audio Island.
        let viewports = [(320., 200.), (400., 280.), (784., 468.), (992., 558.), (1920., 1080.)];
        for (vw, vh) in viewports {
            let mut v_rt = fixture((vw, vh));
            v_rt.frame(0.1);
            assert_sane_rects(&v_rt, &format!("video-{vw}x{vh}"));
            v_rt.update(|s, tx| {
                s.expand(tx);
                s.show(Panel::Equalizer);
                s.set_eq_panel_mode(crate::EqPanelMode::Import, tx);
            });
            v_rt.frame(0.15);
            assert_sane_rects(&v_rt, &format!("video-eq-{vw}x{vh}"));
            v_rt.update(|s, tx| {
                s.appearance(true, tx);
                s.settings_ui.tab = crate::SettingsTab::Playback;
                s.settings_ui.open_dropdown = Some("jump");
            });
            v_rt.frame(0.15);
            assert_sane_rects(&v_rt, &format!("video-settings-dialog-{vw}x{vh}"));
            v_rt.update(|s, tx| {
                s.appearance(false, tx);
                s.enter_mini(tx);
            });
            v_rt.frame(0.15);
            assert_sane_rects(&v_rt, &format!("video-pip-{vw}x{vh}"));
        }

        // 3. 120-step rapid state-machine chaos storm on Audio + Video + Flyouts + A-B + Rotate + Volume overscroll.
        let mut chaos = fixture((992., 558.));
        chaos.frame(0.1);
        for step in 0..120 {
            chaos.update(|s, tx| match step % 12 {
                0 => s.expand(tx),
                1 => s.show(Panel::Equalizer),
                2 => s.set_eq_panel_mode(crate::EqPanelMode::Save, tx),
                3 => s.set_eq_panel_mode(crate::EqPanelMode::Manage, tx),
                4 => s.show(Panel::Tracks),
                5 => s.show(Panel::Info),
                6 => s.appearance(true, tx),
                7 => s.escape_settings(tx),
                8 => s.rotate_video(tx),
                9 => s.cycle_ab_loop(tx),
                10 => {
                    s.media.volume = if step % 24 == 10 { 0. } else { 100. };
                    s.change_volume(if step % 24 == 10 { -10. } else { 10. }, tx);
                }
                _ => {
                    s.panel = None;
                    s.enter_mini(tx);
                    s.exit_mini(tx);
                }
            });
            chaos.frame(0.05);
            if step % 15 == 0 {
                assert_sane_rects(&chaos, &format!("chaos-step-{step}"));
            }
        }
        assert_sane_rects(&chaos, "chaos-final");
    }

    #[test]
    fn stress_paused_video_and_audio_settle_to_zero_idle_redraw() {
        // Paused video should settle after toast/transition timers expire and stop marking frames dirty.
        let mut vid = fixture((992., 558.));
        vid.update(|s, tx| {
            s.media.phase = ktp_core::Phase::Paused;
            s.toast = None;
            s.return_frame = None;
            tx.instant();
        });
        for _ in 0..30 {
            vid.frame(0.2);
        }
        let mut dirty_count = 0;
        for _ in 0..10 {
            let mut d = false;
            vid.update(|s, tx| {
                d = s.poll(tx.clock(), tx);
            });
            if d {
                dirty_count += 1;
            }
            vid.frame(0.2);
        }
        assert_eq!(
            dirty_count, 0,
            "paused video should not spin idle redraws after settling"
        );

        // Paused audio (main music UI) must also settle cleanly to 0 idle redraws.
        let mut aud = fixture((992., 558.));
        aud.update(|s, tx| {
            s.media.file = Some(std::path::PathBuf::from("C:\\Music\\Test.flac").into());
            s.media.video = None;
            s.media.audio = Some(ktp_core::AudioInfo {
                title: Some("Test".into()),
                artist: Some("Artist".into()),
                album: Some("Album".into()),
                codec: Some("flac".into()),
                sample_rate: Some(48_000),
                channels: Some(2),
                bitrate: Some(900_000),
                embedded_lyrics: None,
            });
            s.media.phase = ktp_core::Phase::Paused;
            s.toast = None;
            s.return_frame = None;
            tx.instant();
        });
        for _ in 0..30 {
            aud.frame(0.2);
        }
        let mut aud_dirty = 0;
        for _ in 0..10 {
            let mut d = false;
            aud.update(|s, tx| {
                d = s.poll(tx.clock(), tx);
            });
            if d {
                aud_dirty += 1;
            }
            aud.frame(0.2);
        }
        assert_eq!(
            aud_dirty, 0,
            "paused audio should not spin idle redraws after settling"
        );
    }

    #[test]
    fn update_island_appears_in_top_bar_expands_notes_and_reopens_from_about() {
        let mut rt = window(Player::new(None), (992., 558.));
        assert!(rt.find("update-island").is_none());

        // Inject a newer GitHub Release with a rich 25+ line multi-section changelog.
        let mut long_notes = String::from("## 新功能与重大改进\n");
        for n in 1..=22 {
            long_notes.push_str(&format!(
                "- 第 {n} 项更新说明：支持长文本自动换行并在更新岛内流畅向下滚动查看更多内容（Player Land v0.2.0 完整日志）\n"
            ));
        }
        rt.update(move |s, tx| {
            s.updater.set_preview_release(
                crate::updater::ReleaseInfo {
                    tag: "v0.2.0".into(),
                    title: "Player Land v0.2.0".into(),
                    notes: long_notes.clone(),
                    url: "https://github.com/zhangyuzhangyu233/Player-Land/releases/tag/v0.2.0".into(),
                    download_url: Some(
                        "https://github.com/zhangyuzhangyu233/Player-Land/releases/download/v0.2.0/PlayerLand-Windows-x64.zip".into(),
                    ),
                    asset_name: Some("PlayerLand-Windows-x64.zip".into()),
                    published_at: Some("2026-12-22".into()),
                    is_prerelease: false,
                    is_patch: false,
                    revision_stamp: None,
                },
                false,
            );
            tx.animated();
        });
        rt.frame(0.2);

        let pill = rt
            .elements()
            .iter()
            .find(|e| e.key.as_deref() == Some("update-island"))
            .expect("top-bar update island pill should be visible")
            .rect;
        assert!(pill[1] < 24. && pill[3] <= 34., "pill should sit cleanly inside top bar: {pill:?}");
        assert!(
            ((pill[0] + pill[2] * 0.5) - 992. * 0.5).abs() < 2.0,
            "pill should be horizontally centered"
        );

        // Clicking the pill morphs the SAME keyed `update-island` smoothly on a spring curve.
        tap(&mut rt, "update-island");
        rt.frame(0.06);
        let mid_rect = rt
            .elements()
            .iter()
            .find(|e| e.key.as_deref() == Some("update-island"))
            .unwrap()
            .rect;
        rt.frame(0.6);
        let full_rect = rt
            .elements()
            .iter()
            .find(|e| e.key.as_deref() == Some("update-island"))
            .unwrap()
            .rect;
        assert!(
            mid_rect[2] > pill[2] && mid_rect[3] > pill[3],
            "update island should continuously morph from pill to expanded card: pill={pill:?} mid={mid_rect:?} full={full_rect:?}"
        );
        assert!(rt.state.updater.expanded);
        assert!(rt.find("update-island-notes").is_some());
        assert!(rt.find("update-island-download").is_some());

        // Verify ALL 22 bullets exist (not cut at 18), wrap within notes_box bounds (zero horizontal overflow),
        // and scroll down smoothly via mouse wheel.
        let notes_rect = rt
            .elements()
            .iter()
            .find(|e| e.key.as_deref() == Some("update-island-notes"))
            .unwrap()
            .rect;
        let first_before = rt
            .elements()
            .iter()
            .find(|e| e.key.as_deref() == Some("update-note-1"))
            .unwrap()
            .rect;
        assert!(
            first_before[0] + first_before[2] <= notes_rect[0] + notes_rect[2] + 0.5,
            "wrapped note bullet must not overflow right edge: note={first_before:?} box={notes_rect:?}"
        );
        assert!(
            rt.find("update-note-22").is_some(),
            "long changelog beyond 18 lines must remain accessible by scrolling"
        );
        rt.wheel_event(
            rune::WheelEvent::new(0., -180.)
                .at(notes_rect[0] + notes_rect[2] * 0.5, notes_rect[1] + notes_rect[3] * 0.5)
                .notch(true),
        );
        rt.frame(0.15);
        let first_after = rt
            .elements()
            .iter()
            .find(|e| e.key.as_deref() == Some("update-note-1"))
            .unwrap()
            .rect;
        assert!(
            first_after[1] < first_before[1] - 10.,
            "scrolling down inside update notes should move content upward: before={} after={}",
            first_before[1],
            first_after[1]
        );

        // Esc collapses the expanded update island back to the top-bar pill.
        rt.key(Key::Escape.into());
        rt.frame(0.2);
        assert!(!rt.state.updater.expanded && rt.find("update-island").is_some());

        // Re-expand and click "下载并重启更新" -> starts in-app download progress directly inside the island.
        tap(&mut rt, "update-island");
        rt.frame(0.5);
        tap(&mut rt, "update-island-download");
        rt.frame(0.2);
        assert!(rt.state.updater.download.is_active());
        assert!(rt.find("update-island-progress").is_some());
        // The collapsed update pill keeps its status text without an outline.
        tap(&mut rt, "update-island-hide-bg");
        rt.frame(0.4);
        assert!(
            !rt.state.updater.expanded
                && rt.find("update-island").is_some()
                && rt.find("update-island-pill-body").is_some()
                && rt.find("update-island-ring").is_none()
        );
        rt.update(|s, tx| {
            s.updater.set_preview_download(crate::updater::DownloadState::Idle);
            tx.instant();
        });
        rt.frame(0.1);

        // Re-expand and dismiss ("稍后提醒") hides the pill for this session.
        tap(&mut rt, "update-island");
        rt.frame(0.5);
        tap(&mut rt, "update-island-dismiss");
        rt.frame(0.2);
        assert!(rt.find("update-island").is_none());

        // Opening Settings -> About -> "查看更新" re-opens the expanded update island.
        tap(&mut rt, "settings");
        rt.frame(0.2);
        tap(&mut rt, "tab-about");
        rt.frame(0.2);
        assert!(rt.find("about-check-update").is_some());
        tap(&mut rt, "about-check-update");
        rt.frame(0.25);
        assert!(rt.state.updater.expanded && rt.find("update-island-notes").is_some());
    }

    #[test]
    fn music_controls_retain_glass_when_returning_from_search() {
        let mut rt = music_window((992., 558.), "");
        rt.update(|s, tx| s.open_omni_overlay(tx));
        rt.frame(0.6);
        rt.update(|s, tx| {
            s.close_omni_overlay(tx);
            s.reveal(tx);
            s.expand(tx);
        });
        for _ in 0..16 {
            rt.frame(1. / 60.);
            for key in ["music-dock-light", "file-liquid-glass"] {
                assert!(window_glass(&rt, key).is_some(), "{key} lost its backdrop during entry");
            }
        }
    }

    #[test]
    fn dock_and_music_island_collapse_stay_centered_without_snap() {
        let bounds_of = |rt: &Runtime<Player>, key: &str| {
            rt.elements()
                .into_iter()
                .find(|e| e.key.as_deref() == Some(key))
                .unwrap_or_else(|| panic!("missing {key}"))
                .rect
        };

        // 1. Audio dock: full progress bar -> playback island pill collapses symmetrically in place.
        let mut rt = music_window(
            (994., 558.),
            "[00:01]Feels like insomnia\n[00:10]ah ah ah",
        );
        let dock_rect = bounds_of(&rt, "dock");
        let expected_cx = dock_rect[0] + dock_rect[2] * 0.5;
        rt.update(|s, tx| {
            s.island.expanded = false;
            tx.animated();
        });
        for dt in [0.02, 0.03, 0.04, 0.05, 0.08, 0.25] {
            rt.frame(dt);
            let surf = bounds_of(&rt, "island-surface");
            let glass = bounds_of(&rt, "music-dock-light");
            let surf_cx = surf[0] + surf[2] * 0.5;
            let glass_cx = glass[0] + glass[2] * 0.5;
            assert!(
                (surf_cx - expected_cx).abs() < 0.75,
                "audio island-surface drifted at dt={dt}: surf_cx={surf_cx} expected={expected_cx}"
            );
            assert!(
                (glass_cx - expected_cx).abs() < 0.75,
                "music-dock-light drifted at dt={dt}: glass_cx={glass_cx} expected={expected_cx}"
            );
            assert!(
                (glass[0] - surf[0]).abs() < 0.75 && (glass[2] - surf[2]).abs() < 0.75,
                "music-dock-light decoupled from island-surface at dt={dt}: glass={glass:?} surf={surf:?}"
            );
        }

        // 2. Floating music island: expanded card -> collapsed pill keeps glass & spinning disc locked.
        rt.update(|s, tx| {
            s.enter_mini(tx);
        });
        rt.frame(0.5);
        rt.update(|s, tx| {
            s.island.audio_island_hovered = true;
            tx.animated();
        });
        rt.frame(0.5);
        let exp_surf = bounds_of(&rt, "audio-island-surface");
        let island_cx = exp_surf[0] + exp_surf[2] * 0.5;
        rt.update(|s, tx| {
            s.island.audio_island_hovered = false;
            tx.animated();
        });
        for dt in [0.02, 0.03, 0.05, 0.08, 0.25] {
            rt.frame(dt);
            let surf = bounds_of(&rt, "audio-island-surface");
            let rim = bounds_of(&rt, "music-rim");
            let cover = bounds_of(&rt, "audio-island-cover");
            let spin = bounds_of(&rt, "audio-disc-spin");
            let surf_cx = surf[0] + surf[2] * 0.5;
            assert!(
                (surf_cx - island_cx).abs() < 0.75,
                "floating music island center drifted at dt={dt}: {surf_cx} vs {island_cx}"
            );
            assert!(
                (rim[0] - surf[0]).abs() < 0.75 && (rim[2] - surf[2]).abs() < 0.75,
                "music-rim decoupled from audio-island-surface at dt={dt}: rim={rim:?} surf={surf:?}"
            );
            let spin_cx = spin[0] + spin[2] * 0.5;
            let spin_cy = spin[1] + spin[3] * 0.5;
            let cover_cx = cover[0] + cover[2] * 0.5;
            let cover_cy = cover[1] + cover[3] * 0.5;
            assert!(
                (spin_cx - cover_cx).abs() < 0.75 && (spin_cy - cover_cy).abs() < 0.75,
                "audio-disc-spin center drifted from audio-island-cover at dt={dt}: spin={spin:?} cover={cover:?}"
            );
            assert!(
                spin[2] >= cover[2] - 0.75 && spin[3] >= cover[3] - 0.75,
                "audio-disc-spin snapped smaller than audio-island-cover at dt={dt}: spin={spin:?} cover={cover:?}"
            );
        }
    }

    #[test]
    fn flyout_and_seek_droplet_mount_apple_liquid_glass_surfaces() {
        let mut rt = fixture((992., 558.));
        rt.frame(0.3);

        // 1. Speed / Tracks flyouts and the floating left Chapters/Playlist sidebar mount
        //    pixel-locked Liquid Glass layers.
        for panel in [Panel::Speed, Panel::Tracks, Panel::Chapters] {
            rt.update(|s, tx| {
                s.panel = Some(panel);
                tx.animated();
            });
            rt.frame(0.2);
            let key = if panel == Panel::Chapters { "left-sidebar" } else { "flyout" };
            assert!(
                window_glass(&rt, key).is_some(),
                "{panel:?} glass must match {key} bounds and sample the window"
            );
        }

        // 2. Active seek scrubbing mounts the transient Clear Liquid Glass droplet lens and
        //    dismisses it cleanly when released.
        rt.update(|s, tx| {
            s.panel = None;
            tx.animated();
        });
        rt.frame(0.2);
        assert!(rt.find("seek-lens-droplet").is_none());
        let (sx, sy) = rt.find("seek").unwrap();
        rt.pointer_down(sx, sy);
        rt.frame(0.1);
        assert!(
            rt.find("seek-lens-droplet").is_some(),
            "active seek scrubbing must mount transient Liquid Glass droplet lens"
        );
        rt.pointer_up(sx, sy);
        rt.frame(0.25);
        assert!(
            rt.find("seek-lens-droplet").is_none(),
            "seek droplet lens must dismiss cleanly after scrub release"
        );

        // 3. Hovering the seek bar mounts a Liquid Glass preview pill.
        rt.pointer_move(sx, sy);
        rt.frame(0.1);
        assert!(
            rt.find("preview-liquid-glass").is_some(),
            "seek preview bubble must mount preview-liquid-glass"
        );

        // 4. Opening Settings over playback mounts AdaptiveRegular Liquid Glass.
        rt.update(|s, tx| s.appearance(true, tx));
        rt.frame(0.2);
        assert!(
            window_glass(&rt, "settings-dialog").is_some(),
            "in-playback settings glass must sample the video"
        );

        // 5. Floating Music Island active seek scrubbing mounts transient audio-seek-lens-droplet.
        let mut mrt = music_window((680., 192.), "[00:01]Feels like insomnia\n[00:10]ah ah ah");
        mrt.update(|s, tx| {
            s.enter_mini(tx);
        });
        mrt.frame(0.4);
        mrt.update(|s, tx| {
            s.island.audio_island_hovered = true;
            tx.animated();
        });
        mrt.frame(0.5);
        assert!(mrt.find("audio-seek-lens-droplet").is_none());
        let (asx, asy) = mrt.find("audio-scrub").expect("expanded audio island must expose audio-scrub");
        mrt.pointer_down(asx, asy);
        mrt.frame(0.1);
        assert!(
            mrt.find("audio-seek-lens-droplet").is_some(),
            "active audio island scrubbing must mount transient Liquid Glass droplet lens"
        );
        mrt.pointer_up(asx, asy);
        mrt.frame(0.25);
        assert!(
            mrt.find("audio-seek-lens-droplet").is_none(),
            "audio seek droplet lens must dismiss cleanly after release"
        );
    }

    #[test]
    fn appearance_liquid_glass_tuning_presets_reset_and_sliders() {
        let mut rt = window(Player::new(None), (992., 558.));
        tap(&mut rt, "settings");
        rt.frame(0.4);
        assert_eq!(rt.state.settings_ui.tab, crate::SettingsTab::Appearance);
        assert!(window_glass(&rt, "settings-dialog").is_some());
        assert!(rt.state.settings.glass);
        assert_eq!(
            rt.state.settings.glass_tuning,
            crate::settings::LiquidGlassTuning::STANDARD
        );
        assert!(
            rt.find("glass-tuning-panel").is_some(),
            "Liquid Glass tuning panel must be visible when glass is enabled"
        );

        // Preset buttons apply calibrated optical profiles immediately.
        tap(&mut rt, "glass-preset-clear");
        rt.frame(0.2);
        assert_eq!(
            rt.state.settings.glass_tuning,
            crate::settings::LiquidGlassTuning::CLEAR
        );

        tap(&mut rt, "glass-preset-deep");
        rt.frame(0.2);
        assert_eq!(
            rt.state.settings.glass_tuning,
            crate::settings::LiquidGlassTuning::DEEP
        );

        // Reset restores exact 100% standard defaults.
        tap(&mut rt, "glass-tuning-reset");
        rt.frame(0.2);
        assert_eq!(
            rt.state.settings.glass_tuning,
            crate::settings::LiquidGlassTuning::STANDARD
        );

        // Sliders stay tucked cleanly until the user expands "自定义".
        assert!(rt.find("glass-tuning-sliders").is_none());
        tap(&mut rt, "glass-tuning-toggle");
        rt.frame(0.2);
        assert!(rt.find("glass-tuning-sliders").is_some());

        // Dragging the flow slider updates tuning smoothly.
        let flow_rect = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("glass-slider-flow"))
            .expect("flow slider must exist")
            .rect;
        let drag_y = flow_rect[1] + flow_rect[3] * 0.5;
        let right_x = flow_rect[0] + flow_rect[2] * 0.85;
        rt.pointer_down(right_x, drag_y);
        rt.pointer_move(right_x, drag_y);
        rt.frame(0.1);
        assert!(
            rt.state.settings.glass_tuning.flow > 140,
            "expected flow > 140 after dragging right, got {}",
            rt.state.settings.glass_tuning.flow
        );
        rt.pointer_up(right_x, drag_y);
        rt.frame(0.1);

        // Turning off transparent glass hides the tuning panel cleanly.
        tap(&mut rt, "glass");
        rt.frame(0.2);
        assert!(!rt.state.settings.glass);
        assert!(
            rt.find("glass-tuning-panel").is_none(),
            "Liquid Glass tuning panel must hide when glass is disabled"
        );
    }

    #[test]
    fn settings_dropdown_keeps_its_bounds_while_the_button_rebounds() {
        use crate::SettingsTab::{Appearance, Island, Playback};
        for (tab, group) in [
            (Appearance, "text-scale"),
            (Island, "delay"),
            (Playback, "order"),
            (Playback, "jump"),
            (Playback, "volstep"),
            (Playback, "eq-scope-mode"),
        ] {
            let mut rt = window(Player::new(None), (992., 558.));
            rt.update(|s, tx| {
                s.settings.motion = true;
                s.open_settings(tab, tx);
            });
            rt.frame(0.8);
            let (x, y) = rt.find(&format!("{group}-dropdown")).unwrap();
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
            // A tap without a held frame misses the trigger's press scale.
            rt.frame(0.10);
            rt.pointer_up(x, y);
            let keys = [format!("{group}-menu"), format!("{group}-1")];
            let bounds = |rt: &Runtime<Player>| {
                let nodes = rt.elements();
                keys.each_ref().map(|key| {
                    nodes.iter().find(|e| e.key.as_ref() == Some(key)).unwrap().rect
                })
            };
            rt.frame(1. / 60.);
            let first = bounds(&rt);
            for _ in 0..25 {
                rt.frame(1. / 60.);
                for (start, current) in first.into_iter().zip(bounds(&rt)) {
                    assert!(
                        start.iter().zip(current).all(|(a, b)| (a - b).abs() < 0.1),
                        "{group} moved during entry: {start:?} -> {current:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn settings_modal_scrolls_smoothly_and_reveals_all_dropdowns() {
        let mut rt = window(Player::new(None), (992., 558.));
        tap(&mut rt, "settings");
        rt.frame(0.35);
        assert!(
            rt.find("settings-dialog").is_some()
                && window_glass(&rt, "settings-dialog").is_some()
                && rt.find("settings-sidebar").is_some()
        );

        let rect_of = |rt: &Runtime<Player>, key: &str| {
            rt.elements()
                .iter()
                .find(|e| e.key.as_deref() == Some(key))
                .unwrap_or_else(|| panic!("missing {key}"))
                .rect
        };

        // 1. Real mouse wheel scrolling works across tall tabs (Playback, Help, About) and shows scrollbar.
        for (tab_key, probe_key) in [
            ("tab-playback", "order-dropdown"),
            ("tab-help", "key-guide"),
            ("tab-about", "about-page"),
        ] {
            tap(&mut rt, tab_key);
            rt.frame(0.25);
            let host = rect_of(&rt, "settings-scroll-host");
            let before_y = rect_of(&rt, probe_key)[1];
            rt.wheel_event(
                rune::WheelEvent::new(0., -220.)
                    .at(host[0] + host[2] * 0.5, host[1] + host[3] * 0.5)
                    .notch(true),
            );
            rt.frame(0.25);
            let after_y = rect_of(&rt, probe_key)[1];
            assert!(
                after_y < before_y - 20.,
                "{tab_key} failed to scroll on mouse wheel: before={before_y} after={after_y}"
            );
            assert!(
                rt.find("settings-scrollbar").is_some()
                    && rt.find("settings-scrollbar-thumb").is_some(),
                "{tab_key} should render interactive overlay scrollbar when overflowing"
            );
        }

        // 2. Every dropdown across Appearance, Island, and Playback floats cleanly above cards
        //    without stretching card layout, stays inside dialog bounds, and updates settings cleanly.
        tap(&mut rt, "tab-appearance");
        rt.frame(0.25);
        let glass_y_before = rect_of(&rt, "glass")[1];
        tap(&mut rt, "text-scale-dropdown");
        rt.frame(0.25);
        let glass_y_after = rect_of(&rt, "glass")[1];
        assert!(
            (glass_y_after - glass_y_before).abs() < 0.5,
            "floating dropdown popover must not stretch or shift cards underneath: before={glass_y_before} after={glass_y_after}"
        );
        tap(&mut rt, "text-scale-dropdown");
        rt.frame(0.2);

        // 2b. Verify PS5 / Apple Liquid Glass lead-trail elastic stretch on selection travel.
        let nav_rest_h = rect_of(&rt, "settings-nav-active")[3];
        let scheme_rest_w = rect_of(&rt, "scheme-active")[2];
        let (sc_x, sc_y) = rt.find("scheme-2").unwrap();
        rt.pointer_down(sc_x, sc_y);
        rt.pointer_up(sc_x, sc_y);
        rt.frame(0.06);
        let scheme_mid_w = rect_of(&rt, "scheme-active")[2];
        assert!(
            scheme_mid_w > scheme_rest_w + 4.0,
            "segmented pill should stretch horizontally mid-flight: rest={scheme_rest_w} mid={scheme_mid_w}"
        );
        rt.frame(0.6);
        let (about_x, about_y) = rt.find("tab-about").unwrap();
        rt.pointer_down(about_x, about_y);
        rt.pointer_up(about_x, about_y);
        rt.frame(0.05);
        let nav_mid_h = rect_of(&rt, "settings-nav-active")[3];
        assert!(
            nav_mid_h > nav_rest_h + 4.0,
            "sidebar selection pill should stretch vertically mid-flight: rest={nav_rest_h} mid={nav_mid_h}"
        );
        rt.frame(0.6);

        let dialog_rect = rect_of(&rt, "settings-dialog");
        let dialog_bottom = dialog_rect[1] + dialog_rect[3];
        for (tab_key, group, option_idx) in [
            ("tab-appearance", "text-scale", 2),
            ("tab-island", "delay", 2),
            ("tab-playback", "order", 1),
            ("tab-playback", "jump", 2),
            ("tab-playback", "volstep", 2),
            ("tab-playback", "eq-scope-mode", 1),
        ] {
            tap(&mut rt, tab_key);
            rt.frame(0.25);
            let trigger_key = format!("{group}-dropdown");
            let menu_key = format!("{group}-menu");
            let opt_key = format!("{group}-{option_idx}");
            tap(&mut rt, &trigger_key);
            rt.frame(0.35);
            let menu_rect = rect_of(&rt, &menu_key);
            assert!(
                menu_rect[1] >= dialog_rect[1] && menu_rect[1] + menu_rect[3] <= dialog_bottom + 2.,
                "{menu_key} should float cleanly inside dialog bounds: menu={menu_rect:?} dialog={dialog_rect:?}"
            );
            tap(&mut rt, &opt_key);
            rt.frame(0.2);
            assert!(
                rt.find(&menu_key).is_none(),
                "{menu_key} must close after selecting an option"
            );
        }

        // 3. During playback, scrolling inside Settings scrolls the modal without changing volume,
        //    and scrolling on the scrim outside does not leak through to video volume.
        let mut vrt = fixture((992., 558.));
        vrt.state.media.volume = 60.;
        vrt.frame(0.25);
        vrt.key(Key::Function(2).into());
        vrt.frame(0.35);
        tap(&mut vrt, "tab-playback");
        vrt.frame(0.25);
        let v_host = rect_of(&vrt, "settings-scroll-host");
        let v_before = rect_of(&vrt, "order-dropdown")[1];
        vrt.wheel_event(
            rune::WheelEvent::new(0., -200.)
                .at(v_host[0] + v_host[2] * 0.5, v_host[1] + v_host[3] * 0.5)
                .notch(true),
        );
        vrt.frame(0.25);
        let v_after = rect_of(&vrt, "order-dropdown")[1];
        assert!(v_after < v_before - 20., "in-playback Settings must scroll smoothly");
        assert_eq!(vrt.state.media.volume, 60., "scrolling Settings must not alter video volume");
        let v_dialog = rect_of(&vrt, "settings-dialog");
        vrt.wheel_event(
            rune::WheelEvent::new(0., 120.)
                .at(v_dialog[0] * 0.5, 280.)
                .notch(true),
        );
        vrt.frame(0.15);
        assert_eq!(vrt.state.media.volume, 60., "scrim must isolate background video volume");
    }

    #[test]
    fn voice_wave_fills_only_the_search_field_and_releases_it_on_cancel() {
        use crate::voice::{VoiceInstallState, VoiceSessionState, VoiceTarget};
        for size in [(992., 558.), (400., 280.)] {
            let mut s = Player::new(None);
            s.voice.install = VoiceInstallState::Installed { version: "test".into() };
            s.settings.experimental_mode = true;
            s.settings.voice_input_enabled = true;
            s.settings.motion = true;
            s.home_search = rune::TextEdit::new("保留这段输入");
            let mut rt = window(s, size);
            let rect = |rt: &Runtime<Player>, key: &str| {
                rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key) && !e.exiting)
                    .unwrap_or_else(|| panic!("missing {key}")).rect
            };
            rt.frame(0.5);
            let button = rect(&rt, "home-voice-btn");
            let recent = rect(&rt, "tab-recent");
            assert_eq!(button[1..], recent[1..]);
            assert!(rt.find("dictation-wave").is_none());
            rt.update(|s, _| {
                s.voice.session = VoiceSessionState::Recording { target: VoiceTarget::HomeSearch };
            });
            for _ in 0..24 {
                rt.frame(0.03);
            }
            let field = rect(&rt, "home-search-box");
            let trace = rect(&rt, "dictation-wave");
            let divider = rect(&rt, "home-action-divider");
            let expanded_btn = rect(&rt, "home-voice-btn");
            assert_eq!(trace, field, "rim aura should hug the full search capsule perimeter");
            assert!(
                expanded_btn[2] > button[2] + 15.,
                "voice button itself should bloom smoothly into a waveform pill: idle={button:?} expanded={expanded_btn:?}"
            );
            assert!(
                expanded_btn[0] + expanded_btn[2] <= divider[0] + 1.,
                "expanded voice pill must stay cleanly inside the search zone left of the divider"
            );
            assert_eq!(rect(&rt, "tab-recent"), recent);
            tap(&mut rt, "home-voice-btn");
            assert!(rt.state.voice.is_transcribing());
            assert!(rt.find("dictation-wave").is_some());
            rt.key(Key::Escape.into());
            for _ in 0..36 {
                rt.frame(0.03);
            }
            assert!(!rt.state.voice.is_busy());
            assert_eq!(rt.state.home_search.text, "保留这段输入");
            assert!(rt.find("dictation-wave").is_none());
            assert_eq!(rect(&rt, "home-voice-btn"), button);
        }
    }

    #[test]
    fn offline_live_search_revises_partial_text_and_filters_by_final_title() {
        use crate::voice::{VoiceInstallState, VoiceSessionState, VoiceTarget};
        for size in [(992., 558.), (520., 380.)] {
            let mut s = Player::new(None);
            s.ready = true;
            s.library.record_recent("海边日落.mp4".as_ref(), 0., 60.);
            s.library.record_recent("海边清晨.mp4".as_ref(), 0., 60.);
            s.voice.install = VoiceInstallState::Installed { version: "0.1.3".into() };
            s.settings.experimental_mode = true;
            s.settings.voice_input_enabled = true;
            let target = VoiceTarget::HomeSearch;
            s.voice.session = VoiceSessionState::Recording { target };
            s.voice_pre_text = Some((target, String::new()));
            let mut rt = window(s, size);
            for (i, phrase) in ["搜", "搜索海", "搜索海边", "搜索海边日落。"].into_iter().enumerate() {
                rt.update(move |s, tx| {
                    s.voice.simulate_result(target, phrase, i != 3);
                    s.poll(1. + i as f64, tx);
                });
                rt.frame(0.15);
                if i < 3 {
                    assert_eq!(rt.state.home_search.text, phrase);
                    assert!(rt.find("home-no-results").is_none());
                    assert!(rt.find("home-omni-results").is_none());
                }
            }
            assert_eq!(rt.state.home_search.text, "海边日落");
            assert!(!rt.state.voice.is_busy());
            assert!(rt.find("omni-hit-0").is_some());
            assert!(rt.find("omni-hit-1").is_none());
        }
    }

    #[test]
    fn voice_escape_in_music_island_keeps_the_search_open() {
        use crate::voice::{VoiceInstallState, VoiceSessionState, VoiceTarget};
        let mut s = Player::new(None);
        s.media.phase = ktp_core::Phase::Paused;
        s.media.file = Some(std::path::Path::new("song.flac").into());
        s.mini_mode = crate::MiniMode::AudioIsland;
        s.island.audio_island_search_open = true;
        s.voice.install = VoiceInstallState::Installed { version: "test".into() };
        s.settings.experimental_mode = true;
        s.settings.voice_input_enabled = true;
        s.settings.motion = false;
        s.voice.session = VoiceSessionState::Recording { target: VoiceTarget::AudioIslandSearch };

        let mut rt = window(s, (680., 380.));
        rt.frame(0.1);
        assert!(rt.find("dictation-wave").is_some());
        tap(&mut rt, "audio-island-voice");
        assert!(rt.state.voice.is_transcribing());
        // The independent overlay doesn't have the main window's keyboard handler.
        rt.update(|s, _| {
            s.voice_pre_text = Some((VoiceTarget::AudioIslandSearch, "之前的查询".into()));
            s.island.audio_island_search = rune::TextEdit::new("还未说完");
        });
        rt.on_key = None;
        rt.key(Key::Escape.into());
        rt.frame(0.05);
        assert!(!rt.state.voice.is_busy());
        assert!(rt.find("dictation-wave").is_none());
        assert!(rt.find("audio-island-search").is_some());
        assert_eq!(rt.state.island.audio_island_search.text, "之前的查询");
    }

    #[test]
    fn experimental_voice_input_lifecycle_config_and_search_bar_pinning() {
        let mut s = Player::new(None);
        s.settings.experimental_mode = true;
        let mut rt = window(s, (992., 558.));
        rt.frame(0.2);
        assert!(
            rt.find("home-voice-btn").is_none(),
            "voice button must not appear before the experimental module is installed & enabled"
        );

        // Open Settings -> Experimental: old placeholder BackgroundPlayback is gone;
        // Voice Input module card offers Download + Local Import.
        tap(&mut rt, "settings");
        rt.frame(0.25);
        tap(&mut rt, "tab-experimental");
        rt.frame(0.25);
        assert!(rt.find("experimental-page").is_some());
        assert!(rt.find("experimental-banner").is_some());
        assert!(rt.find("background-playback").is_none());
        assert!(rt.find("voice-input-card").is_some());
        assert!(rt.find("voice-download-btn").is_some());
        assert!(rt.find("voice-import-btn").is_some());
        assert!(rt.find("voice-api-config-panel").is_none());

        // Simulate module installation and toggle Voice Input ON.
        rt.update(|s, tx| {
            s.voice.install = crate::voice::VoiceInstallState::Installed {
                version: "0.1.0".into(),
            };
            tx.animated();
        });
        rt.frame(0.2);
        assert!(rt.find("voice-input-toggle").is_some());
        assert!(rt.find("voice-uninstall-btn").is_some());
        tap(&mut rt, "voice-input-toggle");
        rt.frame(0.25);
        assert!(rt.state.settings.voice_input_enabled);
        assert!(rt.find("voice-api-config-panel").is_some());
        assert!(rt.find("voice-api-endpoint").is_none());
        assert!(rt.state.voice.config.is_ready() && !rt.state.voice.config.use_api);
        tap(&mut rt, "voice-api-mode");
        rt.frame(0.25);
        assert!(rt.find("voice-api-endpoint").is_some());
        assert!(rt.find("voice-api-key").is_some());
        assert!(rt.find("voice-api-model").is_some());
        assert!(rt.find("voice-test-btn").is_some());

        // Universal 3-field BYOK panel has no vendor preset clutter and accepts any API directly.
        assert!(rt.find("voice-preset-gemini").is_none());
        assert!(rt.find("voice-preset-openai").is_none());
        tap(&mut rt, "voice-api-endpoint");
        rt.key(Key::Text("https://open.bigmodel.cn/api/paas/v4/audio/transcriptions".into()).into());
        rt.frame(0.1);
        assert_eq!(
            rt.state.voice.config.endpoint,
            "https://open.bigmodel.cn/api/paas/v4/audio/transcriptions"
        );

        rt.update(|s, tx| {
            s.settings_ui.voice_endpoint = rune::TextEdit::new("https://api.deepseek.com");
            s.sync_voice_config_from_inputs(tx);
        });
        rt.frame(0.2);
        assert!(rt.find("voice-deepseek-hint").is_some());
        assert!(rt.find("voice-api-model").is_none());

        // Close Settings -> voice button is now fixed inside the Home search bar!
        rt.key(Key::Escape.into());
        rt.frame(0.25);
        assert!(!rt.state.settings_ui.is_open());
        assert!(
            rt.find("home-voice-btn").is_some(),
            "voice button must be fixed inside home-search-box once enabled"
        );

        // Clicking voice button without an API key opens Settings -> Experimental directly.
        tap(&mut rt, "home-voice-btn");
        rt.frame(0.25);
        assert!(
            rt.state.settings_ui.is_open()
                && rt.state.settings_ui.tab == crate::SettingsTab::Experimental
        );

        // Desktop Music Island search bar also displays the voice button when enabled.
        let mut ms = Player::new(None);
        ms.media.phase = ktp_core::Phase::Playing;
        ms.media.duration = 210.;
        ms.media.time = 45.;
        ms.media.file = Some(std::path::Path::new("song.flac").into());
        ms.voice.install = crate::voice::VoiceInstallState::Installed {
            version: "0.1.0".into(),
        };
        ms.settings.experimental_mode = true;
        ms.settings.voice_input_enabled = true;
        ms.mini_mode = crate::MiniMode::AudioIsland;
        ms.island.audio_island_search_open = true;
        let mut mrt = window(ms, (680., 380.));
        mrt.frame(0.3);
        assert!(
            mrt.find("audio-island-voice").is_some(),
            "Desktop Music Island search bar should show fixed voice button when enabled"
        );

        // Uninstalling cleans up state, disables toggle, and removes the search bar voice button.
        tap(&mut rt, "voice-uninstall-btn");
        rt.frame(0.25);
        assert!(!rt.state.voice.is_installed());
        assert!(!rt.state.settings.voice_input_enabled);
        assert!(rt.find("voice-download-btn").is_some());
        rt.key(Key::Escape.into());
        rt.frame(0.25);
        assert!(
            rt.find("home-voice-btn").is_none(),
            "voice button must vanish cleanly after uninstalling module"
        );
    }

    #[test]
    fn smoke_v015_rc1_mic_dropdown_and_core_flows() {
        let mut s = Player::new(None);
        s.ready = true;
        s.settings.motion = false;
        s.settings.experimental_mode = true;
        s.settings.voice_input_enabled = true;
        s.voice.mic_devices = vec![
            "麦克风阵列 (Pico Streaming Speaker)".into(),
            "麦克风 (PicoStreamingMicrophone)".into(),
            "麦克风阵列 (2- Realtek(R) Audio)".into(),
        ];
        s.library.record_recent("周杰伦 - Mojito.flac".as_ref(), 18., 195.);
        s.library.playlists.push(crate::library::Playlist {
            name: "最爱单曲".into(),
            folders: Vec::new(),
            files: vec![std::path::PathBuf::from("林俊杰 - Always Online.flac")],
            excluded: Vec::new(),
        });
        s.library.playlist_items.push(vec![crate::library::PlaylistMedia {
            path: std::path::PathBuf::from("林俊杰 - Always Online.flac"),
            name: "林俊杰 - Always Online.flac".into(),
            size: 12_400_000,
            is_stream: false,
        }]);

        // 1. Cached OmniCatalog reuses identical Arc across repeated overlay snapshots (zero re-clone).
        let snap1 = AudioIslandSnapshot::from_player(&s);
        let snap2 = AudioIslandSnapshot::from_player(&s);
        assert!(
            std::sync::Arc::ptr_eq(&snap1.search_catalog, &snap2.search_catalog),
            "unchanged library must reuse cached OmniCatalog Arc without deep cloning"
        );

        let mut rt = window(s, (1040., 640.));
        rt.frame(0.1);

        // 2. Open Settings -> Experimental and verify compact mic dropdown replaces stacked buttons.
        rt.update(|s, tx| s.open_settings(crate::SettingsTab::Experimental, tx));
        rt.frame(0.15);
        assert!(rt.find("voice-mic-dropdown").is_some(), "mic dropdown trigger must exist");
        assert!(rt.find("voice-mic-opt-0").is_none(), "old stacked mic buttons must be gone");
        assert!(rt.find("voice-mic-menu").is_none(), "mic popover starts closed");

        // Open mic dropdown popover, select Realtek mic, verify persisted selection & close.
        tap(&mut rt, "voice-mic-dropdown");
        rt.frame(0.15);
        assert!(rt.find("voice-mic-menu").is_some(), "mic dropdown popover must open");
        assert!(rt.find("voice-mic-3").is_some(), "Realtek mic option must be listed");
        tap(&mut rt, "voice-mic-3");
        rt.frame(0.15);
        assert_eq!(
            rt.state.voice.config.mic_device,
            "麦克风阵列 (2- Realtek(R) Audio)"
        );
        assert!(rt.find("voice-mic-menu").is_none(), "selecting a mic must close the popover");

        // Close Settings via Esc cleanly.
        rt.key(Key::Escape.into());
        rt.frame(0.15);
        assert!(!rt.state.settings_ui.is_open());

        // 3. Home Search Everything finds cross-playlist media and Settings items cleanly.
        rt.update(|s, tx| {
            s.home_search = rune::TextEdit::new("Always Online");
            tx.animated();
        });
        rt.frame(0.15);
        assert!(rt.find("omni-hit-0").is_some(), "Everything Search must find playlist track");

        rt.update(|s, tx| {
            s.home_search = rune::TextEdit::new("液态玻璃");
            tx.animated();
        });
        rt.frame(0.15);
        assert!(rt.find("omni-hit-0").is_some(), "Everything Search must find Liquid Glass setting");

        // 4. Clearing search and opening Recent / Playlist / New Playlist drawers stays clean.
        rt.update(|s, tx| {
            s.home_search = rune::TextEdit::default();
            s.open_home_drawer(crate::HomeDrawer::Recent, tx);
        });
        rt.frame(0.15);
        assert_eq!(rt.state.home_drawer, Some(crate::HomeDrawer::Recent));

        rt.update(|s, tx| s.open_home_drawer(crate::HomeDrawer::NewPlaylist, tx));
        rt.frame(0.15);
        assert_eq!(rt.state.home_drawer, Some(crate::HomeDrawer::NewPlaylist));
    }

    #[test]
    fn update_island_liquid_glass_rim_flow_covers_stable_and_rc_channels() {
        let mut s = Player::new(None);
        s.ready = true;
        s.settings.glass = true;
        s.settings.motion = true;
        s.updater.set_preview_release(
            crate::updater::ReleaseInfo {
                tag: "v0.1.5-rc1".into(),
                title: "Player Land v0.1.5-rc1 · 候选发布版".into(),
                notes: "## 候选版亮点\n- Liquid Glass 液态玻璃与流光更新岛\n- 一切皆可搜与实验性离线语音听写".into(),
                url: "https://github.com/zhangyuzhangyu233/Player-Land/releases/tag/v0.1.5-rc1".into(),
                download_url: Some(
                    "https://github.com/zhangyuzhangyu233/Player-Land/releases/download/v0.1.5-rc1/PlayerLand-0.1.5-rc1-Windows-x64-Portable.zip".into(),
                ),
                asset_name: Some("PlayerLand-0.1.5-rc1-Windows-x64-Portable.zip".into()),
                published_at: Some("2026-12-27".into()),
                is_prerelease: true,
                is_patch: false,
                revision_stamp: None,
            },
            false,
        );
        let mut rt = window(s, (992., 558.));
        rt.frame(0.25);

        // Collapsed RC Update Island mounts Liquid Glass + orbital rim flow layer.
        assert!(rt.find("update-island").is_some(), "update island must render");
        assert!(
            rt.find("update-liquid-glass").is_some(),
            "update island must carry Liquid Glass layer"
        );
        assert!(
            rt.find("update-rim-flow").is_some(),
            "update island must carry Liquid Glass orbital rim flow shader"
        );
        assert!(rt.find("update-island-pill-body").is_some());

        // Clicking expands continuously into changelog card while keeping both glass & rim layers.
        tap(&mut rt, "update-island");
        rt.frame(0.35);
        assert!(rt.state.updater.expanded);
        assert!(rt.find("update-island-card-body").is_some());
        assert!(rt.find("update-liquid-glass").is_some());
        assert!(rt.find("update-rim-flow").is_some());

        // Simulate active in-app download progress.
        rt.update(|s, tx| {
            s.updater.set_preview_download(crate::updater::DownloadState::Downloading {
                downloaded: 24 * 1024 * 1024,
                total: Some(60 * 1024 * 1024),
            });
            tx.animated();
        });
        rt.frame(0.15);
        assert!(rt.find("update-rim-flow").is_some());
    }

    #[test]
    fn experimental_mode_hidden_by_default_unlocks_via_about_5_taps_and_exits_cleanly() {
        let mut s = Player::new(None);
        s.ready = true;
        s.settings.motion = false;
        let mut rt = window(s, (992., 558.));
        rt.frame(0.15);

        // By default, Experimental tab is hidden and omitted from Everything Search.
        tap(&mut rt, "settings");
        rt.frame(0.15);
        assert!(
            rt.find("tab-experimental").is_none(),
            "Experimental tab must be hidden by default"
        );
        assert!(
            appearance::search_settings("语音", false).is_empty(),
            "Experimental settings must stay hidden from search while locked"
        );

        // Navigate to About and tap the version badge 5 times to trigger the consent modal.
        tap(&mut rt, "tab-about");
        rt.frame(0.15);
        assert!(rt.find("about-version-trigger").is_some());
        for _ in 0..5 {
            tap(&mut rt, "about-version-trigger");
            rt.frame(0.15);
        }
        assert!(rt.state.settings_ui.exp_unlock_modal);
        assert!(rt.find("exp-unlock-modal").is_some());
        assert!(
            rt.find("exp-unlock-confirm-locked").is_some(),
            "confirm button must be locked during 5s reading countdown"
        );
        assert!(rt.find("exp-unlock-confirm").is_none());

        // Attempting to confirm early must be ignored.
        rt.update(|s, tx| s.enable_experimental_mode(tx));
        assert!(!rt.state.settings.experimental_mode);

        // Advance real runtime clock past 5s reading period -> confirm button unlocks!
        for _ in 0..27 {
            rt.frame(0.2);
        }
        assert!(rt.find("exp-unlock-confirm").is_some());
        tap(&mut rt, "exp-unlock-confirm");
        rt.frame(0.15);

        assert!(rt.state.settings.experimental_mode);
        assert!(!rt.state.settings_ui.exp_unlock_modal);
        assert_eq!(rt.state.settings_ui.tab, crate::SettingsTab::Experimental);
        assert!(rt.find("tab-experimental").is_some());
        assert!(rt.find("exp-exit-btn").is_some());
        assert!(
            !appearance::search_settings("语音", true).is_empty(),
            "Experimental settings must appear in search once unlocked"
        );

        // Seed a prerelease update, then exit experimental mode -> clears RC update & hides tab again.
        rt.update(|s, _| {
            s.updater.set_preview_release(
                crate::updater::ReleaseInfo {
                    tag: "v0.1.5-rc1".into(),
                    title: "v0.1.5-rc1".into(),
                    notes: String::new(),
                    url: crate::updater::RELEASES_PAGE_URL.into(),
                    download_url: None,
                    asset_name: None,
                    published_at: None,
                    is_prerelease: true,
                    is_patch: false,
                    revision_stamp: None,
                },
                false,
            );
        });
        tap(&mut rt, "exp-exit-btn");
        rt.frame(0.15);
        assert!(!rt.state.settings.experimental_mode);
        assert!(!rt.state.settings.voice_input_enabled);
        assert!(rt.state.updater.available().is_none());
        assert!(rt.find("tab-experimental").is_none());
        assert_eq!(rt.state.settings_ui.tab, crate::SettingsTab::Appearance);
    }

    #[test]
    fn voice_dictation_auto_pauses_and_resumes_active_playback() {
        use crate::voice::{VoiceSessionState, VoiceTarget};
        let mut s = Player::new(None);
        s.ready = true;
        s.settings.experimental_mode = true;
        s.settings.voice_input_enabled = true;
        s.media.file = Some(std::path::Path::new("song.flac").into());
        s.media.phase = ktp_core::Phase::Playing;
        let mut rt = window(s, (992., 558.));
        rt.frame(0.1);

        // Starting dictation while playing marks `voice_paused_playback` (sending TogglePause).
        rt.update(|s, tx| {
            s.toggle_voice_dictation(VoiceTarget::HomeSearch, tx);
        });
        assert!(rt.state.voice_paused_playback);

        // Cancelling dictation clears `voice_paused_playback` and resumes playback.
        rt.update(|s, tx| {
            s.media.phase = ktp_core::Phase::Paused;
            s.voice.session = VoiceSessionState::Recording {
                target: VoiceTarget::HomeSearch,
            };
            s.cancel_voice_dictation(tx);
        });
        assert!(!rt.state.voice_paused_playback);

        // Starting dictation when media was ALREADY paused must NOT mark `voice_paused_playback`.
        rt.update(|s, tx| {
            s.media.phase = ktp_core::Phase::Paused;
            s.toggle_voice_dictation(VoiceTarget::HomeSearch, tx);
        });
        assert!(!rt.state.voice_paused_playback);
        rt.update(|s, tx| s.cancel_voice_dictation(tx));
    }

    #[test]
    fn liquid_glass_context_menu_covers_stage_media_playlist_and_pip_with_edge_clamping() {
        // 1. Stage context menu: edge-flipped placement + inline speed pill + Esc dismiss.
        let mut rt = fixture((992., 558.));
        rt.frame(0.15);
        rt.update(|s, tx| {
            s.open_context_menu(960., 540., ContextMenuKind::Stage, tx);
        });
        rt.frame(0.2);
        let menu = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("context-menu"))
            .expect("stage context menu must mount");
        assert!(menu.rect[0] + menu.rect[2] <= 992., "menu must stay inside right edge");
        assert!(menu.rect[1] + menu.rect[3] <= 558., "menu must stay inside bottom edge");
        assert!(rt.find("ctx-speed-strip").is_some(), "inline speed strip must render on stage");
        assert!(rt.find("ctx-toggle-play").is_some());
        assert!(rt.find("ctx-equalizer").is_some());
        tap(&mut rt, "ctx-speed-3"); // 1.5x
        rt.frame(0.15);
        assert!(rt.state.context_menu.is_none(), "clicking an action closes the menu");
        assert!((rt.state.media.speed - 1.5).abs() < 0.05);

        // 2. Media context menu on Recent item: remove from recent works cleanly.
        let mut hs = Player::new(None);
        hs.ready = true;
        hs.library.record_recent("海边日落.mp4".as_ref(), 12., 120.);
        let mut hrt = window(hs, (992., 558.));
        hrt.frame(0.1);
        hrt.update(|s, tx| {
            s.open_context_menu(
                240.,
                220.,
                ContextMenuKind::Media {
                    path: std::path::PathBuf::from("海边日落.mp4"),
                    playlist_idx: None,
                    queue_idx: None,
                    is_recent: true,
                },
                tx,
            );
        });
        // Verify context-menu keeps live window backdrop throughout its opening fade
        // (no retiring parent opacity layer / black flash!).
        for _ in 0..6 {
            hrt.frame(1. / 60.);
            assert!(
                window_glass(&hrt, "context-menu").is_some(),
                "context-menu lost its window backdrop during entry"
            );
        }
        hrt.frame(0.15);
        assert!(hrt.find("ctx-media-play").is_some());
        assert!(hrt.find("ctx-media-remove-recent").is_some());
        tap(&mut hrt, "ctx-media-remove-recent");
        hrt.frame(0.15);
        assert!(hrt.state.library.recent.is_empty());
        assert!(hrt.state.context_menu.is_none());

        // 2b. Home Playlist & Recent real secondary-click menus + universal item removal!
        let pl_dir = std::env::temp_dir().join(format!("ktp-ctx-pl-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pl_dir);
        std::fs::create_dir_all(&pl_dir).unwrap();
        let f1 = pl_dir.join("alpha.mp3");
        let f2 = pl_dir.join("beta.mp3");
        std::fs::write(&f1, b"ID3dummy1").unwrap();
        std::fs::write(&f2, b"ID3dummy2").unwrap();
        hrt.update(|s, tx| {
            s.library.create_playlist("测试歌单".into(), vec![pl_dir.clone()], Vec::new());
            s.open_home_drawer(crate::HomeDrawer::Playlist, tx);
        });
        hrt.frame(0.35);
        let (rx, ry) = hrt.find("playlist-item-0").expect("playlist row mounted on Home");
        hrt.secondary_down(rx, ry);
        hrt.frame(1. / 60.);
        hrt.secondary_up(rx, ry);
        hrt.frame(0.15);
        assert!(
            hrt.find("ctx-media-remove-playlist").is_some(),
            "right-clicking Home playlist row must offer remove option"
        );
        tap(&mut hrt, "ctx-media-remove-playlist");
        hrt.frame(0.15);
        assert_eq!(
            hrt.state.library.playlist_media.len(),
            1,
            "removing a folder-sourced item from playlist must exclude it persistently"
        );
        let _ = std::fs::remove_dir_all(&pl_dir);

        // 3. Playlist context menu: Esc dismisses cleanly.
        hrt.update(|s, tx| {
            s.open_context_menu(
                300.,
                260.,
                ContextMenuKind::Playlist {
                    index: 0,
                    name: "最爱电影".into(),
                },
                tx,
            );
        });
        hrt.frame(0.15);
        assert!(hrt.find("ctx-pl-edit").is_some());
        assert!(hrt.find("ctx-pl-delete").is_some());
        hrt.key(Key::Escape.into());
        hrt.frame(0.15);
        assert!(hrt.state.context_menu.is_none());

        // 4. Queue removal & track-switch stability: switching tracks while sidebar is open
        // keeps sidebar + expanded dock mounted continuously (no collapse/unmount flicker).
        rt.update(|s, tx| {
            s.ready = true;
            s.queue.items = vec![
                std::path::PathBuf::from("track-a.mp3"),
                std::path::PathBuf::from("track-b.mp3"),
                std::path::PathBuf::from("track-c.mp3"),
            ];
            s.queue.index = 0;
            s.toggle_sidebar_pinned(tx);
        });
        rt.frame(0.2);
        assert!(rt.state.sidebar_open());
        assert!(rt.state.island.expanded);
        rt.update(|s, tx| {
            s.open_queue_index(1, None, tx);
        });
        rt.frame(1. / 60.);
        assert!(rt.state.switching_media, "switching_media stays true while Opening");
        assert!(rt.state.island.expanded, "dock stays expanded when switching tracks in open sidebar");
        assert!(rt.find("left-sidebar").is_some(), "sidebar must not unmount during track switch");
        assert!(rt.find("dock").is_some(), "dock must not unmount during track switch");

        // Remove non-playing queue item via queue right-click action.
        rt.update(|s, tx| {
            s.remove_from_queue(2, tx);
        });
        rt.frame(0.15);
        assert_eq!(rt.state.queue.items.len(), 2);

        // 5. PiP context menu renders compact 4-item actions.
        rt.update(|s, tx| {
            s.pip = true;
            s.open_context_menu(120., 80., ContextMenuKind::Pip, tx);
        });
        rt.frame(0.15);
        assert!(rt.find("ctx-pip-restore").is_some());
        assert!(rt.find("ctx-pip-mute").is_some());
        assert!(rt.find("ctx-pip-stop").is_some());
    }
}
