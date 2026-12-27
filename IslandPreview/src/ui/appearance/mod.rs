//! Unified floating Apple macOS 26 Tahoe Liquid Glass Settings modal dialog.
//!
//! Follows Apple's official "Adopting Liquid Glass" & macOS 26 HIG architecture:
//! - Outer floating `ModalSheet` Liquid Glass shell refracting the live Home screen or video/music stage;
//! - Inset floating Liquid Glass navigation sidebar (`NavigationSplitView` functional layer) with
//!   capsule search field and semantic icon badges;
//! - Clean scrollable grouped content canvas with `.scroll_edge_fade(...)`, `.scroll_margin(...)`,
//!   interactive Apple overlay scrollbar, and Liquid Glass dropdown popovers.

mod catalog;
mod controls;
mod sections;
mod state;

pub(crate) use catalog::tab_by_shortcut;
pub(super) use controls::dropdown_block;
pub(crate) use state::SettingsUiState;

pub(in crate::ui) struct SettingSearchHit {
    pub(in crate::ui) index: usize,
    pub(in crate::ui) tab: crate::SettingsTab,
    pub(in crate::ui) title: &'static str,
    pub(in crate::ui) tab_title: &'static str,
}

/// Queries the declarative Settings catalog for the Home Omnibox ("一切皆可搜").
pub(in crate::ui) fn search_settings(query: &str, experimental_mode: bool) -> Vec<SettingSearchHit> {
    catalog::search_matches(query, experimental_mode)
        .into_iter()
        .map(|index| {
            let entry = &catalog::INDEX[index];
            let meta = catalog::tab_meta(entry.tab);
            SettingSearchHit {
                index,
                tab: entry.tab,
                title: entry.title,
                tab_title: meta.title,
            }
        })
        .collect()
}

fn inline_switch(
    key: &'static str,
    label: &'static str,
    on: bool,
    next: crate::settings::Settings,
    theme: Theme,
) -> (El, f32) {
    let accent = theme.highlight();
    let track_w = 40.0_f32;
    let track_h = 22.0_f32;
    let knob = 18.0_f32;
    let kx = if on { track_w - knob - 2. } else { 2. };
    let mut thumb = el()
        .key(format!("{key}-knob"))
        .absolute(kx, 2.)
        .size(knob, knob)
        .radius(knob * 0.5)
        .fill(Color::WHITE)
        .shadow(1., 4., Color::BLACK.alpha(0.22));
    if theme.motion {
        thumb = thumb.frame_motion(Curve::Spring(Spring::new(0.24, 0.14)));
    }
    let sw = el()
        .key(key)
        .role("switch")
        .label(label)
        .focusable(true)
        .focus_ring(1.5, 1., accent)
        .size(track_w, track_h)
        .radius(track_h * 0.5)
        .cursor(Cursor::Pointer)
        .fill(if on {
            accent
        } else {
            theme.fg.alpha(if theme.light { 0.16 } else { 0.22 })
        })
        .hover_fill(if on {
            accent.mix(white(), 0.10)
        } else {
            theme.fg.alpha(if theme.light { 0.22 } else { 0.28 })
        })
        .press_scale(0.95)
        .on_press(move |s: &mut Player, tx: &mut Tx| {
            s.apply_settings(next, tx);
            tx.animated();
        })
        .child(thumb);
    (sw, track_w)
}

fn inline_pills<const N: usize>(
    group: &'static str,
    items: [(&'static str, crate::settings::Settings); N],
    current: crate::settings::Settings,
    max_w: f32,
    theme: Theme,
) -> (El, f32) {
    let accent = theme.highlight();
    let style = TextStyle::new(theme.font_px(11.), 480.)
        .lh(theme.line_px(15.))
        .features("'tnum' 1");
    let pill_h = 22.0_f32;
    let bar_h = 26.0_f32;
    let pad = 2.0_f32;
    let gap = 2.0_f32;
    let widths: [f32; N] =
        std::array::from_fn(|i| (rune::text::advance(items[i].0, style).ceil() + 14.).max(32.));
    let needed: f32 =
        widths.iter().sum::<f32>() + pad * 2. + gap * (N.saturating_sub(1)) as f32;
    let active_idx = items.iter().position(|(_, v)| *v == current).unwrap_or(0);

    // On narrow windows, fall back to a crisp single cycle button so text never overflows.
    if needed > max_w {
        let next = items[(active_idx + 1) % N].1;
        let label = items[active_idx].0;
        let bw = (rune::text::advance(label, style).ceil() + 20.).clamp(48., max_w.max(48.));
        let btn = el()
            .key(format!("omni-setting-{group}"))
            .role("button")
            .label(label)
            .focusable(true)
            .focus_ring(1.5, 1., accent)
            .size(bw, bar_h)
            .radius(bar_h * 0.5)
            .center()
            .cursor(Cursor::Pointer)
            .fill(accent.alpha(if theme.light { 0.13 } else { 0.20 }))
            .border(1., accent.alpha(if theme.light { 0.24 } else { 0.30 }))
            .hover(accent.alpha(if theme.light { 0.20 } else { 0.28 }))
            .press_scale(0.96)
            .on_press(move |s: &mut Player, tx: &mut Tx| {
                s.apply_settings(next, tx);
                tx.animated();
            })
            .child(styled_text(label, style).color(accent));
        return (btn, bw);
    }

    let mut strip = row()
        .key(format!("omni-setting-{group}"))
        .size(needed, bar_h)
        .px(pad)
        .gap(gap)
        .center_y()
        .radius(bar_h * 0.5)
        .fill(theme.fg.alpha(if theme.light { 0.06 } else { 0.09 }))
        .border(1., theme.fg.alpha(if theme.light { 0.07 } else { 0.10 }));
    for (i, (label, next)) in items.into_iter().enumerate() {
        let active = i == active_idx;
        let fg = if active {
            if theme.light { white() } else { ink() }
        } else {
            theme.fg.alpha(0.76)
        };
        let mut cell = el()
            .key(format!("omni-setting-{group}-{i}"))
            .role("button")
            .label(label)
            .focusable(true)
            .focus_ring(1.5, 1., accent)
            .size(widths[i], pill_h)
            .radius(pill_h * 0.5)
            .center()
            .cursor(Cursor::Pointer)
            .press_scale(0.96)
            .on_press(move |s: &mut Player, tx: &mut Tx| {
                s.apply_settings(next, tx);
                tx.animated();
            })
            .child(styled_text(label, style).color(fg));
        if active {
            cell = cell.fill(accent);
        } else {
            cell = cell.hover(theme.fg.alpha(if theme.light { 0.07 } else { 0.10 }));
        }
        strip = strip.child(cell);
    }
    (strip, needed)
}

fn inline_action(
    key: &'static str,
    label: &'static str,
    disabled: bool,
    theme: Theme,
    on_click: impl Fn(&mut Player, &mut Tx) + 'static,
) -> (El, f32) {
    let accent = theme.highlight();
    let style = TextStyle::new(theme.font_px(11.), 480.).lh(theme.line_px(15.));
    let w = (rune::text::advance(label, style).ceil() + 20.).max(52.);
    let h = 26.0_f32;
    let mut btn = el()
        .key(key)
        .role("button")
        .label(label)
        .size(w, h)
        .radius(h * 0.5)
        .center()
        .fill(if disabled {
            theme.fg.alpha(0.04)
        } else {
            accent.alpha(if theme.light { 0.11 } else { 0.18 })
        })
        .border(
            1.,
            if disabled {
                theme.fg.alpha(0.07)
            } else {
                accent.alpha(if theme.light { 0.22 } else { 0.28 })
            },
        )
        .child(styled_text(label, style).color(if disabled {
            theme.fg.alpha(0.36)
        } else {
            accent
        }));
    if !disabled {
        btn = btn
            .focusable(true)
            .focus_ring(1.5, 1., accent)
            .cursor(Cursor::Pointer)
            .hover(accent.alpha(if theme.light { 0.18 } else { 0.26 }))
            .press_scale(0.96)
            .on_press(on_click);
    }
    (btn, w)
}

/// Renders a live, interactive inline setting control directly inside a Home Search Everything row.
/// Returns `Some((element, width))` for adjustable settings so users can tweak them on the spot
/// while still clicking the row title area to open the full Settings dialog.
pub(in crate::ui) fn inline_setting_control(
    index: usize,
    s: &Player,
    max_w: f32,
    theme: Theme,
) -> Option<(El, f32)> {
    use crate::settings::{LiquidGlassTuning, PlayOrder, Settings, TextScale};
    use catalog::SettingItem;
    use rune::ColorScheme;

    let entry = catalog::INDEX.get(index)?;
    let p = s.settings;
    match entry.item {
        SettingItem::Scheme => Some(inline_pills(
            "scheme",
            [
                ("跟随", Settings { scheme: ColorScheme::System, ..p }),
                ("浅色", Settings { scheme: ColorScheme::Light, ..p }),
                ("深色", Settings { scheme: ColorScheme::Dark, ..p }),
            ],
            p,
            max_w,
            theme,
        )),
        SettingItem::Accent => Some(inline_pills(
            "accent",
            [
                ("画面", Settings { accent: Accent::Video, ..p }),
                ("系统", Settings { accent: Accent::System, ..p }),
                ("薄荷", Settings { accent: Accent::Mint, ..p }),
                ("自定义", Settings { accent: Accent::Custom, ..p }),
            ],
            p,
            max_w,
            theme,
        )),
        SettingItem::Glass => {
            let (sw, sw_w) = inline_switch(
                "omni-setting-glass",
                "透明材质",
                p.glass,
                Settings { glass: !p.glass, ..p },
                theme,
            );
            if p.glass && max_w >= sw_w + 136. {
                let (presets, pre_w) = inline_pills(
                    "glass-preset",
                    [
                        ("通透", Settings { glass_tuning: LiquidGlassTuning::CLEAR, ..p }),
                        ("标准", Settings { glass_tuning: LiquidGlassTuning::STANDARD, ..p }),
                        ("深邃", Settings { glass_tuning: LiquidGlassTuning::DEEP, ..p }),
                    ],
                    p,
                    max_w - sw_w - 8.,
                    theme,
                );
                let total = pre_w + 8. + sw_w;
                Some((row().size(total, 26.).gap(8.).center_y().child(presets).child(sw), total))
            } else {
                Some((sw, sw_w))
            }
        }
        SettingItem::Motion => Some(inline_switch(
            "omni-setting-motion",
            "界面动效",
            p.motion,
            Settings { motion: !p.motion, ..p },
            theme,
        )),
        SettingItem::PinSearchActions => {
            let pinned = p.home_pinned_actions;
            let accent = theme.highlight();
            let style = TextStyle::new(theme.font_px(11.), 480.).lh(theme.line_px(15.));
            let items: [(&'static str, &'static str, bool, Settings); 4] = [
                (
                    "omni-pin-recent",
                    "最近",
                    pinned.recent,
                    Settings {
                        home_pinned_actions: crate::settings::HomePinnedActions {
                            recent: !pinned.recent,
                            ..pinned
                        },
                        ..p
                    },
                ),
                (
                    "omni-pin-playlist",
                    "列表",
                    pinned.playlist,
                    Settings {
                        home_pinned_actions: crate::settings::HomePinnedActions {
                            playlist: !pinned.playlist,
                            ..pinned
                        },
                        ..p
                    },
                ),
                (
                    "omni-pin-new",
                    "新建",
                    pinned.new_playlist,
                    Settings {
                        home_pinned_actions: crate::settings::HomePinnedActions {
                            new_playlist: !pinned.new_playlist,
                            ..pinned
                        },
                        ..p
                    },
                ),
                (
                    "omni-pin-open",
                    "打开",
                    pinned.open_file,
                    Settings {
                        home_pinned_actions: crate::settings::HomePinnedActions {
                            open_file: !pinned.open_file,
                            ..pinned
                        },
                        ..p
                    },
                ),
            ];
            let gap = 4.0_f32;
            let pill_h = 24.0_f32;
            let widths: [f32; 4] = std::array::from_fn(|i| {
                (rune::text::advance(items[i].1, style).ceil() + 14.).max(34.)
            });
            let total_w = widths.iter().sum::<f32>() + gap * 3.;
            if total_w <= max_w {
                let mut strip = row().key("omni-setting-pin-actions").size(total_w, pill_h).gap(gap).center_y();
                for (i, (key, label, active, next)) in items.into_iter().enumerate() {
                    let fg = if active {
                        if theme.light { white() } else { ink() }
                    } else {
                        theme.fg.alpha(0.76)
                    };
                    let mut cell = el()
                        .key(key)
                        .role("button")
                        .label(label)
                        .focusable(true)
                        .focus_ring(1.5, 1., accent)
                        .size(widths[i], pill_h)
                        .radius(pill_h * 0.5)
                        .center()
                        .cursor(Cursor::Pointer)
                        .press_scale(0.96)
                        .on_press(move |s: &mut Player, tx: &mut Tx| {
                            s.apply_settings(next, tx);
                            tx.animated();
                        })
                        .child(styled_text(label, style).color(fg));
                    if active {
                        cell = cell.fill(accent);
                    } else {
                        cell = cell
                            .fill(theme.fg.alpha(if theme.light { 0.06 } else { 0.09 }))
                            .hover(theme.fg.alpha(if theme.light { 0.11 } else { 0.15 }));
                    }
                    strip = strip.child(cell);
                }
                Some((strip, total_w))
            } else {
                None
            }
        }
        SettingItem::TextScale => Some(inline_pills(
            "text-scale",
            [
                ("紧凑", Settings { text_scale: TextScale::Compact, ..p }),
                ("标准", Settings { text_scale: TextScale::Standard, ..p }),
                ("舒适", Settings { text_scale: TextScale::Comfortable, ..p }),
                ("大号", Settings { text_scale: TextScale::Large, ..p }),
            ],
            p,
            max_w,
            theme,
        )),
        SettingItem::Delay => Some(inline_pills(
            "delay",
            [
                ("1.5s", Settings { delay_ms: 1500, ..p }),
                ("2.4s", Settings { delay_ms: 2400, ..p }),
                ("4s", Settings { delay_ms: 4000, ..p }),
                ("6s", Settings { delay_ms: 6000, ..p }),
            ],
            p,
            max_w,
            theme,
        )),
        SettingItem::VolumeCompact => Some(inline_switch(
            "omni-setting-volume-compact",
            "音量栏自动收起",
            p.volume_compact,
            Settings { volume_compact: !p.volume_compact, ..p },
            theme,
        )),
        SettingItem::VolumePercent => Some(inline_switch(
            "omni-setting-volume-percent",
            "展开态显示音量百分比",
            p.volume_percent,
            Settings { volume_percent: !p.volume_percent, ..p },
            theme,
        )),
        SettingItem::StartExpanded => Some(inline_switch(
            "omni-setting-start-expanded",
            "开播默认展开控制栏",
            p.start_expanded,
            Settings { start_expanded: !p.start_expanded, ..p },
            theme,
        )),
        SettingItem::QuietKeys => Some(inline_switch(
            "omni-setting-quiet-keys",
            "静默快捷键唤醒",
            p.quiet_keys,
            Settings { quiet_keys: !p.quiet_keys, ..p },
            theme,
        )),
        SettingItem::MinimizeToMini => Some(inline_switch(
            "omni-setting-minimize-to-mini",
            "最小化按钮转为悬浮播放",
            p.minimize_to_mini,
            Settings { minimize_to_mini: !p.minimize_to_mini, ..p },
            theme,
        )),
        SettingItem::LyricMotion => Some(inline_pills(
            "lyric-motion",
            [
                (
                    crate::settings::LyricMotion::LineRoll.label(),
                    Settings { lyric_motion: crate::settings::LyricMotion::LineRoll, ..p },
                ),
                (
                    crate::settings::LyricMotion::GlyphReel.label(),
                    Settings { lyric_motion: crate::settings::LyricMotion::GlyphReel, ..p },
                ),
            ],
            p,
            max_w,
            theme,
        )),
        SettingItem::PlayOrder => Some(inline_pills(
            "play-order",
            [
                ("顺序", Settings { play_order: PlayOrder::Sequential, ..p }),
                ("列表", Settings { play_order: PlayOrder::LoopAll, ..p }),
                ("单集", Settings { play_order: PlayOrder::LoopOne, ..p }),
                ("随机", Settings { play_order: PlayOrder::Shuffle, ..p }),
            ],
            p,
            max_w,
            theme,
        )),
        SettingItem::JumpSecs => Some(inline_pills(
            "jump-secs",
            [
                ("5s", Settings { jump_secs: 5, ..p }),
                ("10s", Settings { jump_secs: 10, ..p }),
                ("15s", Settings { jump_secs: 15, ..p }),
                ("30s", Settings { jump_secs: 30, ..p }),
            ],
            p,
            max_w,
            theme,
        )),
        SettingItem::VolumeStep => Some(inline_pills(
            "volume-step",
            [
                ("2%", Settings { volume_step: 2, ..p }),
                ("5%", Settings { volume_step: 5, ..p }),
                ("10%", Settings { volume_step: 10, ..p }),
            ],
            p,
            max_w,
            theme,
        )),
        SettingItem::WheelVolume => Some(inline_switch(
            "omni-setting-wheel-volume",
            "鼠标滚轮调节音量",
            p.wheel_volume,
            Settings { wheel_volume: !p.wheel_volume, ..p },
            theme,
        )),
        SettingItem::RememberPosition => Some(inline_switch(
            "omni-setting-remember-position",
            "记录播放进度",
            p.remember_position,
            Settings { remember_position: !p.remember_position, ..p },
            theme,
        )),
        SettingItem::OnlineLyrics => Some(inline_switch(
            "omni-setting-online-lyrics",
            "自动联网匹配歌词",
            p.online_lyrics,
            Settings { online_lyrics: !p.online_lyrics, ..p },
            theme,
        )),
        SettingItem::BackgroundPlayback => Some(inline_switch(
            "omni-setting-background-playback",
            "后台播放与常驻播放岛",
            p.background_playback,
            Settings { background_playback: !p.background_playback, ..p },
            theme,
        )),
        SettingItem::VoiceInput => Some(inline_switch(
            "omni-setting-voice-input",
            "语音听写",
            p.voice_input_enabled,
            Settings { voice_input_enabled: !p.voice_input_enabled, ..p },
            theme,
        )),
        SettingItem::Equalizer => {
            let mut next_audio = p;
            next_audio.audio_eq.enabled = !p.audio_eq.enabled;
            Some(inline_switch(
                "omni-setting-equalizer",
                "音乐均衡器",
                p.audio_eq.enabled,
                next_audio,
                theme,
            ))
        }
        SettingItem::LinkFolder => Some(inline_action(
            "omni-setting-new-playlist",
            "新建…",
            false,
            theme,
            Player::open_playlist_modal,
        )),
        SettingItem::ClearRecent => Some(inline_action(
            "omni-setting-clear-recent",
            "清空",
            s.library.recent.is_empty(),
            theme,
            |s, tx| {
                s.library.clear_recent();
                s.covers.clear();
                s.message("已清空最近播放记录", tx);
                tx.animated();
            },
        )),
        SettingItem::ResetSettings => Some(inline_action(
            "omni-setting-reset",
            "还原默认",
            p.is_default_preferences(),
            theme,
            |s, tx| {
                s.eq_store.clear_scoped_overrides();
                let _ = s.eq_store.save();
                s.apply_settings(s.settings.reset_preferences(), tx);
                tx.animated();
            },
        )),
        SettingItem::HelpPlaybackKeys
        | SettingItem::HelpWindowKeys
        | SettingItem::HelpTips
        | SettingItem::AboutOverview
        | SettingItem::AboutCredits => None,
    }
}

use super::*;
use catalog::INDEX;
use rune::{Drag, MotionBlur, MotionIntent, Phase, Shadow, text_input};

fn search_box(s: &Player, width: f32, theme: Theme) -> El {
    let has_text = !s.settings_ui.search.text.is_empty();
    let box_h = (34. * theme.layout_scale()).round();
    let box_r = box_h * 0.5;
    let input_w = (width - 34. - if has_text { 32. } else { 8. }).max(44.);
    let mut box_row = row()
        .key("settings-search-box")
        .focus_ring_for("settings-search", 1.5, 0., theme.highlight())
        .focus_ring_always()
        .on_background_press(|_: &mut Player, tx: &mut Tx| {
            tx.focus_when_shown("settings-search", false)
        })
        .size(width, box_h)
        .pl(11.)
        .pr(if has_text { 4. } else { 10. })
        .gap(7.)
        .center_y()
        .radius(box_r)
        .continuous_corners()
        .fill(if theme.light {
            theme.fg.alpha(0.055)
        } else {
            white().alpha(0.085)
        })
        .border(1., theme.fg.alpha(if theme.light { 0.085 } else { 0.11 }))
        .child(icon(&SEARCH, 14.).color(theme.fg.alpha(0.48)))
        .child(
            text_input(&s.settings_ui.search, theme.ty_sub())
                .key("settings-search")
                .label("搜索设置  Ctrl+F")
                .single_line()
                .animate_edit_layout()
                .size(input_w, (box_h - 8.).max(22.))
                .align_y(Align::Center)
                .color(theme.fg)
                .placeholder("搜索设置", theme.fg.alpha(0.52))
                .caret(theme.highlight(), theme.highlight().alpha(0.24))
                .on_edit(|s: &mut Player| &mut s.settings_ui.search)
                .on_input_change(|s: &mut Player, tx: &mut Tx| {
                    s.settings_ui.on_search_edited();
                    tx.animated();
                })
                .on_input_key(|s: &mut Player, e: &rune::KeyEvent, tx: &mut Tx| {
                    if matches!(e.key, rune::Key::Escape) && !s.settings_ui.search.text.is_empty() {
                        s.clear_settings_search();
                        tx.animated();
                        return true;
                    }
                    false
                }),
        );
    if has_text {
        box_row = box_row.child(
            button(
                "clear-search",
                "清空搜索  Esc",
                icon(&CLOSE, 10.5).color(theme.fg.alpha(0.62)),
                |s, tx| {
                    s.clear_settings_search();
                    tx.animated();
                },
            )
            .size(22., 22.)
            .radius(11.)
            .hover(theme.fg.alpha(0.10)),
        );
    }
    box_row
}

fn close_orb(theme: Theme) -> El {
    button(
        "dismiss-settings",
        "关闭设置  Esc",
        icon(&CLOSE, 13.).color(theme.fg.alpha(0.84)),
        |s, tx| s.appearance(false, tx),
    )
    .size(32., 32.)
    .radius(16.)
    .fill(if theme.light {
        Color::srgb(0xffffff).alpha(0.70)
    } else {
        white().alpha(0.09)
    })
    .border(1., theme.fg.alpha(if theme.light { 0.10 } else { 0.14 }))
    .box_shadow(Shadow {
        x: 0.,
        y: 1.,
        blur: 0.,
        spread: 0.,
        color: white().alpha(if theme.light { 0.85 } else { 0.14 }),
        inset: true,
    })
    .hover(theme.fg.alpha(if theme.light { 0.08 } else { 0.15 }))
    .press(theme.fg.alpha(0.20))
    .press_scale(0.92)
    .focus_ring(1.5, 1., theme.highlight())
}

fn sidebar_icon_badge(
    glyph: &'static rune::Icon,
    badge_rgb: u32,
    selected: bool,
    theme: Theme,
) -> El {
    let tint = palette::legible(Color::srgb(badge_rgb), theme.light);
    let bg = if selected {
        theme.highlight()
    } else {
        tint.alpha(if theme.light { 0.14 } else { 0.22 })
    };
    let fg = if selected {
        if theme.light { white() } else { ink() }
    } else {
        tint
    };
    el().size(24., 24.)
        .radius(7.)
        .continuous_corners()
        .center()
        .fill(bg)
        .child(icon(glyph, 13.5).color(fg))
}

fn sidebar_search_hits(
    s: &Player,
    matched_indices: &[usize],
    focused: Option<usize>,
    inner_w: f32,
    list_h: f32,
    theme: Theme,
) -> El {
    if matched_indices.is_empty() {
        return el()
            .key("settings-search-sidebar-empty")
            .w(inner_w)
            .px(8.)
            .py(12.)
            .child(styled_text("无匹配设置项", theme.ty_sub()).color(theme.fg.alpha(0.46)));
    }
    let ls = theme.layout_scale();
    let hit_h = (46. * ls).round();
    const HIT_GAP: f32 = 4.;
    let total_h = matched_indices.len() as f32 * hit_h
        + matched_indices.len().saturating_sub(1) as f32 * HIT_GAP;
    let focused_pos = focused.and_then(|f| matched_indices.iter().position(|&i| i == f));

    let mut hit_list = el()
        .key("settings-search-sidebar")
        .size(inner_w, total_h)
        .on_hover_change(|s: &mut Player, over, tx| {
            if !over {
                s.hover.leave_group(HoverGroup::SettingsNav, tx);
            }
        });
    if let Some(h_pos) = s.hover.index(HoverGroup::SettingsNav)
        && h_pos < matched_indices.len()
        && Some(h_pos) != focused_pos
    {
        hit_list = hit_list.child(sliding_plate(
            "settings-nav-hover",
            [0., h_pos as f32 * (hit_h + HIT_GAP), inner_w, hit_h],
            10.,
            theme.fg.alpha(if theme.light { 0.055 } else { 0.07 }),
            theme,
        ));
    }
    if let Some(f_pos) = focused_pos {
        let mut active_bg = el()
            .key("settings-search-active")
            .absolute(0., f_pos as f32 * (hit_h + HIT_GAP))
            .size(inner_w, hit_h)
            .radius(10.)
            .continuous_corners()
            .fill(
                theme
                    .highlight()
                    .alpha(if theme.light { 0.13 } else { 0.18 }),
            );
        if theme.motion {
            active_bg = active_bg
                .lead(Spring::new(0.21, 0.24), Spring::new(0.41, 0.14))
                .motion_intent(MotionIntent::OVERSHOOT)
                .motion_blur(
                    MotionBlur::auto()
                        .with_shutter_angle(145.0)
                        .with_smooth_shutter(true)
                        .with_max_radius(12.0),
                );
        }
        hit_list = hit_list.child(active_bg);
    }

    let mut rows_col = col()
        .key("settings-search-rows")
        .size(inner_w, total_h)
        .gap(HIT_GAP);
    for (pos, &idx) in matched_indices.iter().enumerate() {
        let entry = &INDEX[idx];
        let meta = catalog::tab_meta(entry.tab);
        let selected = focused == Some(idx);
        let fg = if selected {
            theme.highlight()
        } else {
            theme.fg.alpha(0.90)
        };
        let text_w = (inner_w - 48.).max(64.);
        rows_col = rows_col.child(
            el().key(format!("search-nav-{idx}"))
                .role("button")
                .label(format!("{}，{}", entry.title, meta.title))
                .focusable(true)
                .focus_ring(1.5, 1., theme.highlight())
                .size(inner_w, hit_h)
                .px(8.)
                .radius(10.)
                .cursor(Cursor::Pointer)
                .press_scale(0.985)
                .on_hover_change(move |s: &mut Player, over, tx| {
                    if over {
                        s.hover.enter(HoverGroup::SettingsNav, pos, tx);
                    }
                })
                .on_press(move |s: &mut Player, tx: &mut Tx| {
                    s.settings_ui.focus_search_hit(entry.tab, idx);
                    s.hover.clear();
                    tx.animated();
                })
                .child(
                    row()
                        .size(inner_w - 16., hit_h)
                        .center_y()
                        .gap(9.)
                        .child(sidebar_icon_badge(meta.glyph, meta.badge_rgb, selected, theme))
                        .child(
                            col()
                                .w(text_w)
                                .gap(1.)
                                .child(
                                    styled_text(entry.title, theme.ty_body())
                                        .color(fg)
                                        .max_w(text_w)
                                        .truncate_fade(),
                                )
                                .child(
                                    styled_text(meta.title, theme.ty_caption())
                                        .color(theme.fg.alpha(0.48)),
                                ),
                        ),
                ),
        );
    }
    col()
        .w(inner_w)
        .h(list_h)
        .scroll(ScrollSpec::default())
        .scroll_edge_fade(12.)
        .child(col().w(inner_w).pb(8.).child(hit_list.child(rows_col)))
}

fn sidebar_nav(s: &Player, active_idx: usize, inner_w: f32, list_h: f32, theme: Theme) -> El {
    let tabs = catalog::visible_tabs(s.settings.experimental_mode);
    let ls = theme.layout_scale();
    let item_h = (36. * ls).round();
    const ITEM_GAP: f32 = 4.;
    let nav_h = tabs.len() as f32 * item_h + tabs.len().saturating_sub(1) as f32 * ITEM_GAP;
    let active_y = active_idx as f32 * (item_h + ITEM_GAP);

    let mut nav_list = el()
        .size(inner_w, nav_h)
        .on_hover_change(|s: &mut Player, over, tx| {
            if !over {
                s.hover.leave_group(HoverGroup::SettingsNav, tx);
            }
        });
    if let Some(h_idx) = s.hover.index(HoverGroup::SettingsNav)
        && h_idx < tabs.len()
        && h_idx != active_idx
    {
        nav_list = nav_list.child(sliding_plate(
            "settings-nav-hover",
            [0., h_idx as f32 * (item_h + ITEM_GAP), inner_w, item_h],
            10.,
            theme.fg.alpha(if theme.light { 0.052 } else { 0.07 }),
            theme,
        ));
    }
    let mut active_bg = el()
        .key("settings-nav-active")
        .absolute(0., active_y)
        .size(inner_w, item_h)
        .radius(10.)
        .continuous_corners()
        .fill(
            theme
                .highlight()
                .alpha(if theme.light { 0.13 } else { 0.18 }),
        )
        .border(
            1.,
            theme
                .highlight()
                .alpha(if theme.light { 0.22 } else { 0.26 }),
        );
    if theme.motion {
        active_bg = active_bg
            .lead(Spring::new(0.21, 0.24), Spring::new(0.41, 0.14))
            .motion_intent(MotionIntent::OVERSHOOT)
            .motion_blur(
                MotionBlur::auto()
                    .with_shutter_angle(145.0)
                    .with_smooth_shutter(true)
                    .with_max_radius(12.0),
            );
    }
    nav_list = nav_list.child(active_bg);

    let mut items_col = col()
        .key("settings-nav-rows")
        .size(inner_w, nav_h)
        .gap(ITEM_GAP);
    for (idx, meta) in tabs.into_iter().enumerate() {
        let selected = idx == active_idx;
        let fg = if selected {
            theme.highlight()
        } else {
            theme.fg.alpha(0.84)
        };
        let row_el = row()
            .size(inner_w - 16., item_h)
            .center_y()
            .gap(10.)
            .child(sidebar_icon_badge(meta.glyph, meta.badge_rgb, selected, theme))
            .child(styled_text(meta.title, theme.ty_body()).color(fg));
        items_col = items_col.child(
            el().key(meta.key)
                .role("button")
                .label(meta.title)
                .focusable(true)
                .focus_ring(1.5, 1., theme.highlight())
                .size(inner_w, item_h)
                .px(8.)
                .radius(10.)
                .cursor(Cursor::Pointer)
                .press_scale(0.985)
                .on_hover_change(move |s: &mut Player, over, tx| {
                    if over {
                        s.hover.enter(HoverGroup::SettingsNav, idx, tx);
                    }
                })
                .on_press(move |s: &mut Player, tx: &mut Tx| {
                    s.settings_ui.select_tab(meta.tab);
                    s.hover.clear();
                    tx.animated();
                })
                .child(row_el),
        );
    }
    col()
        .size(inner_w, list_h)
        .scroll(ScrollSpec::default())
        .scroll_edge_fade(12.)
        .child(col().w(inner_w).pb(8.).child(nav_list.child(items_col)))
}

/// Floating Apple macOS 26 Tahoe sidebar pane (distinct elevated functional navigation layer).
fn floating_sidebar(
    s: &Player,
    active_idx: usize,
    matched_indices: &[usize],
    focused: Option<usize>,
    rail_w: f32,
    rail_h: f32,
    theme: Theme,
) -> El {
    let pad = 12.0_f32;
    let inner_w = rail_w - pad * 2.;
    let ls = theme.layout_scale();
    let title_h = (28. * ls.clamp(1.0, 1.12)).round();
    let search_h = (34. * ls).round();
    let list_h = (rail_h - pad * 2. - title_h - search_h - 20.).max(40.);

    let title_row = row()
        .size(inner_w, title_h)
        .px(4.)
        .center_y()
        .gap(8.)
        .child(icon(&SETTINGS, 17.).color(theme.highlight()))
        .child(styled_text("设置", theme.ty_heading()).color(theme.fg));

    let list = if s.settings_ui.is_searching() {
        sidebar_search_hits(s, matched_indices, focused, inner_w, list_h, theme)
    } else {
        sidebar_nav(s, active_idx, inner_w, list_h, theme)
    };

    col()
        .key("settings-sidebar")
        .size(rail_w, rail_h)
        .padding(pad)
        .gap(10.)
        .radius(16.)
        .continuous_corners()
        .clip_rounded(16.)
        .fill(if theme.light {
            Color::srgb(0xffffff).alpha(if theme.glass { 0.56 } else { 0.78 })
        } else {
            white().alpha(if theme.glass { 0.072 } else { 0.055 })
        })
        .border(
            1.,
            if theme.light {
                Color::srgb(0xffffff).alpha(if theme.glass { 0.78 } else { 0.14 })
            } else {
                white().alpha(if theme.glass { 0.12 } else { 0.09 })
            },
        )
        .box_shadow(Shadow {
            x: 0.,
            y: 1.,
            blur: 0.,
            spread: 0.,
            color: white().alpha(if theme.light { 0.85 } else { 0.11 }),
            inset: true,
        })
        .shadow(
            4.,
            16.,
            Color::BLACK.alpha(if theme.light { 0.06 } else { 0.24 }),
        )
        .child(title_row)
        .child(search_box(s, inner_w, theme))
        .child(list)
}

fn compact_tab_strip(
    active_idx: usize,
    experimental_mode: bool,
    content_w: f32,
    theme: Theme,
) -> (El, f32) {
    let tabs = catalog::visible_tabs(experimental_mode);
    let ls = theme.layout_scale();
    let pad = 3.0_f32;
    let gap = 3.0_f32;
    let tab_w = ((content_w - pad * 2. - gap * tabs.len().saturating_sub(1) as f32)
        / tabs.len().max(1) as f32)
        .max(24.);
    let tab_h = (28. * ls).round();
    let strip_h = tab_h + pad * 2.;
    let pill_r = tab_h * 0.5;
    let active_x = pad + active_idx as f32 * (tab_w + gap);

    let mut active_pill = el()
        .key("compact-tab-active")
        .absolute(active_x, pad)
        .size(tab_w, tab_h)
        .radius(pill_r)
        .continuous_corners()
        .fill(theme.highlight())
        .shadow(2., 8., theme.highlight().alpha(0.26));
    if theme.motion {
        active_pill = active_pill
            .lead(Spring::new(0.20, 0.26), Spring::new(0.39, 0.14))
            .motion_intent(MotionIntent::OVERSHOOT)
            .motion_blur(
                MotionBlur::auto()
                    .with_shutter_angle(140.0)
                    .with_smooth_shutter(true)
                    .with_max_radius(10.0),
            );
    }

    let mut labels = row().size(content_w, strip_h).px(pad).gap(gap).center_y();
    for (idx, meta) in tabs.into_iter().enumerate() {
        let selected = idx == active_idx;
        labels = labels.child(
            el().key(meta.key)
                .role("button")
                .label(meta.title)
                .focusable(true)
                .focus_ring(1.5, 1., theme.highlight())
                .size(tab_w, tab_h)
                .center()
                .radius(pill_r)
                .continuous_corners()
                .cursor(Cursor::Pointer)
                .press_scale(0.96)
                .on_press(move |s: &mut Player, tx: &mut Tx| {
                    s.settings_ui.select_tab(meta.tab);
                    s.hover.clear();
                    tx.animated();
                })
                .child(styled_text(meta.title, theme.ty_sub_strong()).color(if selected {
                    if theme.light { white() } else { ink() }
                } else {
                    theme.fg.alpha(0.84)
                })),
        );
    }
    let strip = el()
        .size(content_w, strip_h)
        .radius(strip_h * 0.5)
        .continuous_corners()
        .fill(theme.fg.alpha(if theme.light { 0.06 } else { 0.08 }))
        .child(active_pill)
        .child(labels);
    (strip, strip_h)
}

/// Interactive macOS Tahoe overlay scrollbar thumb shown whenever content overflows.
fn overlay_scrollbar(
    scroll: (f32, f32, f32),
    track_h: f32,
    scroll_key: String,
    theme: Theme,
) -> Option<El> {
    let (offset_y, max_y, viewport_h) = scroll;
    if max_y <= 1.5 || track_h < 32. || viewport_h <= 1. {
        return None;
    }
    let total_h = viewport_h + max_y;
    let thumb_h = ((viewport_h / total_h) * track_h).clamp(28., (track_h - 6.).max(28.));
    let travel = (track_h - thumb_h).max(1.);
    let frac = (offset_y / max_y).clamp(0., 1.);
    let thumb_y = frac * travel;
    let drag_key = scroll_key.clone();

    let thumb = el()
        .key("settings-scrollbar-thumb")
        .absolute(2., thumb_y)
        .size(4.5, thumb_h)
        .radius(2.25)
        .fill(theme.fg.alpha(if theme.light { 0.24 } else { 0.28 }));

    Some(
        el().key("settings-scrollbar")
            .role("scrollbar")
            .label("设置内容滚动条")
            .size(8., track_h)
            .cursor(Cursor::Pointer)
            .wheel_scrolls(scroll_key)
            .on_drag(move |_: &mut Player, d: &mut Drag, tx| {
                if matches!(d.phase, Phase::Down | Phase::Move) {
                    let target_frac = ((d.y - thumb_h * 0.5) / travel).clamp(0., 1.);
                    tx.scroll_to_y(drag_key.clone(), target_frac * max_y);
                }
            })
            .child(thumb),
    )
}

fn scrollable_content(
    s: &Player,
    pane_w: f32,
    scroll_h: f32,
    wide: bool,
    matched_indices: &[usize],
    focused: Option<usize>,
    active_idx: usize,
    theme: Theme,
) -> El {
    let query = s.settings_ui.query();
    let searching = !query.is_empty();
    let bar_gutter = if wide { 10. } else { 8. };
    let content_w = (pane_w - bar_gutter).max(120.);
    let inline = content_w >= 412.;
    let body = if searching {
        sections::page_search(query, matched_indices, focused, s, content_w, inline, theme)
    } else {
        let effective_tab = if !s.settings.experimental_mode
            && s.settings_ui.tab == crate::SettingsTab::Experimental
        {
            crate::SettingsTab::Appearance
        } else {
            s.settings_ui.tab
        };
        sections::page_tab(effective_tab, s, content_w, inline, theme)
    };
    let page_key = if let Some(focus_idx) = focused {
        format!("settings-page-focus-{focus_idx}")
    } else if searching {
        "settings-page-search".into()
    } else {
        format!("settings-page-{active_idx}")
    };
    let scroll_key = format!("settings-scroll-{active_idx}-{focused:?}-{query}");
    let mut inner = col().key(page_key).w(content_w).pb(14.).child(body);
    if theme.motion && !searching {
        inner = inner
            .transition(Transition::offset(0., 5.).combined(Transition::opacity()))
            .transition_motion(Curve::tween(0.18, Easing::ENTER), Curve::linear(0.04));
    }
    let viewport = col()
        .key(scroll_key.clone())
        .size(content_w, scroll_h)
        .scroll(ScrollSpec::default())
        .scroll_edge_fade(if wide { 16. } else { 10. })
        .scroll_margin(18.)
        .on_scroll_offset_state(|s: &mut Player, pos, tx| {
            let scrolled_away = (s.settings_ui.scroll.0 - pos.offset[1]).abs() > 4.0;
            let changed = s
                .settings_ui
                .update_scroll(pos.offset[1], pos.max[1], pos.viewport[1]);
            if scrolled_away && s.settings_ui.close_dropdown() {
                s.hover.clear();
                tx.animated();
            } else if !changed {
                tx.live_only();
            }
        })
        .child(inner);

    let mut host = el()
        .key("settings-scroll-host")
        .size(pane_w, scroll_h)
        .child(viewport);
    if let Some(bar) = overlay_scrollbar(s.settings_ui.scroll, scroll_h, scroll_key, theme) {
        host = host.child(bar.absolute(pane_w - 8., 0.));
    }
    host
}

fn modal_workspace(
    s: &Player,
    width: f32,
    height: f32,
    matched_indices: &[usize],
    theme: Theme,
) -> El {
    let query = s.settings_ui.query();
    let searching = !query.is_empty();
    let focused = s
        .settings_ui
        .focused_item
        .filter(|idx| searching && matched_indices.contains(idx));
    let effective_tab = if !s.settings.experimental_mode
        && s.settings_ui.tab == crate::SettingsTab::Experimental
    {
        crate::SettingsTab::Appearance
    } else {
        s.settings_ui.tab
    };
    let active_idx = catalog::visible_tab_index(effective_tab, s.settings.experimental_mode);
    let ls = theme.layout_scale();
    let wide = width >= 640.;

    let layout = if wide {
        let outer = 12.0_f32;
        let gap = 16.0_f32;
        let rail_w = (width * 0.255 * ls.clamp(1.0, 1.10))
            .round()
            .clamp(192., 228.);
        let rail_h = (height - outer * 2.).max(80.);
        let right_x = outer + rail_w + gap;
        let right_w = (width - right_x - 14.).max(220.);
        let top_h = (52. * ls.clamp(1.0, 1.12)).round();
        let scroll_h = (height - outer - top_h - 8. - outer).max(40.);

        let cur = catalog::tab_meta(effective_tab);
        let (title, subtitle) = if let Some(idx) = focused {
            let entry = &INDEX[idx];
            (
                entry.title.to_owned(),
                format!("已定位至「{}」分组", catalog::tab_meta(entry.tab).title),
            )
        } else if searching {
            (
                "搜索结果".to_owned(),
                format!("共找到 {} 项相关设置", matched_indices.len()),
            )
        } else {
            (cur.title.to_owned(), cur.summary.to_owned())
        };

        let right_header = row()
            .key("settings-modal-header")
            .size(right_w, top_h)
            .pr(4.)
            .center_y()
            .justify_between()
            .child(
                col()
                    .w((right_w - 48.).max(120.))
                    .gap(1.)
                    .child(
                        styled_text(title, theme.ty_heading())
                            .color(theme.fg)
                            .max_w((right_w - 48.).max(120.))
                            .truncate_fade(),
                    )
                    .child(
                        styled_text(subtitle, theme.ty_caption())
                            .color(theme.fg.alpha(0.54))
                            .max_w((right_w - 48.).max(120.))
                            .truncate_fade(),
                    ),
            )
            .child(close_orb(theme));

        let right_pane = col()
            .absolute(right_x, outer)
            .size(right_w, rail_h)
            .gap(8.)
            .child(right_header)
            .child(scrollable_content(
                s,
                right_w,
                scroll_h,
                true,
                matched_indices,
                focused,
                active_idx,
                theme,
            ));

        el().absolute(0., 0.)
            .size(width, height)
            .child(
                floating_sidebar(
                    s,
                    active_idx,
                    matched_indices,
                    focused,
                    rail_w,
                    rail_h,
                    theme,
                )
                .absolute(outer, outer),
            )
            .child(right_pane)
    } else {
        let inset = 12.0_f32;
        let content_w = (width - inset * 2.).max(120.);
        let header_h = (48. * ls.clamp(1.0, 1.12)).round();
        let search_w = (content_w - 118.).clamp(96., 224.);
        let compact_header = row()
            .key("settings-modal-header")
            .size(content_w, header_h)
            .center_y()
            .justify_between()
            .child(
                row()
                    .center_y()
                    .gap(7.)
                    .child(icon(&SETTINGS, 16.).color(theme.highlight()))
                    .child(styled_text("设置", theme.ty_heading()).color(theme.fg)),
            )
            .child(
                row()
                    .center_y()
                    .gap(7.)
                    .child(search_box(s, search_w, theme))
                    .child(close_orb(theme)),
            );

        let mut pane = col()
            .absolute(inset, inset)
            .size(content_w, (height - inset * 2.).max(60.))
            .gap(8.)
            .child(compact_header);
        let mut scroll_h = (height - inset * 2. - header_h - 8.).max(36.);
        if !searching {
            let (strip, strip_h) =
                compact_tab_strip(active_idx, s.settings.experimental_mode, content_w, theme);
            pane = pane.child(strip);
            scroll_h = (scroll_h - strip_h - 8.).max(32.);
        }
        pane.child(scrollable_content(
            s,
            content_w,
            scroll_h,
            false,
            matched_indices,
            focused,
            active_idx,
            theme,
        ))
    };

    el().key("settings-page")
        .role("region")
        .label("设置")
        .absolute(0., 0.)
        .size(width, height)
        .on_background_press(|s: &mut Player, tx: &mut Tx| {
            if s.settings_ui.close_dropdown() {
                s.hover.clear();
                tx.animated();
            }
        })
        .child(layout)
}

/// Renders Player Land's unified floating Apple macOS 26 Tahoe Liquid Glass Settings modal dialog.
pub(super) fn dialog(host: El, s: &Player, w: f32, h: f32, theme: Theme) -> El {
    let width = (w * 0.86)
        .clamp(680., 920.)
        .min((w - 24.).max(240.))
        .floor();
    let height = (h * 0.88)
        .clamp(380., 620.)
        .min((h - 24.).max(152.))
        .floor();
    let radius = if width >= 640. { 24. } else { 18. };

    let query = s.settings_ui.query();
    let matched_indices = if !query.is_empty() {
        catalog::search_matches(query, s.settings.experimental_mode)
    } else {
        Vec::new()
    };

    let workspace = modal_workspace(s, width, height, &matched_indices, theme);
    let inner = el()
        .key("settings-dialog-content")
        .absolute(0., 0.)
        .size(width, height)
        .radius(radius)
        .clip_rounded(radius)
        .child(workspace);

    let mut panel = el()
        .key("settings-dialog")
        .size(width, height)
        .radius(radius)
        .continuous_corners()
        .shadow(
            14.,
            42.,
            Color::BLACK.alpha(if theme.light { 0.20 } else { 0.48 }),
        )
        .on_press(|s: &mut Player, tx: &mut Tx| {
            if s.settings_ui.close_dropdown() {
                s.hover.clear();
                tx.animated();
            }
        });
    if theme.glass {
        panel = transport::liquid_glass_on(
            panel,
            radius,
            transport::GlassMode::ModalSheet,
            theme,
            None,
        );
    } else {
        panel = panel
            .fill(theme.base)
            .border(1., theme.fg.alpha(if theme.high_contrast { 0.28 } else { 0.14 }));
    }
    let panel = zoom_popup(panel.child(inner), 1.045, theme);
    let panel = if theme.motion {
        panel.transition_opacity_motion(
            Curve::tween(0.20, Easing::EASE_OUT),
            Curve::tween(0.16, Easing::EASE_IN_OUT),
        )
    } else {
        panel
    };

    let scrim_alpha = if s.media.file.is_some() {
        0.30
    } else if theme.light {
        0.12
    } else {
        0.28
    };
    let scrim = overlay_scrim("settings-scrim", w, h, theme, 0.20, 0.16)
        .fill(Color::BLACK.alpha(scrim_alpha));
    // Keep focus and wheel isolation around the panel and its anchored menus.
    let mut dialog = host
        .role("dialog")
        .label("设置")
        .center()
        .modal_tx(false, Player::escape_settings)
        .key_layer(Player::settings_key)
        .on_press(|s: &mut Player, tx: &mut Tx| s.appearance(false, tx))
        .child(scrim)
        .child(panel);
    if let Some(popover) = controls::dropdown_popover(s, theme) {
        dialog = dialog.child(popover);
    }
    if s.settings_ui.exp_unlock_modal {
        dialog = dialog.child(exp_unlock_consent_modal(s, w, h, theme));
    }
    dialog
}

/// Liquid Glass risk disclosure dialog triggered after 5 taps on the About version badge.
/// Enforces a 5-second reading countdown before unlocking Experimental features & RC updates.
fn exp_unlock_consent_modal(s: &Player, w: f32, h: f32, theme: Theme) -> El {
    let accent = Color::srgb(if theme.light { 0xd97706 } else { 0xfbbf24 });
    let ls = theme.layout_scale();
    let rem = s.settings_ui.exp_unlock_remaining_secs(s.now);
    let can_confirm = rem == 0;
    let card_w = (440. * ls.clamp(0.95, 1.08)).round().min((w - 36.).max(280.));
    let pad = 20.0_f32;
    let inner_w = card_w - pad * 2.;
    let radius = 20.0_f32;

    let notices = [
        (
            "前沿实验性功能",
            "将解锁「实验性」页面（如本地离线语音听写、未定型交互实验室），识别准确度与功能形态可能随版本大幅调整。",
        ),
        (
            "候选发布版（RC）更新通道",
            "应用内更新将开始接收预发布候选版本（例如 v0.1.5-rc1），让你抢先体验最新进展，但可能遇到未发现的 Bug、偶发渲染异常或配置变动。",
        ),
        (
            "随时可一键退出",
            "开启后可随时在「设置 → 实验性」顶部点击「退出实验性」，立即关闭实验能力并恢复稳定的正式版更新通道。",
        ),
    ];

    let mut notice_list = col().w(inner_w).gap(8.);
    for (idx, (head, body)) in notices.into_iter().enumerate() {
        notice_list = notice_list.child(
            col()
                .key(format!("exp-notice-{idx}"))
                .w(inner_w)
                .px(12.)
                .py(9.)
                .gap(3.)
                .radius(11.)
                .continuous_corners()
                .fill(theme.fg.alpha(if theme.light { 0.045 } else { 0.065 }))
                .border(1., theme.fg.alpha(if theme.light { 0.075 } else { 0.09 }))
                .child(styled_text(head, theme.ty_sub_strong()).color(theme.fg))
                .child(
                    styled_text(body, theme.ty_caption())
                        .color(theme.fg.alpha(0.68))
                        .w((inner_w - 24.).max(120.))
                        .wrap(),
                ),
        );
    }

    let confirm_label = if can_confirm {
        "同意并开启".to_owned()
    } else {
        format!("请先阅读 ({rem}s)")
    };
    let btn_h = (32. * ls.clamp(0.95, 1.08)).round();
    let confirm_btn = if can_confirm {
        button(
            "exp-unlock-confirm",
            "同意并开启实验性与候选更新通道",
            styled_text(confirm_label, theme.ty_sub_strong())
                .color(if theme.light { white() } else { ink() }),
            |s, tx| {
                s.enable_experimental_mode(tx);
            },
        )
        .size(126., btn_h)
        .radius(btn_h * 0.5)
        .fill(accent)
        .hover(accent.mix(white(), 0.10))
        .press_scale(0.96)
    } else {
        el()
            .key("exp-unlock-confirm-locked")
            .size(126., btn_h)
            .radius(btn_h * 0.5)
            .center()
            .fill(theme.fg.alpha(if theme.light { 0.07 } else { 0.10 }))
            .border(1., theme.fg.alpha(if theme.light { 0.10 } else { 0.14 }))
            .child(
                styled_text(confirm_label, theme.ty_sub_strong().features("'tnum' 1"))
                    .color(theme.fg.alpha(0.42)),
            )
    };

    let cancel_btn = button(
        "exp-unlock-cancel",
        "取消开启实验性模式",
        styled_text("取消", theme.ty_sub()).color(theme.fg.alpha(0.76)),
        |s, tx| {
            s.close_exp_unlock_modal(tx);
        },
    )
    .size(72., btn_h)
    .radius(btn_h * 0.5)
    .fill(theme.fg.alpha(if theme.light { 0.06 } else { 0.09 }))
    .hover(theme.fg.alpha(if theme.light { 0.10 } else { 0.14 }))
    .press_scale(0.96);

    let header = row()
        .w(inner_w)
        .gap(11.)
        .center_y()
        .child(
            el().size(34., 34.)
                .radius(10.)
                .continuous_corners()
                .center()
                .fill(accent.alpha(if theme.light { 0.13 } else { 0.20 }))
                .child(icon(&FLASK, 18.).color(accent)),
        )
        .child(
            col()
                .w((inner_w - 46.).max(140.))
                .gap(2.)
                .child(
                    styled_text("开启实验性模式与 RC 更新通道", theme.ty_body())
                        .color(theme.fg)
                        .w((inner_w - 46.).max(140.))
                        .wrap(),
                )
                .child(
                    styled_text("请仔细阅读以下风险与权限说明", theme.ty_caption())
                        .color(theme.fg.alpha(0.58)),
                ),
        );

    let footer = row()
        .w(inner_w)
        .center_y()
        .justify_between()
        .child(cancel_btn)
        .child(confirm_btn);

    let content = col()
        .w(card_w)
        .padding(pad)
        .gap(14.)
        .child(header)
        .child(notice_list)
        .child(footer);

    let mut card = el()
        .key("exp-unlock-modal")
        .role("dialog")
        .label("开启实验性模式确认")
        .w(card_w)
        .radius(radius)
        .continuous_corners()
        .shadow(
            16.,
            44.,
            Color::BLACK.alpha(if theme.light { 0.22 } else { 0.56 }),
        )
        .on_press(|_: &mut Player| {})
        .child(content);
    if theme.glass {
        card = transport::liquid_glass_on(
            card,
            radius,
            transport::GlassMode::ModalSheet,
            theme,
            None,
        );
    } else {
        card = card
            .fill(theme.base)
            .border(1., theme.fg.alpha(if theme.high_contrast { 0.28 } else { 0.16 }));
    }
    let card = zoom_popup(card, 1.05, theme);

    el().key("exp-unlock-overlay")
        .absolute(0., 0.)
        .size(w, h)
        .center()
        .fill(Color::BLACK.alpha(if theme.light { 0.18 } else { 0.42 }))
        .on_press(|s: &mut Player, tx: &mut Tx| {
            s.close_exp_unlock_modal(tx);
        })
        .child(card)
}
