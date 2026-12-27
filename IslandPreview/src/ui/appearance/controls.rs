use super::super::*;
use crate::settings::{EqScopeMode, LiquidGlassTuning, PlayOrder, Settings, TextScale};
use rune::{Drag, Icon, MotionBlur, MotionIntent, Phase, Shadow, Side};

fn row_divider(theme: Theme) -> Color {
    tokens::hairline_divider(theme)
}

/// Indented `0.5pt` Apple/Douasa hairline divider inside a single-layer inset card.
pub(super) fn hairline(width: f32, theme: Theme) -> El {
    let inset = tokens::HAIRLINE_INSET;
    el().w(width)
        .h(tokens::HAIRLINE)
        .px(inset)
        .child(
            el().size((width - inset * 2.).max(0.), tokens::HAIRLINE)
                .fill(row_divider(theme)),
        )
}

fn with_hairline(width: f32, divider: bool, theme: Theme, item: El) -> El {
    if divider {
        col().w(width).child(hairline(width, theme)).child(item)
    } else {
        item
    }
}

pub(super) fn section_title(width: f32, title: &str, theme: Theme) -> El {
    let h = (26. * theme.layout_scale()).round();
    row()
        .size(width, h)
        .pt(6.)
        .px(tokens::SPACE_4)
        .center_y()
        .child(styled_text(title, TextStyle::new(theme.font_px(13.), 600.)
            .lh(theme.line_px(18.))).color(theme.fg.alpha(0.88)))
}

pub(super) fn setting_group(width: f32) -> El {
    col().w(width)
}

/// Segmented picker with a single selection that moves between choices.
fn choices<const N: usize>(
    s: &Player,
    theme: Theme,
    width: f32,
    group: &'static str,
    hover_group: HoverGroup,
    hover_key: &'static str,
    active_key: &'static str,
    items: [(&str, Settings); N],
    current: Settings,
) -> El {
    let pad = 3.0_f32;
    let gap = 2.0_f32;
    let cell = (width - pad * 2. - gap * (N.saturating_sub(1)) as f32) / N as f32;
    let bar_h = (32. * theme.layout_scale()).round();
    let pill_h = bar_h - pad * 2.;
    let track_r = bar_h * 0.5;
    let pill_r = tokens::concentric(track_r, pad);
    let active_idx = items.iter().position(|(_, next)| *next == current);

    let mut wrap = el()
        .size(width, bar_h)
        .radius(track_r)
        .continuous_corners()
        .fill(if theme.light {
            theme.fg.alpha(0.055)
        } else {
            Color::BLACK.alpha(0.28)
        })
        .border(
            tokens::HAIRLINE,
            if theme.light {
                theme.fg.alpha(0.065)
            } else {
                white().alpha(0.08)
            },
        )
        .on_hover_change(move |s: &mut Player, over, tx| {
            if !over {
                s.hover.leave_group(hover_group, tx);
            }
        });
    if let Some(idx) = s.hover.index(hover_group)
        && idx < N
        && Some(idx) != active_idx
    {
        wrap = wrap.child(sliding_plate(
            hover_key,
            [pad + idx as f32 * (cell + gap), pad, cell, pill_h],
            pill_r,
            theme.fg.alpha(if theme.light { 0.05 } else { 0.07 }),
            theme,
        ));
    }
    if let Some(idx) = active_idx {
        // Apple macOS 26 Tahoe elevated neutral-glass segmented thumb (replaces loud colored slabs).
        let mut pill = el()
            .key(active_key)
            .absolute(pad + idx as f32 * (cell + gap), pad)
            .size(cell, pill_h)
            .radius(pill_r)
            .continuous_corners()
            .fill(if theme.light {
                Color::srgb(0xffffff).alpha(0.94)
            } else {
                white().alpha(0.17)
            })
            .border(
                tokens::HAIRLINE,
                if theme.light {
                    theme.fg.alpha(0.06)
                } else {
                    white().alpha(0.20)
                },
            )
            .box_shadow(Shadow {
                x: 0.,
                y: 1.,
                blur: 0.,
                spread: 0.,
                color: white().alpha(if theme.light { 0.95 } else { 0.22 }),
                inset: true,
            })
            .shadow(
                1.5,
                6.,
                Color::BLACK.alpha(if theme.light { 0.09 } else { 0.28 }),
            );
        if theme.motion {
            pill = pill
                .lead(Spring::new(0.20, 0.26), Spring::new(0.39, 0.14))
                .motion_intent(MotionIntent::OVERSHOOT)
                .motion_blur(
                    MotionBlur::auto()
                        .with_shutter_angle(145.0)
                        .with_smooth_shutter(true)
                        .with_max_radius(11.0),
                );
        }
        wrap = wrap.child(pill);
    }
    let mut bar = row()
        .key(format!("{group}-bar"))
        .size(width, bar_h)
        .center_y()
        .gap(gap)
        .px(pad);
    for (i, (name, next)) in items.into_iter().enumerate() {
        let active = Some(i) == active_idx;
        let fg = if active {
            if theme.light { theme.fg } else { white() }
        } else {
            theme.fg.alpha(0.66)
        };
        bar = bar.child(
            el().key(format!("{group}-{i}"))
                .size(cell, pill_h)
                .label(name)
                .role("button")
                .focusable(true)
                .focus_ring(1.5, 1., theme.highlight())
                .center()
                .radius(pill_r)
                .cursor(Cursor::Pointer)
                .press_scale(0.97)
                .on_hover_change(move |s: &mut Player, over, tx| {
                    if over {
                        s.hover.enter(hover_group, i, tx);
                    }
                })
                .on_press(move |s: &mut Player, tx: &mut Tx| {
                    s.settings_ui.close_dropdown();
                    s.apply_settings(next, tx);
                    tx.animated();
                })
                .child(
                    styled_text(name, theme.ty_sub_strong().features("'tnum' 1"))
                        .color(fg)
                        .max_w((cell - 8.).max(24.))
                        .truncate_fade(),
                ),
        );
    }
    wrap.child(bar)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn choice_row<const N: usize>(
    s: &Player,
    theme: Theme,
    width: f32,
    wide: bool,
    title: &str,
    desc: &str,
    control_w: f32,
    group: &'static str,
    hover_group: HoverGroup,
    hover_key: &'static str,
    active_key: &'static str,
    items: [(&str, Settings); N],
    divider: bool,
) -> El {
    let desired_seg = (control_w * theme.layout_scale().max(1.)).round();
    let inline = wide && width >= desired_seg + 206.;
    let seg_w = if inline {
        desired_seg.min(width - 188.)
    } else {
        width - 32.
    };
    let seg = choices(
        s,
        theme,
        seg_w,
        group,
        hover_group,
        hover_key,
        active_key,
        items,
        s.settings,
    );
    let item = if inline {
        let text_w = (width - 32. - seg_w - 16.).max(100.);
        row()
            .w(width)
            .px(16.)
            .py(12.)
            .center_y()
            .justify_between()
            .child(
                col()
                    .w(text_w)
                    .gap(2.)
                    .child(styled_text(title, theme.ty_body()).color(theme.fg).w(text_w).wrap())
                    .child(
                        styled_text(desc, theme.ty_sub())
                            .color(theme.fg.alpha(0.65))
                            .w(text_w)
                            .wrap(),
                    ),
            )
            .child(seg)
    } else {
        col()
            .w(width)
            .px(16.)
            .py(12.)
            .gap(9.)
            .child(
                col()
                    .w(width - 32.)
                    .gap(2.)
                    .child(
                        styled_text(title, theme.ty_body())
                            .color(theme.fg)
                            .w(width - 32.)
                            .wrap(),
                    )
                    .child(
                        styled_text(desc, theme.ty_sub())
                            .color(theme.fg.alpha(0.65))
                            .w(width - 32.)
                            .wrap(),
                    ),
            )
            .child(seg)
    };
    with_hairline(width, divider, theme, item)
}

/// Multi-select per-icon pinning control for the Home search bar's quick actions.
pub(super) fn pinned_actions_row(
    theme: Theme,
    width: f32,
    settings: Settings,
    divider: bool,
) -> El {
    let accent = theme.highlight();
    let ls = theme.layout_scale();
    let pinned = settings.home_pinned_actions;
    let items: [(&'static str, &'static str, &'static Icon, bool, Settings); 4] = [
        (
            "pin-action-recent",
            "最近播放",
            &HISTORY,
            pinned.recent,
            Settings {
                home_pinned_actions: crate::settings::HomePinnedActions {
                    recent: !pinned.recent,
                    ..pinned
                },
                ..settings
            },
        ),
        (
            "pin-action-playlist",
            "播放列表",
            &LIST,
            pinned.playlist,
            Settings {
                home_pinned_actions: crate::settings::HomePinnedActions {
                    playlist: !pinned.playlist,
                    ..pinned
                },
                ..settings
            },
        ),
        (
            "pin-action-new",
            "新建",
            &PLUS,
            pinned.new_playlist,
            Settings {
                home_pinned_actions: crate::settings::HomePinnedActions {
                    new_playlist: !pinned.new_playlist,
                    ..pinned
                },
                ..settings
            },
        ),
        (
            "pin-action-open",
            "打开文件",
            &OPEN_MEDIA,
            pinned.open_file,
            Settings {
                home_pinned_actions: crate::settings::HomePinnedActions {
                    open_file: !pinned.open_file,
                    ..pinned
                },
                ..settings
            },
        ),
    ];

    let inner_w = (width - 32.).max(180.);
    let gap = 6.0_f32;
    let pill_w = ((inner_w - gap * 3.) / 4.).floor().max(52.);
    let pill_h = (32. * ls).round();
    let pill_r = pill_h * 0.5;
    let label_style = theme.ty_sub_strong();

    let mut pills = row().key("pin-search-actions-bar").w(inner_w).gap(gap).center_y();
    for (key, label, glyph, active, next) in items {
        let fg = if active {
            if theme.light { theme.fg } else { white() }
        } else {
            theme.fg.alpha(0.62)
        };
        let mut pill = el()
            .key(key)
            .role("button")
            .label(label)
            .focusable(true)
            .focus_ring(1.5, 1., accent)
            .size(pill_w, pill_h)
            .radius(pill_r)
            .continuous_corners()
            .center()
            .cursor(Cursor::Pointer)
            .press_scale(0.96)
            .on_press(move |s: &mut Player, tx: &mut Tx| {
                s.settings_ui.close_dropdown();
                s.apply_settings(next, tx);
                tx.animated();
            })
            .child(
                row()
                    .center()
                    .gap(5.)
                    .child(icon(glyph, 13.5).color(if active { accent } else { fg }))
                    .child(
                        styled_text(label, label_style)
                            .color(fg)
                            .max_w((pill_w - 28.).max(24.))
                            .truncate_fade(),
                    ),
            );
        if active {
            pill = pill
                .fill(if theme.light {
                    Color::srgb(0xffffff).alpha(0.92)
                } else {
                    white().alpha(0.16)
                })
                .border(
                    tokens::HAIRLINE,
                    if theme.light {
                        accent.alpha(0.32)
                    } else {
                        white().alpha(0.22)
                    },
                )
                .shadow(
                    1.5,
                    6.,
                    Color::BLACK.alpha(if theme.light { 0.08 } else { 0.24 }),
                );
        } else {
            pill = pill
                .fill(if theme.light {
                    theme.fg.alpha(0.04)
                } else {
                    Color::BLACK.alpha(0.20)
                })
                .border(
                    tokens::HAIRLINE,
                    theme.fg.alpha(if theme.light { 0.065 } else { 0.08 }),
                )
                .hover(theme.fg.alpha(if theme.light { 0.075 } else { 0.11 }));
        }
        pills = pills.child(pill);
    }

    let block = col()
        .w(width)
        .px(16.)
        .py(12.)
        .gap(9.)
        .child(
            col()
                .w(inner_w)
                .gap(2.)
                .child(styled_text("首页搜索框固定图标", theme.ty_body()).color(theme.fg))
                .child(
                    styled_text(
                        "按需选择固定在首页搜索框右侧的快捷入口（仅首页生效，可多选或全部取消）",
                        theme.ty_sub(),
                    )
                    .color(theme.fg.alpha(0.65))
                    .w(inner_w)
                    .wrap(),
                ),
        )
        .child(pills);
    with_hairline(width, divider, theme, block)
}

/// Reusable Apple macOS 26 Tahoe native dropdown trigger row.
/// The floating Liquid Glass option popover is mounted out-of-flow by [`dropdown_popover`]
/// via `El::anchored(...)` so opening any dropdown causes zero card stretch or layout shift.
/// Shared by Settings tabs and the Equalizer scope mode selector.
#[allow(clippy::too_many_arguments)]
pub(in crate::ui) fn dropdown_block<const N: usize>(
    s: &Player,
    theme: Theme,
    inner_w: f32,
    group: &'static str,
    title: &str,
    desc: &str,
    items: [(&'static str, Settings); N],
    trigger_min_w: f32,
) -> El {
    let active_idx = items
        .iter()
        .position(|(_, next)| *next == s.settings)
        .unwrap_or(0);
    let active_label = items[active_idx].0;
    let open = s.settings_ui.open_dropdown == Some(group);
    let accent = theme.highlight();
    let ls = theme.layout_scale();
    let trigger_h = (32. * ls).round();
    let trigger_w = (trigger_min_w * ls.clamp(0.95, 1.12))
        .round()
        .min((inner_w * 0.44).max(116.));
    let text_w = (inner_w - trigger_w - 16.).max(110.);
    let trigger_r = trigger_h * 0.5;

    let trigger_fill = if open {
        if theme.light {
            Color::srgb(0xffffff).alpha(0.92)
        } else {
            white().alpha(0.14)
        }
    } else if theme.light {
        Color::srgb(0xffffff).alpha(0.66)
    } else {
        white().alpha(0.075)
    };
    let trigger_border = if open {
        accent.alpha(if theme.light { 0.52 } else { 0.65 })
    } else if theme.light {
        theme.fg.alpha(0.085)
    } else {
        white().alpha(0.11)
    };

    let mut trigger = el()
        .key(format!("{group}-dropdown"))
        .role("button")
        .label(format!("{title}，当前 {active_label}"))
        .focusable(true)
        .focus_ring(1.5, 1., accent)
        .size(trigger_w, trigger_h)
        .radius(trigger_r)
        .continuous_corners()
        .fill(trigger_fill)
        .border(tokens::HAIRLINE, trigger_border)
        .box_shadow(Shadow {
            x: 0.,
            y: 1.,
            blur: 0.,
            spread: 0.,
            color: white().alpha(if theme.light { 0.88 } else { 0.13 }),
            inset: true,
        })
        .cursor(Cursor::Pointer)
        .hover(theme.fg.alpha(if theme.light { 0.05 } else { 0.11 }))
        .press(theme.fg.alpha(if theme.light { 0.09 } else { 0.16 }))
        .press_scale(0.965)
        .on_press(move |s: &mut Player, tx: &mut Tx| {
            s.settings_ui.toggle_dropdown(group);
            s.hover.clear();
            tx.animated();
        })
        .child(
            row()
                .size(trigger_w, trigger_h)
                .pl(13.)
                .pr(11.)
                .gap(6.)
                .center_y()
                .justify_between()
                .child(
                    styled_text(active_label, theme.ty_sub_strong().features("'tnum' 1"))
                        .color(theme.fg)
                        .max_w((trigger_w - 38.).max(52.))
                        .truncate_fade(),
                )
                .child(
                    icon(if open { &CHEVRON_UP } else { &CHEVRON_DOWN }, 12.).color(if open {
                        accent
                    } else {
                        theme.fg.alpha(0.65)
                    }),
                ),
        );
    if theme.light {
        trigger = trigger.shadow(1., 4., Color::BLACK.alpha(0.055));
    }

    row()
        .w(inner_w)
        .center_y()
        .justify_between()
        .child(
            col()
                .w(text_w)
                .gap(2.)
                .child(styled_text(title, theme.ty_body()).color(theme.fg).w(text_w).wrap())
                .child(
                    styled_text(desc, theme.ty_sub())
                        .color(theme.fg.alpha(0.61))
                        .w(text_w)
                        .wrap(),
                ),
        )
        // Rune follows the presented bounds of the anchor. Keep the button's
        // press animation inside a fixed slot so its rebound can't move the menu.
        .child(
            el().key(format!("{group}-anchor"))
                .size(trigger_w, trigger_h)
                .child(trigger),
        )
}

/// Compact Apple Liquid Glass dropdown trigger for selecting the microphone input device.
/// Lazily refreshes WinMM microphones when opened so cold startup stays free of audio-driver I/O.
pub(super) fn voice_mic_dropdown_block(s: &Player, theme: Theme, inner_w: f32) -> El {
    let group = "voice-mic";
    let current = s.voice.config.mic_device.trim();
    let active_label = if current.is_empty() {
        "自动选择"
    } else {
        current
    };
    let open = s.settings_ui.open_dropdown == Some(group);
    let accent = theme.highlight();
    let ls = theme.layout_scale();
    let trigger_h = (32. * ls).round();
    let trigger_w = (204. * ls.clamp(0.95, 1.12))
        .round()
        .min((inner_w * 0.52).max(132.));
    let text_w = (inner_w - trigger_w - 16.).max(100.);
    let trigger_r = trigger_h * 0.5;

    let trigger_fill = if open {
        if theme.light {
            Color::srgb(0xffffff).alpha(0.94)
        } else {
            white().alpha(0.15)
        }
    } else if theme.light {
        Color::srgb(0xffffff).alpha(0.76)
    } else {
        white().alpha(0.085)
    };
    let trigger_border = if open {
        accent.alpha(if theme.light { 0.65 } else { 0.72 })
    } else if theme.light {
        theme.fg.alpha(0.11)
    } else {
        white().alpha(0.14)
    };

    let mut trigger = el()
        .key("voice-mic-dropdown")
        .role("button")
        .label(format!("麦克风输入设备，当前 {active_label}"))
        .focusable(true)
        .focus_ring(1.5, 1., accent)
        .size(trigger_w, trigger_h)
        .radius(trigger_r)
        .continuous_corners()
        .fill(trigger_fill)
        .border(1., trigger_border)
        .box_shadow(Shadow {
            x: 0.,
            y: 1.,
            blur: 0.,
            spread: 0.,
            color: white().alpha(if theme.light { 0.88 } else { 0.13 }),
            inset: true,
        })
        .cursor(Cursor::Pointer)
        .hover(theme.fg.alpha(if theme.light { 0.05 } else { 0.11 }))
        .press(theme.fg.alpha(if theme.light { 0.09 } else { 0.16 }))
        .press_scale(0.965)
        .on_press(move |s: &mut Player, tx: &mut Tx| {
            if s.settings_ui.toggle_dropdown(group) {
                s.refresh_voice_mics(tx);
            }
            s.hover.clear();
            tx.animated();
        })
        .child(
            row()
                .size(trigger_w, trigger_h)
                .pl(13.)
                .pr(11.)
                .gap(6.)
                .center_y()
                .justify_between()
                .child(
                    styled_text(active_label, theme.ty_sub_strong().features("'tnum' 1"))
                        .color(theme.fg)
                        .max_w((trigger_w - 38.).max(52.))
                        .truncate_fade(),
                )
                .child(
                    icon(if open { &CHEVRON_UP } else { &CHEVRON_DOWN }, 12.).color(if open {
                        accent
                    } else {
                        theme.fg.alpha(0.65)
                    }),
                ),
        );
    if theme.light {
        trigger = trigger.shadow(1., 4., Color::BLACK.alpha(0.055));
    }

    row()
        .w(inner_w)
        .center_y()
        .justify_between()
        .child(
            col()
                .w(text_w)
                .gap(2.)
                .child(
                    styled_text("麦克风输入设备", theme.ty_body())
                        .color(theme.fg)
                        .w(text_w)
                        .wrap(),
                )
                .child(
                    styled_text("自动模式会跳过无信号的虚拟麦", theme.ty_sub())
                        .color(theme.fg.alpha(0.61))
                        .w(text_w)
                        .wrap(),
                ),
        )
        .child(
            el().key("voice-mic-anchor")
                .size(trigger_w, trigger_h)
                .child(trigger),
        )
}

fn dropdown_entries(group: &'static str, p: Settings) -> Option<(&'static str, Vec<(&'static str, Settings)>)> {
    Some(match group {
        "text-scale" => (
            "界面字号",
            vec![
                (TextScale::Compact.label(), Settings { text_scale: TextScale::Compact, ..p }),
                (TextScale::Standard.label(), Settings { text_scale: TextScale::Standard, ..p }),
                (TextScale::Comfortable.label(), Settings { text_scale: TextScale::Comfortable, ..p }),
                (TextScale::Large.label(), Settings { text_scale: TextScale::Large, ..p }),
            ],
        ),
        "delay" => (
            "播放时自动隐藏",
            vec![
                ("1.5 秒", Settings { delay_ms: 1500, ..p }),
                ("2.4 秒", Settings { delay_ms: 2400, ..p }),
                ("4 秒", Settings { delay_ms: 4000, ..p }),
                ("6 秒", Settings { delay_ms: 6000, ..p }),
            ],
        ),
        "lyric-motion" => (
            "音乐岛歌词动效",
            vec![
                (
                    crate::settings::LyricMotion::LineRoll.label(),
                    Settings { lyric_motion: crate::settings::LyricMotion::LineRoll, ..p },
                ),
                (
                    crate::settings::LyricMotion::GlyphReel.label(),
                    Settings { lyric_motion: crate::settings::LyricMotion::GlyphReel, ..p },
                ),
            ],
        ),
        "order" => (
            "默认播放顺序",
            vec![
                ("顺序播放", Settings { play_order: PlayOrder::Sequential, ..p }),
                ("列表循环", Settings { play_order: PlayOrder::LoopAll, ..p }),
                ("单集循环", Settings { play_order: PlayOrder::LoopOne, ..p }),
                ("随机播放", Settings { play_order: PlayOrder::Shuffle, ..p }),
            ],
        ),
        "jump" => (
            "快进 / 快退步长",
            vec![
                ("5 秒", Settings { jump_secs: 5, ..p }),
                ("10 秒", Settings { jump_secs: 10, ..p }),
                ("15 秒", Settings { jump_secs: 15, ..p }),
                ("30 秒", Settings { jump_secs: 30, ..p }),
            ],
        ),
        "volstep" => (
            "音量调节步进",
            vec![
                ("2%", Settings { volume_step: 2, ..p }),
                ("5%", Settings { volume_step: 5, ..p }),
                ("10%", Settings { volume_step: 10, ..p }),
            ],
        ),
        "eq-scope-mode" => (
            "均衡器作用域",
            vec![
                (EqScopeMode::Global.label(), Settings { eq_scope_mode: EqScopeMode::Global, ..p }),
                (EqScopeMode::Playlist.label(), Settings { eq_scope_mode: EqScopeMode::Playlist, ..p }),
                (EqScopeMode::File.label(), Settings { eq_scope_mode: EqScopeMode::File, ..p }),
            ],
        ),
        _ => return None,
    })
}

/// Out-of-flow floating Apple Liquid Glass dropdown popover anchored directly to its trigger pill.
/// Automatically flips upward near the bottom of `settings-dialog` and never stretches cards.
pub(super) fn dropdown_popover(s: &Player, theme: Theme) -> Option<El> {
    let group = s.settings_ui.open_dropdown?;
    if group == "voice-mic" {
        return Some(voice_mic_popover(s, theme));
    }
    let (title, items) = dropdown_entries(group, s.settings)?;
    let n = items.len();
    let active_idx = items
        .iter()
        .position(|(_, next)| *next == s.settings)
        .unwrap_or(0);
    let accent = theme.highlight();
    let ls = theme.layout_scale();

    let menu_w = (164. * ls.clamp(0.95, 1.12)).round();
    let pad = 4.0_f32;
    let opt_w = menu_w - pad * 2.;
    let opt_h = (30. * ls).round();
    let opt_gap = 2.0_f32;
    let list_h = n as f32 * opt_h + n.saturating_sub(1) as f32 * opt_gap;
    let menu_h = list_h + pad * 2.;
    let menu_r = tokens::RADIUS_LG;
    let opt_r = tokens::concentric(menu_r, pad);

    let mut list_wrap = el()
        .absolute(pad, pad)
        .size(opt_w, list_h)
        .on_hover_change(|s: &mut Player, over, tx| {
            if !over {
                s.hover.leave_group(HoverGroup::SettingsDropdown, tx);
            }
        });
    if let Some(h_idx) = s.hover.index(HoverGroup::SettingsDropdown)
        && h_idx < n
        && h_idx != active_idx
    {
        list_wrap = list_wrap.child(sliding_plate(
            "settings-dropdown-hover",
            [0., h_idx as f32 * (opt_h + opt_gap), opt_w, opt_h],
            opt_r,
            theme.fg.alpha(if theme.light { 0.065 } else { 0.10 }),
            theme,
        ));
    }

    let mut opts_col = col().size(opt_w, list_h).gap(opt_gap);
    for (i, (name, next)) in items.into_iter().enumerate() {
        let selected = i == active_idx;
        let mut item_row = row()
            .key(format!("{group}-{i}"))
            .role("menuitem")
            .label(name)
            .focusable(true)
            .focus_ring(1.5, 0., accent)
            .size(opt_w, opt_h)
            .px(10.)
            .gap(8.)
            .center_y()
            .justify_between()
            .radius(opt_r)
            .continuous_corners()
            .cursor(Cursor::Pointer)
            .press(theme.fg.alpha(0.11))
            .press_scale(0.975)
            .on_hover_change(move |s: &mut Player, over, tx| {
                if over {
                    s.hover.enter(HoverGroup::SettingsDropdown, i, tx);
                }
            })
            .on_press(move |s: &mut Player, tx: &mut Tx| {
                s.settings_ui.close_dropdown();
                s.hover.clear();
                s.apply_settings(next, tx);
                tx.animated();
            })
            .child(
                styled_text(
                    name,
                    if selected {
                        theme.ty_sub_strong().features("'tnum' 1")
                    } else {
                        theme.ty_sub().features("'tnum' 1")
                    },
                )
                .color(if selected {
                    accent
                } else {
                    theme.fg.alpha(0.90)
                })
                .max_w((opt_w - 34.).max(52.))
                .truncate_fade(),
            );
        if selected {
            item_row = item_row
                .fill(accent.alpha(if theme.light { 0.13 } else { 0.19 }))
                .child(icon(&CHECK, 13.).color(accent));
        }
        opts_col = opts_col.child(item_row);
    }

    let mut menu_card = el()
        .key(format!("{group}-menu"))
        .role("menu")
        .label(format!("{title}选项"))
        .size(menu_w, menu_h)
        .radius(menu_r)
        .continuous_corners()
        .shadow(
            10.,
            28.,
            Color::BLACK.alpha(if theme.light { 0.14 } else { 0.46 }),
        )
        .on_press(|_: &mut Player| {})
        .anchored(format!("{group}-anchor"), Side::Bottom, Align::End, 6.0)
        .anchored_in("settings-dialog")
        .anchored_margin(10.0);
    if theme.glass {
        menu_card = transport::liquid_glass_on(
            menu_card,
            menu_r,
            transport::GlassMode::AdaptiveRegular,
            theme,
            None,
        );
    } else {
        menu_card = menu_card
            .fill(if theme.light {
                Color::srgb(0xffffff)
            } else {
                Color::srgb(0x252830)
            })
            .border(1., theme.fg.alpha(if theme.high_contrast { 0.28 } else { 0.14 }));
    }
    menu_card = menu_card.child(list_wrap.child(opts_col));
    menu_card = if theme.motion {
        menu_card.transition(Transition::opacity()).transition_motion(
            Curve::tween(0.13, Easing::EASE_OUT),
            Curve::tween(0.09, Easing::EASE_IN),
        )
    } else {
        menu_card.transition(Transition::none()).mount_whole()
    };
    Some(menu_card)
}

fn voice_mic_popover(s: &Player, theme: Theme) -> El {
    let accent = theme.highlight();
    let ls = theme.layout_scale();
    let current = s.voice.config.mic_device.trim();

    let mut choices: Vec<(String, String)> =
        vec![(String::new(), "自动选择（跳过静音虚拟麦）".into())];
    let mut found_current = current.is_empty();
    for dev in &s.voice.mic_devices {
        if dev == current {
            found_current = true;
        }
        choices.push((dev.clone(), dev.clone()));
    }
    if !found_current {
        choices.push((current.to_owned(), format!("{current}（未连接）")));
    }
    choices.truncate(12);

    let n = choices.len();
    let active_idx = choices
        .iter()
        .position(|(val, _)| val.as_str() == current)
        .unwrap_or(0);

    let menu_w = (276. * ls.clamp(0.95, 1.12)).round();
    let pad = 4.0_f32;
    let opt_w = menu_w - pad * 2.;
    let opt_h = (30. * ls).round();
    let opt_gap = 2.0_f32;
    let list_h = n as f32 * opt_h + n.saturating_sub(1) as f32 * opt_gap;
    let menu_h = list_h + pad * 2.;
    let menu_r = tokens::RADIUS_LG;
    let opt_r = tokens::concentric(menu_r, pad);

    let mut list_wrap = el()
        .absolute(pad, pad)
        .size(opt_w, list_h)
        .on_hover_change(|s: &mut Player, over, tx| {
            if !over {
                s.hover.leave_group(HoverGroup::SettingsDropdown, tx);
            }
        });
    if let Some(h_idx) = s.hover.index(HoverGroup::SettingsDropdown)
        && h_idx < n
        && h_idx != active_idx
    {
        list_wrap = list_wrap.child(sliding_plate(
            "settings-dropdown-hover",
            [0., h_idx as f32 * (opt_h + opt_gap), opt_w, opt_h],
            opt_r,
            theme.fg.alpha(if theme.light { 0.065 } else { 0.10 }),
            theme,
        ));
    }

    let mut opts_col = col().size(opt_w, list_h).gap(opt_gap);
    for (i, (dev_val, dev_label)) in choices.into_iter().enumerate() {
        let selected = i == active_idx;
        let val_for_click = dev_val.clone();
        let mut item_row = row()
            .key(format!("voice-mic-{i}"))
            .role("menuitem")
            .label(dev_label.clone())
            .focusable(true)
            .focus_ring(1.5, 0., accent)
            .size(opt_w, opt_h)
            .px(10.)
            .gap(8.)
            .center_y()
            .justify_between()
            .radius(opt_r)
            .continuous_corners()
            .cursor(Cursor::Pointer)
            .press(theme.fg.alpha(0.11))
            .press_scale(0.975)
            .on_hover_change(move |s: &mut Player, over, tx| {
                if over {
                    s.hover.enter(HoverGroup::SettingsDropdown, i, tx);
                }
            })
            .on_press(move |s: &mut Player, tx: &mut Tx| {
                s.settings_ui.close_dropdown();
                s.hover.clear();
                s.select_voice_mic(val_for_click.clone(), tx);
            })
            .child(
                styled_text(
                    dev_label,
                    if selected {
                        theme.ty_sub_strong().features("'tnum' 1")
                    } else {
                        theme.ty_sub().features("'tnum' 1")
                    },
                )
                .color(if selected {
                    accent
                } else {
                    theme.fg.alpha(0.90)
                })
                .max_w((opt_w - 34.).max(52.))
                .truncate_fade(),
            );
        if selected {
            item_row = item_row
                .fill(accent.alpha(if theme.light { 0.13 } else { 0.19 }))
                .child(icon(&CHECK, 13.).color(accent));
        }
        opts_col = opts_col.child(item_row);
    }

    let mut menu_card = el()
        .key("voice-mic-menu")
        .role("menu")
        .label("麦克风输入设备选项")
        .size(menu_w, menu_h)
        .radius(menu_r)
        .continuous_corners()
        .shadow(
            10.,
            28.,
            Color::BLACK.alpha(if theme.light { 0.14 } else { 0.46 }),
        )
        .on_press(|_: &mut Player| {})
        .anchored("voice-mic-anchor", Side::Bottom, Align::End, 6.0)
        .anchored_in("settings-dialog")
        .anchored_margin(10.0);
    if theme.glass {
        menu_card = transport::liquid_glass_on(
            menu_card,
            menu_r,
            transport::GlassMode::AdaptiveRegular,
            theme,
            None,
        );
    } else {
        menu_card = menu_card
            .fill(if theme.light {
                Color::srgb(0xffffff)
            } else {
                Color::srgb(0x252830)
            })
            .border(1., theme.fg.alpha(if theme.high_contrast { 0.28 } else { 0.14 }));
    }
    menu_card = menu_card.child(list_wrap.child(opts_col));
    if theme.motion {
        menu_card.transition(Transition::opacity()).transition_motion(
            Curve::tween(0.13, Easing::EASE_OUT),
            Curve::tween(0.09, Easing::EASE_IN),
        )
    } else {
        menu_card.transition(Transition::none()).mount_whole()
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn dropdown_row<const N: usize>(
    s: &Player,
    theme: Theme,
    width: f32,
    group: &'static str,
    title: &str,
    desc: &str,
    items: [(&'static str, Settings); N],
    divider: bool,
) -> El {
    let item = el()
        .w(width)
        .px(16.)
        .py(12.)
        .child(dropdown_block(s, theme, width - 32., group, title, desc, items, 148.));
    with_hairline(width, divider, theme, item)
}

/// Apple macOS 26 Tahoe switch with elongated luminous glass capsule thumb.
#[allow(clippy::too_many_arguments)]
pub(super) fn toggle_row(
    theme: Theme,
    width: f32,
    id: &'static str,
    title: &str,
    desc: &str,
    on: bool,
    next: Settings,
    divider: bool,
) -> El {
    let text_w = (width - 94.).max(80.);
    let mut knob = el()
        .size(20., 18.)
        .radius(9.)
        .continuous_corners()
        .absolute(if on { 19. } else { 3. }, 3.)
        .fill(white())
        .box_shadow(Shadow {
            x: 0.,
            y: 1.,
            blur: 0.,
            spread: 0.,
            color: white().alpha(0.95),
            inset: true,
        })
        .shadow(1.5, 4., Color::BLACK.alpha(0.18));
    if theme.motion {
        knob = knob
            .lead(Spring::new(0.18, 0.28), Spring::new(0.34, 0.16))
            .motion_intent(MotionIntent::OVERSHOOT)
            .motion_blur(
                MotionBlur::auto()
                    .with_shutter_angle(125.0)
                    .with_smooth_shutter(true)
                    .with_max_radius(8.0),
            );
    }
    let switch = el()
        .size(42., 24.)
        .radius(12.)
        .continuous_corners()
        .fill(if on {
            theme.highlight()
        } else {
            theme.fg.alpha(if theme.light { 0.15 } else { 0.20 })
        })
        .border(
            tokens::HAIRLINE,
            if on {
                white().alpha(0.22)
            } else {
                theme.fg.alpha(if theme.light { 0.08 } else { 0.10 })
            },
        )
        .child(knob);
    let item = row()
        .key(id)
        .role("button")
        .label(format!("{title}，{}", if on { "已开启" } else { "已关闭" }))
        .focusable(true)
        .focus_ring(1.5, 1., theme.highlight())
        .w(width)
        .px(16.)
        .py(12.)
        .center_y()
        .justify_between()
        .cursor(Cursor::Pointer)
        .hover(theme.fg.alpha(if theme.light { 0.035 } else { 0.05 }))
        .press(theme.fg.alpha(0.075))
        .on_press(move |s: &mut Player, tx: &mut Tx| {
            s.settings_ui.close_dropdown();
            s.apply_settings(next, tx);
            tx.animated();
        })
        .child(
            col()
                .w(text_w)
                .gap(2.)
                .child(styled_text(title, theme.ty_body()).color(theme.fg).w(text_w).wrap())
                .child(
                    styled_text(desc, theme.ty_sub())
                        .color(theme.fg.alpha(0.65))
                        .w(text_w)
                        .wrap(),
                ),
        )
        .child(switch);
    with_hairline(width, divider, theme, item)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn action_row(
    theme: Theme,
    width: f32,
    id: &'static str,
    title: &str,
    desc: &str,
    btn_label: &str,
    disabled: bool,
    divider: bool,
    on_press: impl Fn(&mut Player, &mut Tx) + 'static,
) -> El {
    let btn_style = theme.ty_sub_strong();
    let btn_h = (30. * theme.layout_scale()).round();
    let btn_r = btn_h * 0.5;
    let btn_w = (rune::text::advance(btn_label, btn_style).ceil() + 30.).clamp(78., 152.);
    let text_w = (width - btn_w - 48.).max(80.);
    let btn = if disabled {
        el().key(id)
            .size(btn_w, btn_h)
            .center()
            .radius(btn_r)
            .fill(theme.fg.alpha(0.04))
            .border(tokens::HAIRLINE, theme.fg.alpha(0.065))
            .child(styled_text(btn_label, theme.ty_sub()).color(theme.fg.alpha(0.35)))
    } else {
        button(
            id,
            title,
            styled_text(btn_label, btn_style).color(theme.fg),
            move |s, tx| {
                s.settings_ui.close_dropdown();
                on_press(s, tx);
            },
        )
        .size(btn_w, btn_h)
        .radius(btn_r)
        .fill(if theme.light {
            Color::srgb(0xffffff).alpha(0.72)
        } else {
            white().alpha(0.085)
        })
        .border(
            tokens::HAIRLINE,
            theme.fg.alpha(if theme.light { 0.095 } else { 0.13 }),
        )
        .hover(theme.fg.alpha(if theme.light { 0.065 } else { 0.14 }))
        .press(theme.fg.alpha(0.18))
        .focus_ring(1.5, 1., theme.highlight())
    };
    let item = row()
        .w(width)
        .px(16.)
        .py(12.)
        .center_y()
        .justify_between()
        .child(
            col()
                .w(text_w)
                .gap(2.)
                .child(styled_text(title, theme.ty_body()).color(theme.fg).w(text_w).wrap())
                .child(
                    styled_text(desc, theme.ty_sub())
                        .color(theme.fg.alpha(0.65))
                        .w(text_w)
                        .wrap(),
                ),
        )
        .child(btn);
    with_hairline(width, divider, theme, item)
}

fn glass_slider_thumb(x: f32, mid_y: f32, fill: Color, theme: Theme) -> El {
    el().size(18., 12.)
        .absolute(x, mid_y - 6.)
        .radius(6.)
        .continuous_corners()
        .fill(if theme.light { white() } else { fill.mix(white(), 0.78) })
        .border(1., fill.alpha(if theme.light { 0.42 } else { 0.65 }))
        .box_shadow(Shadow {
            x: 0.,
            y: 1.,
            blur: 0.,
            spread: 0.,
            color: white().alpha(0.90),
            inset: true,
        })
        .shadow(1.5, 5., Color::BLACK.alpha(if theme.light { 0.16 } else { 0.34 }))
}

pub(super) fn rgb_section(settings: Settings, theme: Theme, width: f32) -> El {
    let inner_w = width - 32.;
    let hex = format!("#{:06X}", settings.custom);
    let preview = row()
        .w(inner_w)
        .h(22.)
        .center_y()
        .justify_between()
        .child(
            row()
                .gap(8.)
                .center_y()
                .child(
                    el().size(16., 16.)
                        .radius(5.)
                        .fill(Color::srgb(settings.custom))
                        .border(1., theme.fg.alpha(0.18)),
                )
                .child(styled_text("自定义色值", theme.ty_sub()).color(theme.fg.alpha(0.60))),
        )
        .child(styled_text(hex, theme.ty_caption_num()).color(theme.fg.alpha(0.84)));
    let mut rows = col()
        .w(width)
        .px(16.)
        .py(8.)
        .gap(2.)
        .child(preview);
    let span = (inner_w - 68.).max(60.);
    let thumb_w = 18.0_f32;
    let travel = (span - thumb_w).max(1.);
    for (channel, shift, rgb) in [("R", 16, 0xff706c), ("G", 8, 0x43cc8c), ("B", 0, 0x638cff)] {
        let value = (settings.custom >> shift) & 255u32;
        let color = palette::legible(Color::srgb(rgb), theme.light);
        let x = travel * value as f32 / 255.;
        let track = el()
            .key(format!("channel-{channel}"))
            .size(span, 24.)
            .role("slider")
            .label(channel)
            .cursor(Cursor::Pointer)
            .child(
                el().size(span, 4.)
                    .absolute(0., 10.)
                    .radius(2.)
                    .fill(theme.fg.alpha(0.13)),
            )
            .child(
                el().size(x + thumb_w * 0.5, 4.)
                    .absolute(0., 10.)
                    .radius(2.)
                    .fill(color),
            )
            .child(glass_slider_thumb(x, 12., color, theme))
            .on_drag(move |s: &mut Player, d: &mut Drag, tx| {
                if matches!(d.phase, Phase::Down) {
                    d.data = value as f32;
                }
                let v = if d.cancelled() {
                    d.data as u32
                } else {
                    (((d.x - thumb_w * 0.5) / travel).clamp(0., 1.) * 255.).round() as u32
                };
                s.settings.custom = (s.settings.custom & !(255u32 << shift)) | (v << shift);
                if matches!(d.phase, Phase::Up) {
                    s.apply_settings(s.settings, tx);
                }
                tx.instant();
            });
        rows = rows.child(
            row()
                .size(inner_w, 24.)
                .center_y()
                .gap(10.)
                .child(
                    row()
                        .w(16.)
                        .h(24.)
                        .center_y()
                        .child(
                            styled_text(channel, theme.ty_caption_num())
                                .color(theme.fg.alpha(0.76)),
                        ),
                )
                .child(track)
                .child(
                    row()
                        .w(32.)
                        .h(24.)
                        .justify_end()
                        .center_y()
                        .child(
                            styled_text(value.to_string(), theme.ty_caption_num())
                                .color(theme.fg.alpha(0.76))
                                .align(Align::End),
                        ),
                ),
        );
    }
    rows
}

pub(super) fn glass_tuning_section(s: &Player, theme: Theme, width: f32) -> El {
    let settings = s.settings;
    let inner_w = width - 32.;
    let ls = theme.layout_scale();
    let tuning = settings.glass_tuning;
    let accent = theme.highlight();
    let chip_h = (26. * ls.clamp(0.95, 1.1)).round();
    let chip_r = chip_h * 0.5;
    let expanded = s.settings_ui.glass_tuning_open;
    let is_custom = tuning != LiquidGlassTuning::CLEAR
        && tuning != LiquidGlassTuning::STANDARD
        && tuning != LiquidGlassTuning::DEEP;

    let mut presets = row()
        .px(3.)
        .py(3.)
        .gap(2.)
        .center_y()
        .radius((chip_h + 6.) * 0.5)
        .continuous_corners()
        .fill(if theme.light {
            theme.fg.alpha(0.055)
        } else {
            Color::BLACK.alpha(0.28)
        })
        .border(
            tokens::HAIRLINE,
            if theme.light {
                theme.fg.alpha(0.065)
            } else {
                white().alpha(0.08)
            },
        );
    for (key, label, profile) in [
        ("glass-preset-clear", "通透", LiquidGlassTuning::CLEAR),
        ("glass-preset-standard", "标准", LiquidGlassTuning::STANDARD),
        ("glass-preset-deep", "深邃", LiquidGlassTuning::DEEP),
    ] {
        let active = tuning == profile;
        let mut chip = el()
            .key(key)
            .role("button")
            .label(label)
            .focusable(true)
            .focus_ring(1.5, 1., accent)
            .px(10.)
            .h(chip_h)
            .center()
            .radius(chip_r)
            .continuous_corners()
            .cursor(Cursor::Pointer)
            .press_scale(0.96)
            .on_press(move |s: &mut Player, tx: &mut Tx| {
                let next = Settings {
                    glass_tuning: profile,
                    ..s.settings
                };
                s.apply_settings(next, tx);
                tx.animated();
            })
            .child(
                styled_text(label, theme.ty_caption()).color(if active {
                    if theme.light { theme.fg } else { white() }
                } else {
                    theme.fg.alpha(0.68)
                }),
            );
        if active {
            chip = chip
                .fill(if theme.light {
                    Color::srgb(0xffffff).alpha(0.94)
                } else {
                    white().alpha(0.17)
                })
                .border(
                    tokens::HAIRLINE,
                    if theme.light {
                        theme.fg.alpha(0.06)
                    } else {
                        white().alpha(0.20)
                    },
                )
                .shadow(
                    1.5,
                    6.,
                    Color::BLACK.alpha(if theme.light { 0.09 } else { 0.26 }),
                );
        } else {
            chip = chip.hover(theme.fg.alpha(if theme.light { 0.05 } else { 0.08 }));
        }
        presets = presets.child(chip);
    }

    let toggle_label = if expanded { "自定义 ▴" } else { "自定义 ▾" };
    let mut toggle_btn = el()
        .key("glass-tuning-toggle")
        .role("button")
        .label("展开或收起液态玻璃自定义调参")
        .focusable(true)
        .focus_ring(1.5, 1., accent)
        .px(10.)
        .h(chip_h)
        .center()
        .radius(chip_r)
        .continuous_corners()
        .cursor(Cursor::Pointer)
        .press_scale(0.96)
        .on_press(|s: &mut Player, tx: &mut Tx| {
            if s.settings_ui.toggle_glass_tuning() {
                tx.scroll_into_view("glass-tuning-sliders");
            }
            tx.animated();
        })
        .child(styled_text(toggle_label, theme.ty_caption()).color(if is_custom {
            if theme.light { theme.fg } else { white() }
        } else if expanded {
            accent
        } else {
            theme.fg.alpha(0.72)
        }));
    if is_custom {
        toggle_btn = toggle_btn
            .fill(if theme.light {
                Color::srgb(0xffffff).alpha(0.94)
            } else {
                white().alpha(0.17)
            })
            .border(
                tokens::HAIRLINE,
                if theme.light {
                    theme.fg.alpha(0.06)
                } else {
                    white().alpha(0.20)
                },
            );
    } else if expanded {
        toggle_btn = toggle_btn.fill(accent.alpha(if theme.light { 0.12 } else { 0.18 }));
    } else {
        toggle_btn = toggle_btn.hover(theme.fg.alpha(if theme.light { 0.05 } else { 0.08 }));
    }
    presets = presets.child(toggle_btn);

    let mut header_controls = row().gap(5.).center_y().child(presets);
    if !tuning.is_default() {
        header_controls = header_controls.child(
            el().key("glass-tuning-reset")
                .role("button")
                .label("恢复默认液态玻璃参数")
                .focusable(true)
                .focus_ring(1.5, 1., accent)
                .px(8.)
                .h(chip_h)
                .center()
                .radius(chip_r)
                .continuous_corners()
                .cursor(Cursor::Pointer)
                .fill(accent.alpha(if theme.light { 0.11 } else { 0.16 }))
                .hover(accent.alpha(if theme.light { 0.17 } else { 0.24 }))
                .press_scale(0.96)
                .on_press(|s: &mut Player, tx: &mut Tx| {
                    let next = Settings {
                        glass_tuning: LiquidGlassTuning::STANDARD,
                        ..s.settings
                    };
                    s.apply_settings(next, tx);
                    tx.animated();
                })
                .child(styled_text("重置", theme.ty_caption()).color(accent)),
        );
    }

    let header = if inner_w >= 340. {
        row()
            .w(inner_w)
            .min_h(chip_h + 2.)
            .center_y()
            .justify_between()
            .child(styled_text("玻璃质感", theme.ty_sub()).color(theme.fg.alpha(0.60)))
            .child(header_controls)
    } else {
        col()
            .w(inner_w)
            .gap(6.)
            .child(styled_text("玻璃质感", theme.ty_sub()).color(theme.fg.alpha(0.60)))
            .child(header_controls)
    };

    let mut rows = col()
        .key("glass-tuning-panel")
        .w(width)
        .px(16.)
        .py(9.)
        .gap(if expanded { 7. } else { 0. })
        .child(header);

    if !expanded {
        return rows;
    }

    let two_col = inner_w >= 440.;
    let col_gap = 18.0_f32;
    let item_w = if two_col {
        ((inner_w - col_gap) * 0.5).floor()
    } else {
        inner_w
    };
    let label_w = (58. * ls.clamp(0.95, 1.12)).round();
    let val_w = (38. * ls.clamp(0.95, 1.12)).round();
    let row_h = (25. * ls.clamp(0.95, 1.1)).round();
    let span = (item_w - label_w - val_w - 16.).max(60.);
    let thumb_w = 18.0_f32;
    let travel = (span - thumb_w).max(1.);

    type FieldSetter = fn(&mut LiquidGlassTuning, u8);
    let specs: [(&'static str, &'static str, u8, u8, u8, FieldSetter); 6] = [
        ("glass-slider-blur", "磨砂柔化", tuning.blur, 0, 200, |t, v| t.blur = v),
        (
            "glass-slider-refraction",
            "边缘折射",
            tuning.refraction,
            0,
            200,
            |t, v| t.refraction = v,
        ),
        (
            "glass-slider-dispersion",
            "棱镜色散",
            tuning.dispersion,
            0,
            200,
            |t, v| t.dispersion = v,
        ),
        ("glass-slider-rim", "边缘高光", tuning.rim, 0, 200, |t, v| t.rim = v),
        ("glass-slider-tint", "暗底浓度", tuning.tint, 30, 160, |t, v| t.tint = v),
        ("glass-slider-flow", "音乐流光", tuning.flow, 0, 200, |t, v| t.flow = v),
    ];

    let build_slider = |(key, label, value, min_v, max_v, setter): (
        &'static str,
        &'static str,
        u8,
        u8,
        u8,
        FieldSetter,
    )| {
        let range = f32::from(max_v - min_v).max(1.0);
        let frac = (f32::from(value.clamp(min_v, max_v) - min_v) / range).clamp(0., 1.);
        let def_frac = (f32::from(100u8.saturating_sub(min_v)) / range).clamp(0., 1.);
        let x = travel * frac;
        let def_x = thumb_w * 0.5 + travel * def_frac;
        let mid_y = row_h * 0.5;
        let track = el()
            .key(key)
            .size(span, row_h)
            .role("slider")
            .label(label)
            .cursor(Cursor::Pointer)
            .child(
                el().size(span, 4.)
                    .absolute(0., mid_y - 2.)
                    .radius(2.)
                    .fill(theme.fg.alpha(0.13)),
            )
            .child(
                el().size(1.5, 8.)
                    .absolute(def_x - 0.75, mid_y - 4.)
                    .radius(0.75)
                    .fill(theme.fg.alpha(0.26)),
            )
            .child(
                el().size(x + thumb_w * 0.5, 4.)
                    .absolute(0., mid_y - 2.)
                    .radius(2.)
                    .fill(accent),
            )
            .child(glass_slider_thumb(x, mid_y, accent, theme))
            .on_drag(move |s: &mut Player, d: &mut Drag, tx| {
                if matches!(d.phase, Phase::Down) {
                    d.data = f32::from(value);
                }
                let next_v = if d.cancelled() {
                    (d.data.round() as u8).clamp(min_v, max_v)
                } else {
                    let ratio = ((d.x - thumb_w * 0.5) / travel).clamp(0., 1.);
                    (f32::from(min_v) + ratio * range).round() as u8
                };
                setter(&mut s.settings.glass_tuning, next_v.clamp(min_v, max_v));
                if matches!(d.phase, Phase::Up) {
                    s.apply_settings(s.settings, tx);
                } else {
                    s.sync_audio_overlay();
                }
                tx.instant();
            });

        row()
            .size(item_w, row_h)
            .center_y()
            .gap(8.)
            .child(
                row()
                    .w(label_w)
                    .h(row_h)
                    .center_y()
                    .child(
                        styled_text(label, theme.ty_caption())
                            .color(theme.fg.alpha(0.78))
                            .max_w(label_w),
                    ),
            )
            .child(track)
            .child(
                row()
                    .w(val_w)
                    .h(row_h)
                    .justify_end()
                    .center_y()
                    .child(
                        styled_text(format!("{value}%"), theme.ty_caption_num())
                            .color(theme.fg.alpha(if value == 100 { 0.60 } else { 0.94 }))
                            .align(Align::End),
                    ),
            )
    };

    let mut sliders = col().key("glass-tuning-sliders").w(inner_w).gap(4.);
    if two_col {
        for pair in specs.chunks_exact(2) {
            sliders = sliders.child(
                row()
                    .w(inner_w)
                    .gap(col_gap)
                    .center_y()
                    .child(build_slider(pair[0]))
                    .child(build_slider(pair[1])),
            );
        }
    } else {
        for spec in specs {
            sliders = sliders.child(build_slider(spec));
        }
    }
    rows = rows.child(sliders);
    rows
}

pub(super) fn about_info_card(width: f32, rows: &[(&str, String)], theme: Theme) -> El {
    let ls = theme.layout_scale();
    let row_h = (40. * ls).round();
    let label_w = (128. * ls.clamp(0.95, 1.15))
        .round()
        .min((width * 0.36).max(96.));
    let val_w = (width - 32. - label_w - 14.).max(96.);
    let mut card = setting_group(width);
    for (idx, (name, value)) in rows.iter().enumerate() {
        let r = row()
            .w(width)
            .min_h(row_h)
            .px(16.)
            .py(9.)
            .gap(14.)
            .center_y()
            .justify_between()
            .child(
                styled_text(*name, theme.ty_body_regular())
                    .color(theme.fg.alpha(0.86))
                    .max_w(label_w),
            )
            .child(
                styled_text(value.clone(), theme.ty_sub().features("'tnum' 1"))
                    .color(theme.fg.alpha(0.58))
                    .max_w(val_w)
                    .align(Align::End)
                    .truncate_middle(),
            );
        if idx > 0 {
            card = card.child(hairline(width, theme));
        }
        card = card.child(r);
    }
    card
}

pub(super) fn shortcut_card(width: f32, items: &[(&str, String)], theme: Theme) -> El {
    let ls = theme.layout_scale();
    let row_h = (40. * ls).round();
    let key_h = (24. * ls).round();
    let mut card = setting_group(width);
    for (idx, (name, key)) in items.iter().enumerate() {
        let r = row()
            .w(width)
            .h(row_h)
            .px(16.)
            .center_y()
            .justify_between()
            .child(styled_text(*name, theme.ty_body_regular()).color(theme.fg.alpha(0.88)))
            .child(
                el().px(9.)
                    .h(key_h)
                    .min_w(32.)
                    .center()
                    .radius(tokens::RADIUS_XS)
                    .continuous_corners()
                    .border(
                        tokens::HAIRLINE,
                        theme.fg.alpha(if theme.light { 0.11 } else { 0.14 }),
                    )
                    .fill(theme.fg.alpha(if theme.light { 0.045 } else { 0.075 }))
                    .child(
                        styled_text(key.clone(), theme.ty_caption_num())
                            .color(theme.fg.alpha(0.86)),
                    ),
            );
        if idx > 0 {
            card = card.child(hairline(width, theme));
        }
        card = card.child(r);
    }
    card
}
