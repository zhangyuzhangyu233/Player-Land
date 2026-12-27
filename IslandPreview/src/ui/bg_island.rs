//! Persistent Liquid Glass mini player island docked at the bottom of Home and drawers
//! whenever audio or video continues playing in the background.
//!
//! Mirrors the Desktop Music Island's signature 2-state morph:
//! - The resting capsule shows the title and elapsed time. Click it to return to playback.
//! - Hover-Expanded Card (`58pt` tall): smoothly springs open on pointer hover to reveal full
//!   transport controls (Prev / Play-Pause / Next / Stop) and click-to-return stage preview.

use super::*;
use crate::covers::CoverKey;
use rune::{Edge, LineCap, Shape, Spring, canvas};

/// Vertical bottom clearance reserved by Home drawers & search results while background playback
/// is active so scrolled rows never sit behind the floating island.
pub(super) const RESERVE_H: f32 = 82.;

const REST_H: f32 = transport::PILL_HEIGHT;

fn arc_pts(cx: f32, cy: f32, r: f32, start_deg: f32, end_deg: f32, steps: usize) -> Vec<[f32; 2]> {
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let rad = (start_deg + (end_deg - start_deg) * (i as f32 / steps as f32)).to_radians();
        pts.push([cx + r * rad.cos(), cy + r * rad.sin()]);
    }
    pts
}

/// Matte LP vinyl disc shown when an audio track has no embedded album cover art.
fn vinyl_disc(size: f32, accent: Color, motion: Option<Curve>) -> El {
    let mid = size * 0.5;
    let ring = |r: f32| [mid - r, mid - r, r * 2., r * 2.];
    let sheen_a = arc_pts(mid, mid, mid * 0.78, -56., -16., 10);
    let sheen_b = arc_pts(mid, mid, mid * 0.78, 124., 164., 10);
    let grooves = Shape::new()
        .view_box(size, size)
        .rounded_rect(ring(mid), mid, Color::srgb(0x141519))
        .rounded_rect(ring(mid * 0.85), mid * 0.85, white().alpha(0.04))
        .rounded_rect(ring(mid * 0.64), mid * 0.64, Color::srgb(0x141519))
        .rounded_rect(ring(mid * 0.44), mid * 0.44, accent.alpha(0.92))
        .stroke_with(sheen_a, false, 1.3, LineCap::Round, white().alpha(0.16))
        .stroke_with(sheen_b, false, 1.3, LineCap::Round, white().alpha(0.12))
        .rounded_rect(ring(mid * 0.15), mid * 0.15, Color::srgb(0x141519))
        .rounded_rect(ring(mid * 0.06), mid * 0.06, white().alpha(0.35));
    let mut c = canvas(grooves).size(size, size);
    let mut wrap = el().size(size, size).radius(mid).clip_rounded(mid);
    if let Some(curve) = motion {
        c = c.frame_motion(curve);
        wrap = wrap.frame_motion(curve);
    }
    wrap.child(c)
}

fn thumbnail(s: &Player, expanded: bool, compact: bool, motion: Option<Curve>, theme: Theme) -> El {
    let audio = s.is_audio_media();
    if !audio {
        let (tw, th) = if expanded {
            if compact { (44., 28.) } else { (52., 34.) }
        } else if compact {
            (36., 22.)
        } else {
            (44., 26.)
        };
        let mut vid = el()
            .key("bg-island-video-thumb")
            .size(tw, th)
            .radius(7.)
            .clip_rounded(7.)
            .fill(Color::srgb(0x0b0d12))
            .border(1., white().alpha(0.16))
            .child(
                el().size(tw, th)
                    .native_surface(&s.surface, SurfaceFit::Fill),
            );
        if let Some(curve) = motion {
            vid = vid.frame_motion(curve);
        }
        return vid;
    }
    let sz = if expanded {
        if compact { 32. } else { 38. }
    } else if compact {
        26.
    } else {
        30.
    };
    let art = s.media.file.as_deref().and_then(|file| {
        s.covers
            .get(&CoverKey::artwork(file))
            .or_else(|| s.covers.get(&CoverKey::new(&s.library, file)))
    });
    if let Some(pixels) = art {
        let r = if expanded { 9. } else { 7. };
        let mut img = el()
            .key("bg-island-album-art")
            .size(sz, sz)
            .radius(r)
            .continuous_corners()
            .clip_rounded(r)
            .border(1., white().alpha(0.18))
            .pixels_fit(pixels, SurfaceFit::Fill);
        if let Some(curve) = motion {
            img = img.frame_motion(curve);
        }
        img
    } else {
        vinyl_disc(sz, theme.accent, motion).key("bg-island-vinyl")
    }
}

pub(super) fn view(s: &Player, w: f32, h: f32, theme: Theme) -> El {
    let compact = h < 380. || w < 520.;
    let ultra_narrow = w < 420.;
    let ct = theme.compact_scale();
    let ls = ct.layout_scale();
    let audio = s.is_audio_media();
    let playing = s.media.playing();
    let expanded = s.island.bg_island_hovered;

    let (title, artist) = if audio {
        s.audio_title_artist()
    } else {
        (s.name(), None)
    };
    let active_lyric = if audio {
        s.lyrics
            .current
            .as_ref()
            .and_then(|l| l.active_at(s.media.time))
            .map(|(idx, line)| (idx, line.text.trim().to_owned()))
            .filter(|(_, t)| !t.is_empty())
    } else {
        None
    };

    let ratio = if s.media.duration > 0. {
        (s.media.time / s.media.duration).clamp(0., 1.) as f32
    } else {
        0.
    };

    // Resting pill metrics — matches the playback page's collapsed dock pill pixel-for-pixel!
    // Audio: `[ ▶  Title · Artist    00:56 ]` (`PILL_HEIGHT = 40pt`, `GlassMode::AudioDock`).
    // Video: `[ [Live Video Thumb]  Filename    00:56 ]` (`PILL_HEIGHT = 40pt`, `GlassMode::Clear`).
    let rest_h = REST_H;
    let title_style = ct.ty_body();
    let artist_style = ct.ty_sub();
    let stamp = ct.ty_body_num();
    let elapsed = clock(s.media.time);
    let time_w = rune::text::advance(&elapsed, stamp).ceil() + 2.;
    let rest_limit = if audio {
        (w * 0.72).floor().clamp(180., 380.)
    } else {
        (w - 36.).clamp(180., 420.)
    }
    .min((w - 20.).max(176.));

    let (rest_w, rest_reserved) = if audio {
        const PAD: f32 = 16.;
        const STATUS_W: f32 = 13.;
        const STATUS_GAP: f32 = 8.;
        let gap: f32 = 26.;
        let reserved = 2. * PAD + STATUS_W + STATUS_GAP + gap + time_w;
        let title_full = rune::text::advance(&title, title_style).ceil() + 1.;
        let natural = if let Some(ref a) = artist {
            let artist_txt = format!("·  {a}");
            title_full + 6. + rune::text::advance(&artist_txt, artist_style).ceil() + 1.
        } else {
            title_full
        };
        ((natural + reserved + 1.).min(rest_limit).max(168.).floor(), reserved)
    } else {
        const PAD_L: f32 = 7.;
        const PAD_R: f32 = 16.;
        let thumb_w: f32 = if compact { 36. } else { 44. };
        let reserved = PAD_L + thumb_w + 10. + 22. + time_w + PAD_R;
        let title_full = rune::text::advance(&title, title_style).ceil() + 1.;
        ((title_full + reserved + 1.).min(rest_limit).max(184.).floor(), reserved)
    };

    // Expanded hover card metrics.
    let exp_h = if compact {
        (50. * ls.clamp(0.94, 1.06)).round()
    } else {
        (58. * ls.clamp(0.95, 1.10)).round()
    };
    let exp_w = (w - 28.)
        .clamp(304., 540.)
        .max(s.island.bg_island_hover_w)
        .min((w - 16.).max(260.))
        .floor();

    let drop_intent = s.island.audio_drop_intent.filter(|_| audio);
    let (bar_w, bar_h) = if expanded {
        (exp_w, exp_h)
    } else if drop_intent.is_some() {
        ((rest_w + 12.).max(224.).min(exp_w), rest_h + 6.)
    } else {
        (rest_w, rest_h)
    };
    // Constant 26pt radius smoothly becomes an exact semicircle at 42pt height (`min(26, 21) = 21`)
    // and keeps `glisse_glass.wgsl` corner geometry continuous across every morph frame.
    let bar_r = 26.0_f32;
    let bar_x = ((w - bar_w) * 0.5).floor();
    let bar_y = (h - bar_h - if compact { 10. } else { 14. }).max(54.).floor();

    let morph_spring = match (audio, expanded) {
        (true, true) => music_island::EXPAND,
        (true, false) => music_island::COLLAPSE,
        (false, true) => Spring::new(0.34, 0.14),
        (false, false) => Spring::new(0.30, 0.08),
    };
    let morph_motion = theme.motion.then_some(Curve::Spring(morph_spring));

    let inner_body = if let Some(intent) = drop_intent {
        music_island::drop_hint(intent, bar_w, bar_h, theme)
    } else if expanded {
        let time_str = if s.media.duration > 0. {
            format!("{} / {}", clock(s.media.time), clock(s.media.duration))
        } else if playing {
            "正在播放".into()
        } else {
            "已暂停".into()
        };
        let subtitle_fallback = match &artist {
            Some(a) if !a.is_empty() => format!("{a}  ·  {time_str}"),
            _ => format!("后台播放  ·  {time_str}"),
        };

        let btn_sz = if compact { 30. } else { 34. };
        let btn_gap = if compact { 2. } else { 4. };
        let show_prev_next = !ultra_narrow;
        let can_prev = s.queue.can_prev(s.settings.play_order) || s.media.time > 3.;
        let can_next = s.queue.can_next(s.settings.play_order);

        let mut slot_xs: Vec<f32> = Vec::with_capacity(4);
        let mut cursor = 0.0_f32;
        let mut prev_slot = None;
        if show_prev_next {
            prev_slot = Some((slot_xs.len(), cursor));
            slot_xs.push(cursor);
            cursor += btn_sz + btn_gap;
        }
        let play_slot = (slot_xs.len(), cursor);
        slot_xs.push(cursor);
        cursor += btn_sz + btn_gap;
        let mut next_slot = None;
        if show_prev_next {
            next_slot = Some((slot_xs.len(), cursor));
            slot_xs.push(cursor);
            cursor += btn_sz + btn_gap;
        }
        let div_x = cursor + 3.;
        cursor += 10.;
        let mut mini_slot = None;
        if !ultra_narrow {
            mini_slot = Some((slot_xs.len(), cursor));
            slot_xs.push(cursor);
            cursor += btn_sz + btn_gap;
        }
        let close_slot = (slot_xs.len(), cursor);
        slot_xs.push(cursor);
        let controls_w = cursor + btn_sz;

        let pad_l = if compact { 10. } else { 12. };
        let pad_r = if compact { 10. } else { 12. };
        let thumb_w = if audio {
            if compact { 32. } else { 38. }
        } else if compact {
            44.
        } else {
            52.
        };
        let open_w = (exp_w - pad_l - pad_r - controls_w - 8.).max(110.);
        let text_w = (open_w - thumb_w - 10.).max(60.);

        let sub_el = if let Some((l_idx, l_text)) = active_lyric {
            let mut line = styled_text(l_text, ct.ty_caption())
                .key(format!("bg-lyric-{l_idx}"))
                .color(theme.accent.mix(white(), 0.35))
                .max_w(text_w)
                .truncate_fade();
            if theme.motion {
                line = line
                    .transition(
                        Transition::roll(Edge::Bottom)
                            .combined(Transition::scale(0.95))
                            .combined(Transition::opacity()),
                    )
                    .transition_motion(
                        Curve::Spring(Spring::new(0.28, 0.05)),
                        Curve::tween(0.12, Easing::EASE_OUT),
                    );
            }
            el().size(text_w, ct.line_px(16.))
                .clip_rounded(0.)
                .center_y()
                .child(line)
        } else {
            styled_text(subtitle_fallback, ct.ty_caption_num())
                .color(white().alpha(0.68))
                .max_w(text_w)
                .truncate_fade()
        };

        let open_area = row()
            .key("bg-island-open")
            .role("button")
            .label(format!("返回正在播放 · {title}"))
            .help("点击回到完整播放页面")
            .focusable(true)
            .focus_ring(1.5, 0., theme.accent)
            .size(open_w, exp_h - 10.)
            .px(4.)
            .gap(10.)
            .center_y()
            .radius((exp_h - 10.) * 0.5)
            .cursor(Cursor::Pointer)
            .hover(white().alpha(0.08))
            .press(white().alpha(0.14))
            .press_scale(0.985)
            .on_press(Player::resume_stage)
            .child(thumbnail(s, true, compact, morph_motion, theme))
            .child(
                col()
                    .w(text_w)
                    .gap(1.)
                    .child(
                        styled_text(title, ct.ty_sub_strong())
                            .color(white())
                            .max_w(text_w)
                            .truncate_fade(),
                    )
                    .child(sub_el),
            );

        let mut controls = el()
            .key("bg-island-controls")
            .size(controls_w, btn_sz)
            .on_hover_change(|s: &mut Player, over, tx| {
                if !over {
                    s.hover.leave_group(HoverGroup::BgIsland, tx);
                }
            });
        if let Some(h_idx) = s.hover.index(HoverGroup::BgIsland)
            && let Some(&hx) = slot_xs.get(h_idx)
            && h_idx != play_slot.0
        {
            controls = controls.child(sliding_plate(
                "bg-island-hover",
                [hx, 0., btn_sz, btn_sz],
                btn_sz * 0.5,
                white().alpha(0.13),
                theme,
            ));
        }

        let ctrl_btn = |key: &'static str,
                        tip: &str,
                        slot_idx: usize,
                        x: f32,
                        glyph: El,
                        on_click: fn(&mut Player, &mut Tx)| {
            el().key(key)
                .role("button")
                .label(tip)
                .help(tip)
                .focusable(true)
                .focus_ring(1.5, 1., theme.accent)
                .absolute(x, 0.)
                .size(btn_sz, btn_sz)
                .radius(btn_sz * 0.5)
                .center()
                .cursor(Cursor::Pointer)
                .hover(Color::TRANSPARENT)
                .press(white().alpha(0.18))
                .press_scale(0.92)
                .on_hover_change(move |s: &mut Player, over, tx| {
                    if over {
                        s.hover.enter(HoverGroup::BgIsland, slot_idx, tx);
                    }
                })
                .on_press(on_click)
                .child(glyph)
        };

        if let Some((slot_idx, x)) = prev_slot {
            controls = controls.child(ctrl_btn(
                "bg-island-prev",
                "上一项",
                slot_idx,
                x,
                motion_icons::track_icon(
                    false,
                    s.island.track_impulse,
                    white().alpha(if can_prev { 0.90 } else { 0.36 }),
                    16.,
                    theme,
                ),
                Player::prev_video,
            ));
        }

        let play_luma =
            0.2126 * theme.accent.r + 0.7152 * theme.accent.g + 0.0722 * theme.accent.b;
        let on_accent = if play_luma > 0.42 {
            ink()
        } else {
            Color::WHITE
        };
        controls = controls.child(
            el().key("bg-island-play")
                .role("button")
                .label(if playing { "暂停" } else { "播放" })
                .help(if playing { "暂停" } else { "播放" })
                .focusable(true)
                .focus_ring(1.5, 1., theme.accent)
                .absolute(play_slot.1, 0.)
                .size(btn_sz, btn_sz)
                .radius(btn_sz * 0.5)
                .center()
                .cursor(Cursor::Pointer)
                .fill(theme.accent)
                .hover_fill(theme.accent.mix(white(), 0.12))
                .press_fill(theme.accent.mix(ink(), 0.16))
                .press_scale(0.92)
                .on_hover_change(move |s: &mut Player, over, tx| {
                    if over {
                        s.hover.enter(HoverGroup::BgIsland, play_slot.0, tx);
                    }
                })
                .on_press(Player::toggle)
                .child(motion_icons::playback_icon(playing, on_accent, 15.5, theme)),
        );

        if let Some((slot_idx, x)) = next_slot {
            controls = controls.child(ctrl_btn(
                "bg-island-next",
                "下一项",
                slot_idx,
                x,
                motion_icons::track_icon(
                    true,
                    s.island.track_impulse,
                    white().alpha(if can_next { 0.90 } else { 0.36 }),
                    16.,
                    theme,
                ),
                Player::next_video,
            ));
        }

        controls = controls.child(
            el().absolute(div_x, (btn_sz - 16.) * 0.5)
                .size(1., 16.)
                .fill(white().alpha(0.18)),
        );
        if let Some((slot_idx, x)) = mini_slot {
            controls = controls.child(ctrl_btn(
                "bg-island-mini",
                if audio {
                    "最小化到灵动音乐岛  P"
                } else {
                    "最小化到画中画  P"
                },
                slot_idx,
                x,
                icon(if audio { &MARK } else { &PIP }, 15.5).color(white().alpha(0.84)),
                Player::toggle_mini,
            ));
        }
        controls = controls.child(ctrl_btn(
            "bg-island-close",
            "停止并关闭后台播放",
            close_slot.0,
            close_slot.1,
            icon(&CLOSE, 13.).color(white().alpha(0.76)),
            Player::stop_background,
        ));

        let track_inset = bar_r.min(26.);
        let track_w = (exp_w - track_inset * 2.).max(40.);
        let progress_bar = el()
            .key("bg-island-progress")
            .absolute(track_inset, exp_h - 3.5)
            .size(track_w, 2.2)
            .radius(1.1)
            .fill(white().alpha(0.14))
            .child(
                el().size(track_w * ratio, 2.2)
                    .radius(1.1)
                    .fill(theme.accent),
            );

        let mut body = el()
            .key("bg-island-expanded-body")
            .size(exp_w, exp_h)
            .child(
                row()
                    .absolute(0., 0.)
                    .size(exp_w, exp_h)
                    .pl(pad_l)
                    .pr(pad_r)
                    .center_y()
                    .justify_between()
                    .child(open_area)
                    .child(controls),
            )
            .child(progress_bar);
        if theme.motion {
            body = body
                .transition(Transition::opacity())
                .transition_motion(Curve::tween(0.14, Easing::ENTER), Curve::linear(0.05));
        }
        body
    } else {
        // Collapsed / Resting Pill State — identical in style, typography, and layout to the
        // playback page's collapsed dock pill (`transport::capsule`), keeping live video preview
        // on the left for video playback!
        let avail = (rest_w - rest_reserved).max(32.);
        let title_node = if audio {
            if let Some(ref a) = artist {
                let artist_txt = format!("·  {a}");
                let title_full = rune::text::advance(&title, title_style).ceil() + 1.;
                let artist_full = rune::text::advance(&artist_txt, artist_style).ceil() + 1.;
                let natural = title_full + 6. + artist_full;
                if natural <= avail + 1. {
                    row()
                        .gap(6.)
                        .center_y()
                        .child(text(title.clone()).key("bg-mini-name").font(title_style).color(white()))
                        .child(
                            text(artist_txt)
                                .key("bg-mini-artist")
                                .font(artist_style)
                                .color(white().alpha(0.64)),
                        )
                } else {
                    let inner = (avail - 6.).max(28.);
                    let (tw, aw) =
                        transport::split_title_artist_width(title_full, artist_full, inner, 28.);
                    let mut title_el = text(title.clone())
                        .key("bg-mini-name")
                        .font(title_style)
                        .color(white());
                    if title_full > tw + 0.5 {
                        title_el = title_el.max_w(tw).truncate_fade();
                    }
                    let mut artist_el = text(artist_txt)
                        .key("bg-mini-artist")
                        .font(artist_style)
                        .color(white().alpha(0.64));
                    if artist_full > aw + 0.5 {
                        artist_el = artist_el.max_w(aw).truncate_fade();
                    }
                    row()
                        .gap(6.)
                        .center_y()
                        .child(title_el)
                        .child(artist_el)
                }
            } else {
                text(title.clone())
                    .key("bg-mini-name")
                    .font(title_style)
                    .color(white())
                    .max_w(avail)
                    .truncate_fade()
            }
        } else {
            text(title.clone())
                .key("bg-mini-name")
                .font(title_style)
                .color(white())
                .max_w(avail)
                .truncate_middle()
        };

        let left_group = if audio {
            const STATUS_W: f32 = 13.;
            let status_color = if playing {
                theme.accent
            } else {
                white().alpha(0.76)
            };
            let status_icon = el()
                .key("bg-mini-status")
                .size(STATUS_W, STATUS_W)
                .center()
                .child(motion_icons::playback_icon(
                    !playing,
                    status_color,
                    STATUS_W,
                    theme,
                ));
            row()
                .gap(8.)
                .center_y()
                .child(status_icon)
                .child(title_node)
        } else {
            row()
                .gap(10.)
                .center_y()
                .child(thumbnail(s, false, compact, morph_motion, theme))
                .child(title_node)
        };

        let mut pill_row = row()
            .key("bg-island-resting")
            .role("button")
            .label(format!("返回正在播放 · {title}"))
            .help("悬停展开控制，点击回到完整播放页")
            .focusable(true)
            .focus_ring(1.5, 0., theme.accent)
            .size(rest_w, rest_h)
            .pl(if audio { 16. } else { 7. })
            .pr(16.)
            .center_y()
            .justify_between()
            .cursor(Cursor::Pointer)
            .on_press(Player::resume_stage)
            .child(left_group)
            .child(
                text(elapsed)
                    .key("bg-mini-time")
                    .font(stamp)
                    .color(white().alpha(0.88)),
            );
        if theme.motion {
            pill_row = pill_row
                .transition(Transition::opacity())
                .transition_motion(Curve::tween(0.14, Easing::ENTER), Curve::linear(0.05));
        }
        pill_row
    };

    let glass_mode = if audio {
        transport::GlassMode::AudioDock
    } else if !expanded {
        transport::GlassMode::Clear
    } else {
        transport::GlassMode::Island
    };

    let mut clipped = el()
        .key("bg-island-clip")
        .absolute(0., 0.)
        .size(bar_w, bar_h)
        .radius(bar_r)
        .clip_rounded(bar_r)
        .child(inner_body);
    if let Some(curve) = morph_motion {
        clipped = clipped.frame_motion(curve);
    }

    let mut island = transport::glass_surface(el(), theme)
        .key("bg-player-island")
        .role("region")
        .label("后台播放岛")
        .absolute(bar_x, bar_y)
        .size(bar_w, bar_h)
        .radius(bar_r)
        .on_hover_change(move |s: &mut Player, over, tx| {
            s.hover_bg_island(over, rest_w, tx);
        })
        .on_wheel(Player::bg_wheel)
        .child(
            transport::liquid_glass_layer(
                bar_w,
                bar_h,
                bar_r,
                glass_mode,
                morph_motion,
                theme,
                audio.then_some(s.music_light),
            )
            .key("bg-island-glass"),
        )
        .child(clipped);
    if let Some(curve) = morph_motion {
        island = island.frame_motion(curve);
    }
    if audio {
        island = music_island::player_drop_target(island);
        island = transport::island_entrance(island, 0.92, 22., theme);
    } else if theme.motion {
        island = island
            .transition(
                Transition::offset(0., 22.)
                    .combined(Transition::scale(0.92))
                    .combined(Transition::opacity()),
            )
            .transition_motion(
                Curve::Spring(Spring::new(0.36, 0.18)),
                Curve::tween(0.16, Easing::EASE_IN_OUT),
            );
    }

    el().key("bg-island-host")
        .transition(Transition::none())
        .absolute(0., 0.)
        .size(w, h)
        .child(island)
}
