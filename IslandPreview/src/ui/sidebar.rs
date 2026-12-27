//! Floating Apple macOS 26 Tahoe Liquid Glass left playlist & chapter sidebar for playback.
//!
//! Features:
//! - Two distinct open/close animation logics:
//!   - [`SidebarMode::Pinned`] (click top-left button or hotkey `C`): crisp floating panel
//!     spring pop-in (`offset(-36, 0) + scale(0.955) + opacity`, `Spring(0.32, 0.16)`).
//!   - [`SidebarMode::EdgePeek`] (mouse left-edge hover): magnetic, critically-damped horizontal
//!     drawer glide (`offset(-24, 0) + opacity`, `Spring(0.46, 0.0)`, zero bounce) with a 0.26s
//!     grace auto-collapse timer when the cursor leaves.
//! - Built-in compact search/filter input with `.animate_edit_layout()` (supports Chinese IME
//!   and clipboard paste animations seamlessly).
//! - Unfolding Search-Everything-style Liquid Glass source switcher dropdown (`ModalSheet`,
//!   top-anchored `origin(0.5, 0.0)` spring unfold) replacing the old secondary full-screen modal.
//! - Rich rows with cached video/audio thumbnails, live playing highlight, and optional
//!   `列表 | 章节` segmented switcher when the active media has chapter markers.

use super::*;
use crate::covers::CoverKey;
use crate::library::{self, HomeSource};
use rune::{Icon, Spring, TextEdit, text_input};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SidebarMode {
    #[default]
    Closed,
    Pinned,
    EdgePeek,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SidebarTab {
    #[default]
    Playlist,
    Chapters,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SidebarSource {
    #[default]
    Queue,
    Recent,
    Playlist(usize),
}

#[derive(Default)]
pub(crate) struct SidebarState {
    pub(crate) mode: SidebarMode,
    pub(crate) tab: SidebarTab,
    pub(crate) source: SidebarSource,
    pub(crate) search: TextEdit,
    pub(crate) switcher_open: bool,
    pub(crate) hovered: bool,
    pub(crate) close_at: Option<f64>,
}

impl SidebarState {
    pub(crate) fn is_open(&self) -> bool {
        self.mode != SidebarMode::Closed
    }

    pub(crate) fn is_peek(&self) -> bool {
        self.mode == SidebarMode::EdgePeek
    }

    pub(crate) fn open_pinned(&mut self) {
        self.mode = SidebarMode::Pinned;
        self.close_at = None;
    }

    pub(crate) fn open_edge_peek(&mut self) {
        self.mode = SidebarMode::EdgePeek;
        self.hovered = false;
        self.close_at = None;
    }

    pub(crate) fn promote_to_pinned(&mut self) {
        if self.mode == SidebarMode::EdgePeek {
            self.mode = SidebarMode::Pinned;
            self.close_at = None;
        }
    }

    pub(crate) fn close(&mut self) {
        self.mode = SidebarMode::Closed;
        self.switcher_open = false;
        self.search = TextEdit::default();
        self.hovered = false;
        self.close_at = None;
    }
}

/// Breakpoint below which the left sidebar adapts from side-by-side split view into a
/// full-width compact sheet so titles stay readable and never collide with the bottom dock
/// or lyrics on narrow/vertical windows (e.g. 420×600, 400×280).
pub(crate) const COMPACT_OVERLAY_MAX_W: f32 = 620.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SidebarPresentation {
    /// Narrow & very short window (`w < 620 && h < 380`, e.g. 400×280): full-width sheet below
    /// titlebar; bottom dock temporarily yields so multiple tracks remain visible.
    CompactFull,
    /// Narrow & tall window (`w < 620 && h >= 380`, e.g. 420×600): full-width sheet cleanly
    /// docked above the bottom playback dock over a soft blurred scrim — zero overlap!
    CompactAboveDock,
    /// Normal / wide window (`w >= 620`): full-height left column with right-side stage & dock
    /// yielding cleanly alongside.
    SideSplit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SidebarDensity {
    Compact,
    Standard,
    Spacious,
}

pub(super) fn presentation(w: f32, h: f32) -> SidebarPresentation {
    if w >= COMPACT_OVERLAY_MAX_W {
        SidebarPresentation::SideSplit
    } else if h < 380. {
        SidebarPresentation::CompactFull
    } else {
        SidebarPresentation::CompactAboveDock
    }
}

pub(super) fn is_compact_overlay(w: f32) -> bool {
    w < COMPACT_OVERLAY_MAX_W
}

pub(super) fn hides_dock(s: &Player, w: f32, h: f32) -> bool {
    s.sidebar_open() && presentation(w, h) == SidebarPresentation::CompactFull
}

fn density(w: f32, h: f32) -> SidebarDensity {
    if w >= 1180. && h >= 580. {
        SidebarDensity::Spacious
    } else if w < 720. || h < 420. {
        SidebarDensity::Compact
    } else {
        SidebarDensity::Standard
    }
}

pub(crate) fn layout_bounds(w: f32, h: f32, full: bool) -> (f32, f32, f32, f32) {
    match presentation(w, h) {
        SidebarPresentation::CompactFull => {
            let side_x = 10.0_f32;
            let top_y = if full { 10. } else { 50. };
            let bottom_pad = 10.0_f32;
            let panel_w = (w - side_x * 2.).max(180.).floor();
            let panel_h = (h - top_y - bottom_pad).max(120.).floor();
            (side_x, top_y, panel_w, panel_h)
        }
        SidebarPresentation::CompactAboveDock => {
            let side_x = 10.0_f32;
            let top_y = if full { 12. } else { 54. };
            let dock_y = transport::dock_top(w, h);
            let panel_w = (w - side_x * 2.).max(220.).floor();
            let panel_h = (dock_y - 10. - top_y).max(160.).floor();
            (side_x, top_y, panel_w, panel_h)
        }
        SidebarPresentation::SideSplit => {
            let spacious = w >= 1180. && h >= 580.;
            let side_x: f32 = if spacious {
                16.
            } else if w < 820. {
                12.
            } else {
                14.
            };
            let top_y: f32 = if full {
                if spacious { 16. } else { 14. }
            } else if spacious {
                56.
            } else {
                54.
            };
            let bottom_pad: f32 = if spacious {
                16.
            } else if w < 820. {
                12.
            } else {
                14.
            };
            let gap = if spacious { 14. } else { 12. };
            // Guarantee at least 360pt on the right for the bottom dock & music stage to sit
            // side-by-side cleanly with zero overlap at every SideSplit breakpoint (w >= 620).
            let max_for_stage = (w - side_x - gap - 360.).max(210.);
            let panel_w = if spacious {
                (w * 0.23).clamp(296., 364.)
            } else {
                (w * 0.26).clamp(216., 284.)
            }
            .min(max_for_stage)
            .floor();
            let panel_h = (h - top_y - bottom_pad).max(160.).floor();
            (side_x, top_y, panel_w, panel_h)
        }
    }
}

pub(crate) fn right_edge(w: f32) -> f32 {
    let (x, _, pw, _) = layout_bounds(w, 600., false);
    x + pw
}

/// Horizontal inset for right-side playback elements (bottom dock, file capsule, flyouts)
/// in SideSplit mode (`w >= 620`). Returns `0` in CompactOverlay modes where the sidebar
/// stacks cleanly above the bottom dock over a soft blurred scrim.
pub(super) fn right_stage_inset(s: &Player, w: f32, full: bool) -> f32 {
    if !s.sidebar_open() || is_compact_overlay(w) {
        return 0.;
    }
    let (x, _, pw, _) = layout_bounds(w, 600., full);
    let gap = if w >= 1180. { 14. } else { 12. };
    x + pw + gap
}

/// Horizontal inset returned to the Music Stage (Option A) so the vinyl disc and lyrics smoothly
/// shift rightward in SideSplit mode without overlapping the full-height sidebar.
pub(super) fn music_stage_inset(s: &Player, w: f32) -> f32 {
    if !s.sidebar_open() || is_compact_overlay(w) {
        return 0.;
    }
    right_stage_inset(s, w, false).min(w * 0.42)
}

/// Soft blurred scrim behind the full-width CompactOverlay sidebar on narrow windows (`w < 620`)
/// so underlying lyrics & vinyl soften into clean bokeh instead of clashing with sidebar rows.
pub(super) fn compact_scrim(w: f32, h: f32, theme: Theme) -> El {
    let mut scrim = el()
        .key("sidebar-compact-scrim")
        .absolute(0., 0.)
        .size(w, h)
        .backdrop_blur(if theme.glass { 12. } else { 0. })
        .fill(Color::BLACK.alpha(if theme.glass { 0.30 } else { 0.56 }))
        .on_press(Player::close_sidebar);
    if theme.motion {
        scrim = scrim
            .transition(Transition::opacity())
            .transition_motion(
                Curve::tween(0.18, Easing::EASE_OUT),
                Curve::tween(0.14, Easing::EASE_IN_OUT),
            );
    }
    scrim
}

fn matches_query(haystack: &str, query: &str) -> bool {
    let q = query.trim();
    if q.is_empty() {
        return true;
    }
    let lower = haystack.to_lowercase();
    q.split_whitespace()
        .all(|tok| lower.contains(&tok.to_lowercase()))
}

fn resolved_source(s: &Player) -> SidebarSource {
    match s.sidebar.source {
        SidebarSource::Queue if !s.queue.items.is_empty() => SidebarSource::Queue,
        SidebarSource::Queue if !s.library.recent.is_empty() => SidebarSource::Recent,
        SidebarSource::Queue if !s.library.playlists.is_empty() => SidebarSource::Playlist(0),
        SidebarSource::Playlist(idx) if idx < s.library.playlists.len() => {
            SidebarSource::Playlist(idx)
        }
        SidebarSource::Playlist(_) => {
            if !s.queue.items.is_empty() {
                SidebarSource::Queue
            } else {
                SidebarSource::Recent
            }
        }
        other => other,
    }
}

fn source_title(s: &Player, src: SidebarSource) -> String {
    match src {
        SidebarSource::Queue => s
            .queue
            .label
            .clone()
            .unwrap_or_else(|| "播放队列".into()),
        SidebarSource::Recent => "最近播放".into(),
        SidebarSource::Playlist(idx) => s
            .library
            .playlists
            .get(idx)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| "播放列表".into()),
    }
}

struct SidebarRowItem {
    key: String,
    title: String,
    subtitle: String,
    path: PathBuf,
    playing: bool,
    progress: Option<f32>,
    queue_index: Option<usize>,
    playlist_source: Option<usize>,
}

fn collect_rows(s: &Player, src: SidebarSource) -> Vec<SidebarRowItem> {
    let active_file = s.media.file.as_deref();
    let is_same = |p: &PathBuf| active_file.is_some_and(|cur| library::same_path(cur, p));
    match src {
        SidebarSource::Queue => s
            .queue
            .items
            .iter()
            .enumerate()
            .map(|(i, path)| {
                let title = library::file_label(path);
                let subtitle = if i == s.queue.index && s.media.duration > 0. {
                    format!("{} / {}", clock(s.media.time), clock(s.media.duration))
                } else {
                    let parent = library::parent_label(path);
                    if parent.is_empty() {
                        format!("第 {} 项", i + 1)
                    } else {
                        parent
                    }
                };
                SidebarRowItem {
                    key: format!("queue-{i}"),
                    title,
                    subtitle,
                    path: path.clone(),
                    playing: i == s.queue.index,
                    progress: (i == s.queue.index && s.media.duration > 0.)
                        .then(|| (s.media.time / s.media.duration).clamp(0., 1.) as f32),
                    queue_index: Some(i),
                    playlist_source: None,
                }
            })
            .collect(),
        SidebarSource::Recent => s
            .library
            .recent
            .iter()
            .enumerate()
            .map(|(i, item)| {
                let title = library::file_label(&item.path);
                let (subtitle, progress) = if item.duration > 0. {
                    (
                        format!("{} / {}", clock(item.time), clock(item.duration)),
                        Some((item.time / item.duration).clamp(0., 1.) as f32),
                    )
                } else {
                    (library::parent_label(&item.path), None)
                };
                SidebarRowItem {
                    key: format!("sidebar-recent-{i}"),
                    title,
                    subtitle,
                    path: item.path.clone(),
                    playing: is_same(&item.path),
                    progress,
                    queue_index: None,
                    playlist_source: None,
                }
            })
            .collect(),
        SidebarSource::Playlist(idx) => {
            let media = if s.library.source == HomeSource::Playlist(idx) {
                s.library.playlist_media.clone()
            } else if let Some(pl) = s.library.playlists.get(idx) {
                library::scan_playlist(pl)
            } else {
                Vec::new()
            };
            media
                .into_iter()
                .enumerate()
                .map(|(i, item)| {
                    let subtitle = if item.is_stream {
                        library::parent_label(&item.path)
                    } else {
                        library::format_size(item.size)
                    };
                    SidebarRowItem {
                        key: format!("playlist-item-{i}"),
                        title: item.name,
                        subtitle,
                        path: item.path.clone(),
                        playing: is_same(&item.path),
                        progress: None,
                        queue_index: None,
                        playlist_source: Some(idx),
                    }
                })
                .collect()
        }
    }
}

fn row_thumb(
    s: &Player,
    path: &PathBuf,
    playing: bool,
    progress: Option<f32>,
    dens: SidebarDensity,
    theme: Theme,
) -> (El, f32) {
    let audio = library::is_audio(path);
    let (tw, th, r) = match (dens, audio) {
        (SidebarDensity::Compact, true) => (28., 28., 8.),
        (SidebarDensity::Compact, false) => (36., 24., 6.),
        (SidebarDensity::Standard, true) => (34., 34., 9.),
        (SidebarDensity::Standard, false) => (44., 28., 7.),
        (SidebarDensity::Spacious, true) => (38., 38., 10.),
        (SidebarDensity::Spacious, false) => (50., 30., 8.),
    };
    let key = CoverKey::new(&s.library, path);
    let art = s.covers.get(&key);
    let mut box_el = el()
        .key(format!("sidebar-cover-{}-{:?}-{}", s.covers.revision, key.frame_ms, path.display()))
        .size(tw, th)
        .radius(r)
        .continuous_corners()
        .clip_rounded(r)
        .fill(white().alpha(0.08))
        .border(tokens::HAIRLINE, white().alpha(0.12));
    if let Some(pixels) = art {
        box_el = box_el.pixels_fit(pixels, SurfaceFit::Fill);
    } else {
        let glyph = if audio { &MUSIC } else { &FILM };
        let ic_sz = match dens {
            SidebarDensity::Compact => 12.,
            SidebarDensity::Standard => if audio { 14. } else { 13. },
            SidebarDensity::Spacious => 15.,
        };
        box_el = box_el.center().child(
            icon(glyph, ic_sz).color(if playing { theme.accent } else { white().alpha(0.56) }),
        );
    }
    if let Some(ratio) = progress.filter(|&p| p > 0.01) {
        box_el = box_el.child(
            el().absolute(0., th - 2.5)
                .size(tw, 2.5)
                .fill(Color::BLACK.alpha(0.45))
                .child(
                    el().size((tw * ratio).max(3.), 2.5)
                        .fill(theme.accent),
                ),
        );
    }
    if !library::is_stream_url(path) {
        box_el = request_visible_cover(box_el, key);
    }
    (box_el, tw)
}

fn source_switcher_dropdown(
    s: &Player,
    active_src: SidebarSource,
    panel_w: f32,
    anchor_y: f32,
    max_h: f32,
    dark_theme: Theme,
) -> El {
    let ct = dark_theme.compact_scale();
    let accent = dark_theme.accent;
    let dd_w = (panel_w - 20.).max(144.);
    let row_h = (36. * ct.layout_scale().clamp(0.95, 1.08)).round();
    let header_row_h = 30.0_f32;
    let footer_row_h = 38.0_f32;

    struct SourceEntry {
        key: String,
        label: String,
        count_label: String,
        glyph: &'static Icon,
        selected: bool,
        src: SidebarSource,
    }
    let mut entries: Vec<SourceEntry> = Vec::with_capacity(s.library.playlists.len() + 2);
    let queue_label = s.queue.label.as_deref();
    let queue_is_recent = !s.queue.items.is_empty() && queue_label == Some("最近播放");
    if !s.queue.items.is_empty() {
        let matches_playlist = queue_label.is_some_and(|lbl| {
            s.library.playlists.iter().any(|p| p.name == lbl)
        });
        let display_label = match queue_label {
            Some(lbl) if matches_playlist => format!("当前队列 · {lbl}"),
            Some(lbl) => lbl.to_owned(),
            None => "当前播放队列".into(),
        };
        entries.push(SourceEntry {
            key: "sidebar-src-queue".into(),
            label: display_label,
            count_label: format!("{} 项", s.queue.items.len()),
            glyph: if queue_is_recent { &HISTORY } else { &QUEUE },
            selected: active_src == SidebarSource::Queue
                || (queue_is_recent && active_src == SidebarSource::Recent),
            src: SidebarSource::Queue,
        });
    }
    // Deduplicate "最近播放": when the active queue already IS Recent history, never list it twice.
    if !queue_is_recent {
        entries.push(SourceEntry {
            key: "sidebar-src-recent".into(),
            label: "最近播放".into(),
            count_label: format!("{} 项", s.library.recent.len()),
            glyph: &HISTORY,
            selected: active_src == SidebarSource::Recent,
            src: SidebarSource::Recent,
        });
    }
    for (idx, pl) in s.library.playlists.iter().enumerate() {
        let count = if s.library.source == HomeSource::Playlist(idx) {
            s.library.playlist_media.len()
        } else {
            pl.files.len() + pl.folders.len()
        };
        entries.push(SourceEntry {
            key: format!("sidebar-src-playlist-{idx}"),
            label: pl.name.clone(),
            count_label: format!("{count} 项"),
            glyph: &LIST,
            selected: active_src == SidebarSource::Playlist(idx),
            src: SidebarSource::Playlist(idx),
        });
    }

    let list_pad = 6.0_f32;
    let list_natural_h = entries.len() as f32 * row_h + list_pad * 2.;
    let dd_h = (header_row_h + list_natural_h + footer_row_h + 2.).min(max_h);
    let list_h = (dd_h - header_row_h - footer_row_h - 2.).max(44.);
    let inner_w = dd_w - list_pad * 2.;

    let mut inner = el()
        .size(inner_w, entries.len() as f32 * row_h)
        .on_hover_change(|s: &mut Player, over, tx| {
            if !over {
                s.hover.leave_group(HoverGroup::SidebarSwitcher, tx);
            }
        });
    if let Some(h_idx) = s.hover.index(HoverGroup::SidebarSwitcher)
        && h_idx < entries.len()
    {
        inner = inner.child(sliding_plate(
            "sidebar-switcher-hover",
            [0., h_idx as f32 * row_h, inner_w, row_h],
            10.,
            white().alpha(0.09),
            dark_theme,
        ));
    }

    let rows: Vec<El> = entries
        .into_iter()
        .enumerate()
        .map(|(i, entry)| {
            let src = entry.src;
            let pl_ctx = match src {
                SidebarSource::Playlist(idx) => Some((idx, entry.label.clone())),
                _ => None,
            };
            let count_w = rune::text::advance(&entry.count_label, ct.ty_caption()).ceil() + 6.;
            let txt_w = (inner_w - 16. - 10. - count_w - 28.).max(64.);
            let mut sw_row = row()
                .key(entry.key)
                .role("button")
                .label(&entry.label)
                .focusable(true)
                .focus_ring(1.5, 0., accent)
                .size(inner_w, row_h)
                .px(10.)
                .gap(8.)
                .center_y()
                .justify_between()
                .radius(10.)
                .cursor(Cursor::Pointer)
                .fill(if entry.selected {
                    accent.alpha(0.16)
                } else {
                    Color::TRANSPARENT
                })
                .press(white().alpha(0.14))
                .on_hover_change(move |s: &mut Player, over, tx| {
                    if over {
                        s.hover.enter(HoverGroup::SidebarSwitcher, i, tx);
                    }
                })
                .on_press(move |s: &mut Player, tx: &mut Tx| {
                    s.select_sidebar_source(src, tx);
                })
                .child(
                    row()
                        .gap(8.)
                        .center_y()
                        .child(icon(entry.glyph, 14.).color(if entry.selected {
                            accent
                        } else {
                            white().alpha(0.68)
                        }))
                        .child(
                            styled_text(entry.label, ct.ty_sub_strong())
                                .color(if entry.selected { accent } else { white() })
                                .max_w(txt_w)
                                .truncate_fade(),
                        ),
                )
                .child(
                    styled_text(entry.count_label, ct.ty_caption()).color(if entry.selected {
                        accent.alpha(0.86)
                    } else {
                        white().alpha(0.48)
                    }),
                );
            if let Some((pl_idx, pl_name)) = pl_ctx {
                sw_row = sw_row.on_secondary_press(move |s: &mut Player, p, tx| {
                    s.open_context_menu(
                        p.x,
                        p.y,
                        context_menu::ContextMenuKind::Playlist {
                            index: pl_idx,
                            name: pl_name.clone(),
                        },
                        tx,
                    );
                });
            }
            sw_row
        })
        .collect();

    let header = row()
        .size(dd_w, header_row_h)
        .px(12.)
        .center_y()
        .justify_between()
        .border_sides([0., 0., tokens::HAIRLINE, 0.], white().alpha(0.075))
        .child(styled_text("切换播放列表", ct.ty_caption()).color(white().alpha(0.56)));

    let add_btn = button(
        "sidebar-add-playlist",
        "新建播放列表",
        row()
            .gap(6.)
            .center_y()
            .child(icon(&PLUS, 13.).color(accent))
            .child(styled_text("新建播放列表…", ct.ty_sub_strong()).color(accent)),
        |s, tx| {
            s.sidebar.switcher_open = false;
            s.open_playlist_modal(tx);
        },
    )
    .size(dd_w - 12., footer_row_h - 8.)
    .radius(10.)
    .hover(accent.alpha(0.14))
    .press(accent.alpha(0.22));

    let footer = row()
        .size(dd_w, footer_row_h)
        .center()
        .border_sides([tokens::HAIRLINE, 0., 0., 0.], white().alpha(0.075))
        .child(add_btn);

    let dd_motion = dark_theme
        .motion
        .then_some(Curve::Spring(Spring::new(0.34, 0.10)));
    let dd_r = 16.0_f32;
    let mut card = el()
        .key("sidebar-source-dropdown")
        .absolute(10., anchor_y)
        .size(dd_w, dd_h)
        .radius(dd_r)
        .continuous_corners()
        .origin(0.5, 0.0)
        .shadow(12., 34., Color::BLACK.alpha(0.52))
        .on_press(|_: &mut Player| {});
    if dark_theme.glass {
        card = transport::liquid_glass_on(
            card,
            dd_r,
            transport::GlassMode::Regular,
            dark_theme,
            None,
        );
    } else {
        card = card
            .fill(Color::srgb(0x131722))
            .border(1., white().alpha(0.16));
    }

    card = card.child(
        col()
            .absolute(0., 0.)
            .size(dd_w, dd_h)
            .radius(dd_r)
            .clip_rounded(dd_r)
            .child(header)
            .child(
                el().size(dd_w, list_h).padding(list_pad).child(
                    col()
                        .size(inner_w, (list_h - list_pad * 2.).max(24.))
                        .scroll(ScrollSpec::default())
                        .scroll_edge_fade(10.)
                        .child(inner.child(col().w_full().children(rows))),
                ),
            )
            .child(footer),
    );

    if let Some(curve) = dd_motion {
        card = card.frame_motion(curve);
    }
    if dark_theme.motion {
        // Reuses the exact Search-Everything lockstep unfolding curve (`offset(0, -14) + scale(0.975)`).
        card = card
            .transition(
                Transition::offset(0., -14.)
                    .combined(Transition::scale(0.975))
                    .combined(Transition::opacity()),
            )
            .transition_motion(
                Curve::Spring(Spring::new(0.34, 0.10)),
                Curve::tween(0.14, Easing::EASE_IN_OUT),
            );
    }
    card
}

pub(super) fn view(s: &Player, w: f32, h: f32, full: bool, theme: Theme) -> El {
    let dark_theme = Theme {
        light: false,
        fg: white(),
        base: Color::srgb(0x161a24),
        ..theme
    };
    let ct = dark_theme.compact_scale();
    let ls = ct.layout_scale();
    let accent = dark_theme.accent;
    let is_peek = s.sidebar.is_peek();
    let pres = presentation(w, h);
    let dens = density(w, h);
    let compact_overlay = pres != SidebarPresentation::SideSplit;
    let (side_x, top_y, panel_w, panel_h) = layout_bounds(w, h, full);
    let panel_r = match dens {
        SidebarDensity::Compact => 16.0_f32,
        SidebarDensity::Standard => 20.0_f32,
        SidebarDensity::Spacious => 22.0_f32,
    };
    let pad_x = match dens {
        SidebarDensity::Compact => 9.0_f32,
        SidebarDensity::Standard => 11.0_f32,
        SidebarDensity::Spacious => 13.0_f32,
    };
    let inner_w = (panel_w - pad_x * 2.).max(140.);

    let active_src = resolved_source(s);
    let has_chapters = !s.media.chapters.is_empty();
    let active_tab = if has_chapters {
        s.sidebar.tab
    } else {
        SidebarTab::Playlist
    };

    // 1. Top row: Built-in compact Search / Filter Box (`.animate_edit_layout()` for smooth IME & paste!)
    let search_box_h = match dens {
        SidebarDensity::Compact => (27. * ls.clamp(0.95, 1.06)).round(),
        SidebarDensity::Standard => (31. * ls.clamp(0.95, 1.08)).round(),
        SidebarDensity::Spacious => (34. * ls.clamp(0.95, 1.10)).round(),
    };
    let search_row_h = match dens {
        SidebarDensity::Compact => search_box_h + 10.,
        SidebarDensity::Standard => search_box_h + 12.,
        SidebarDensity::Spacious => search_box_h + 14.,
    };
    let query_text = s.sidebar.search.text.clone();
    let has_query = !query_text.is_empty();

    // Filter rows or chapters up front so Enter submits the first match cleanly.
    let all_rows = if active_tab == SidebarTab::Playlist {
        collect_rows(s, active_src)
    } else {
        Vec::new()
    };
    let filtered_rows: Vec<SidebarRowItem> = all_rows
        .into_iter()
        .filter(|r| matches_query(&r.title, &query_text) || matches_query(&r.subtitle, &query_text))
        .collect();
    let filtered_chapters: Vec<(usize, String, f64)> = if active_tab == SidebarTab::Chapters {
        s.media
            .chapters
            .iter()
            .enumerate()
            .filter(|(_, c)| matches_query(&c.name, &query_text))
            .map(|(i, c)| (i, c.name.clone(), c.start))
            .collect()
    } else {
        Vec::new()
    };

    let first_row_submit = filtered_rows
        .first()
        .map(|r| (r.path.clone(), r.queue_index, r.playlist_source));
    let first_chap_submit = filtered_chapters.first().map(|(_, _, start)| *start);

    let clear_w = if has_query { 22. } else { 0. };
    let input_w = (inner_w - 10. - 14. - 7. - clear_w - 10.).max(64.);
    let search_input = text_input(&s.sidebar.search, ct.ty_sub())
        .key("sidebar-search")
        .label("筛选当前列表")
        .single_line()
        .animate_edit_layout()
        .size(input_w, 24.)
        .align_y(Align::Center)
        .color(white())
        .placeholder(
            if active_tab == SidebarTab::Chapters {
                "筛选章节…"
            } else {
                "筛选当前列表…"
            },
            white().alpha(0.44),
        )
        .caret(accent, accent.alpha(0.28))
        .on_edit(|s: &mut Player| &mut s.sidebar.search)
        .on_input_change(|s: &mut Player, tx: &mut Tx| {
            s.promote_sidebar_pinned(tx);
            s.hover.clear();
            tx.animated();
        })
        .on_input_key(|s: &mut Player, e: &rune::KeyEvent, tx: &mut Tx| match e.key {
            rune::Key::Escape => {
                if !s.sidebar.search.text.is_empty() {
                    s.sidebar.search = TextEdit::default();
                    tx.animated();
                } else if s.sidebar.switcher_open {
                    s.sidebar.switcher_open = false;
                    tx.animated();
                } else {
                    s.close_sidebar(tx);
                }
                true
            }
            _ => false,
        })
        .on_submit(move |s: &mut Player, tx: &mut Tx| {
            if active_tab == SidebarTab::Chapters {
                if let Some(start) = first_chap_submit {
                    s.seek(start, true);
                    tx.animated();
                }
            } else if let Some((path, q_idx, pl_idx)) = first_row_submit.clone() {
                if let Some(i) = q_idx {
                    s.open_queue_index(i, None, tx);
                } else {
                    s.open_from_sidebar(path, pl_idx, tx);
                }
            }
        });

    let mut search_pill = row()
        .key("sidebar-search-box")
        .size(inner_w, search_box_h)
        .pl(10.)
        .pr(if has_query { 4. } else { 10. })
        .gap(7.)
        .center_y()
        .radius(tokens::RADIUS_SM)
        .continuous_corners()
        .fill(Color::BLACK.alpha(0.26))
        .border(tokens::HAIRLINE, white().alpha(if theme.high_contrast { 0.45 } else { 0.09 }))
        .focus_ring_for("sidebar-search", 1.5, 0., accent)
        .on_background_press(|s: &mut Player, tx: &mut Tx| {
            s.promote_sidebar_pinned(tx);
            tx.focus_when_shown("sidebar-search", false);
        })
        .child(icon(&SEARCH, 13.5).color(if has_query {
            accent
        } else {
            white().alpha(0.54)
        }))
        .child(search_input);

    if has_query {
        search_pill = search_pill.child(
            button(
                "sidebar-search-clear",
                "清除筛选",
                icon(&CLOSE, 10.).color(white().alpha(0.76)),
                |s, tx| {
                    s.sidebar.search = TextEdit::default();
                    tx.focus_when_shown("sidebar-search", false);
                    tx.animated();
                },
            )
            .size(20., 20.)
            .radius(10.)
            .hover(white().alpha(0.12)),
        );
    }

    let search_bar = row()
        .size(panel_w, search_row_h)
        .px(pad_x)
        .pt(if dens == SidebarDensity::Compact { 6. } else { 8. })
        .pb(4.)
        .center_y()
        .child(search_pill);

    // 2. Second row (below search box): minimalist single full-width Playlist Switcher Pill.
    //    No `×` close button (click outside / Esc / top-left icon closes), no duplicate play-order
    //    button (bottom dock stays expanded and already hosts play-order), and no bottom footer!
    let trigger_h = match dens {
        SidebarDensity::Compact => (26. * ls.clamp(0.95, 1.06)).round(),
        SidebarDensity::Standard => (30. * ls.clamp(0.95, 1.08)).round(),
        SidebarDensity::Spacious => (32. * ls.clamp(0.95, 1.10)).round(),
    };
    let switcher_row_h = trigger_h + if dens == SidebarDensity::Compact { 6. } else { 8. };
    let src_name = source_title(s, active_src);
    let mut chev = icon(&CHEVRON_DOWN, 13.).color(accent).rotate(if s.sidebar.switcher_open {
        std::f32::consts::PI
    } else {
        0.
    });
    if dark_theme.motion {
        chev = chev.rotate_motion(Curve::ease_in_out(0.18));
    }

    let source_trigger = button(
        "sidebar-source-trigger",
        "切换播放列表",
        row()
            .size(inner_w, trigger_h)
            .px(8.)
            .center_y()
            .justify_between()
            .child(
                row()
                    .gap(7.)
                    .center_y()
                    .child(icon(&LIST, 14.5).color(accent))
                    .child(
                        styled_text(&src_name, ct.ty_sub_strong())
                            .color(white())
                            .max_w((inner_w - 54.).max(44.))
                            .truncate_fade(),
                    ),
            )
            .child(chev),
        |s, tx| {
            s.promote_sidebar_pinned(tx);
            s.sidebar.switcher_open = !s.sidebar.switcher_open;
            s.hover.clear();
            tx.animated();
        },
    )
    .size(inner_w, trigger_h)
    .radius(10.)
    .fill(if s.sidebar.switcher_open {
        white().alpha(0.08)
    } else {
        Color::TRANSPARENT
    })
    .hover(white().alpha(0.07))
    .press(white().alpha(0.12))
    .focus_ring(1.5, 0., accent);

    let switcher_bar = row()
        .size(panel_w, switcher_row_h)
        .px(pad_x)
        .pb(if dens == SidebarDensity::Compact { 2. } else { 4. })
        .center_y()
        .child(source_trigger);

    // 3. Optional context segmented tabs (`播放列表 | 章节`) when media has chapter markers.
    let tabs_h = if has_chapters {
        if dens == SidebarDensity::Compact { 30. } else { 34. }
    } else {
        0.0_f32
    };
    let tabs_el = if has_chapters {
        let seg_w = inner_w;
        let cell_w = (seg_w - 6.) * 0.5;
        let seg_btn = |key: &'static str, label: &'static str, tab: SidebarTab| {
            let active = active_tab == tab;
            button(
                key,
                label,
                styled_text(label, ct.ty_caption()).color(if active {
                    ink()
                } else {
                    white().alpha(0.74)
                }),
                move |s, tx| {
                    s.promote_sidebar_pinned(tx);
                    s.sidebar.tab = tab;
                    s.hover.clear();
                    tx.animated();
                },
            )
            .size(cell_w, 22.)
            .radius(11.)
            .fill(if active { accent } else { Color::TRANSPARENT })
            .hover(if active { accent } else { white().alpha(0.08) })
        };
        Some(
            row()
                .size(panel_w, tabs_h)
                .px(pad_x)
                .center_y()
                .child(
                    row()
                        .size(seg_w, 26.)
                        .px(2.)
                        .gap(2.)
                        .center_y()
                        .radius(13.)
                        .fill(white().alpha(0.07))
                        .border(1., white().alpha(0.08))
                        .child(seg_btn("sidebar-tab-playlist", "播放列表", SidebarTab::Playlist))
                        .child(seg_btn("sidebar-tab-chapters", "章节", SidebarTab::Chapters)),
                ),
        )
    } else {
        None
    };

    // 4. Scrollable body filling ALL remaining vertical space down to the bottom of the sidebar.
    let list_h = (panel_h - search_row_h - switcher_row_h - tabs_h).max(60.);
    let list_pad = 6.0_f32;
    let row_w = panel_w - list_pad * 2.;

    let body = if active_tab == SidebarTab::Chapters {
        if filtered_chapters.is_empty() {
            el().key("sidebar-empty")
                .size(panel_w, list_h)
                .center()
                .child(
                    styled_text(
                        if has_query { "没有匹配的章节" } else { "这部影片没有章节标记" },
                        ct.ty_sub(),
                    )
                    .color(white().alpha(0.54)),
                )
        } else {
            let current = s
                .media
                .chapters
                .iter()
                .rposition(|c| c.start <= s.media.time);
            let row_h = 38.0_f32;
            let time_style = ct.ty_caption_num();
            let time_w = rune::text::advance(
                if s.media.duration >= 3600. {
                    "0:00:00"
                } else {
                    "00:00"
                },
                time_style,
            )
            .ceil()
                + 4.;
            let mut inner = el()
                .size(row_w, filtered_chapters.len() as f32 * row_h)
                .on_hover_change(|s: &mut Player, over, tx| {
                    if !over {
                        s.hover.leave_group(HoverGroup::SidebarList, tx);
                    }
                });
            if let Some(h_idx) = s.hover.index(HoverGroup::SidebarList)
                && h_idx < filtered_chapters.len()
            {
                inner = inner.child(sliding_plate(
                    "sidebar-list-hover",
                    [0., h_idx as f32 * row_h, row_w, row_h],
                    10.,
                    white().alpha(0.08),
                    dark_theme,
                ));
            }
            let rows: Vec<El> = filtered_chapters
                .into_iter()
                .enumerate()
                .map(|(vis_idx, (chap_idx, name, start))| {
                    let selected = Some(chap_idx) == current;
                    let txt_w = (row_w - time_w - 30.).max(60.);
                    row()
                        .key(format!("chap-{chap_idx}"))
                        .role("button")
                        .label(&name)
                        .focusable(true)
                        .focus_ring(1.5, 0., accent)
                        .size(row_w, row_h)
                        .px(10.)
                        .gap(10.)
                        .center_y()
                        .radius(10.)
                        .cursor(Cursor::Pointer)
                        .fill(if selected {
                            accent.alpha(0.16)
                        } else {
                            Color::TRANSPARENT
                        })
                        .press(white().alpha(0.14))
                        .on_hover_change(move |s: &mut Player, over, tx| {
                            if over {
                                s.hover.enter(HoverGroup::SidebarList, vis_idx, tx);
                            }
                        })
                        .on_press(move |s: &mut Player, tx: &mut Tx| {
                            s.seek(start, true);
                            tx.animated();
                        })
                        .child(
                            styled_text(clock(start), time_style).color(if selected {
                                accent
                            } else {
                                white().alpha(0.56)
                            }),
                        )
                        .child(
                            styled_text(name, ct.ty_sub_strong())
                                .color(if selected { accent } else { white() })
                                .max_w(txt_w)
                                .truncate_fade(),
                        )
                })
                .collect();
            el().size(panel_w, list_h).padding(list_pad).child(
                col()
                    .key("sidebar-chapters-scroll")
                    .size(row_w, (list_h - list_pad * 2.).max(24.))
                    .scroll(ScrollSpec::default())
                    .scroll_edge_fade(12.)
                    .child(inner.child(col().w_full().children(rows))),
            )
        }
    } else if filtered_rows.is_empty() {
        el().key("sidebar-empty")
            .size(panel_w, list_h)
            .center()
            .child(
                styled_text(
                    if has_query {
                        "没有匹配的媒体项"
                    } else {
                        "当前列表为空"
                    },
                    ct.ty_sub(),
                )
                .color(white().alpha(0.54)),
            )
    } else {
        let base_row_h = match dens {
            SidebarDensity::Compact => 42.0_f32,
            SidebarDensity::Standard => 48.0_f32,
            SidebarDensity::Spacious => 54.0_f32,
        };
        let row_h = (base_row_h * ls.clamp(0.95, 1.12)).round();
        let row_gap = if dens == SidebarDensity::Compact { 8. } else { 10. };
        let row_px = if dens == SidebarDensity::Compact { 7. } else { 8. };
        let mut inner = el()
            .size(row_w, filtered_rows.len() as f32 * row_h)
            .on_hover_change(|s: &mut Player, over, tx| {
                if !over {
                    s.hover.leave_group(HoverGroup::SidebarList, tx);
                }
            });
        if let Some(h_idx) = s.hover.index(HoverGroup::SidebarList)
            && h_idx < filtered_rows.len()
        {
            inner = inner.child(sliding_plate(
                "sidebar-list-hover",
                [0., h_idx as f32 * row_h, row_w, row_h],
                if dens == SidebarDensity::Compact { 10. } else { 12. },
                white().alpha(0.085),
                dark_theme,
            ));
        }

        let rows: Vec<El> = filtered_rows
            .into_iter()
            .enumerate()
            .map(|(vis_idx, item)| {
                let (thumb, thumb_w) =
                    row_thumb(s, &item.path, item.playing, item.progress, dens, dark_theme);
                let playing_badge_w = if item.playing { 18. } else { 0. };
                let txt_w = (row_w - thumb_w - playing_badge_w - row_px * 2. - row_gap - 8.).max(64.);
                let path_exec = item.path.clone();
                let q_idx = item.queue_index;
                let pl_idx = item.playlist_source;
                let path_for_ctx = path_exec.clone();
                let is_recent_src = matches!(s.sidebar.source, SidebarSource::Recent);
                let mut r = row()
                    .key(item.key)
                    .role("button")
                    .label(&item.title)
                    .focusable(true)
                    .focus_ring(1.5, 0., accent)
                    .size(row_w, row_h)
                    .px(row_px)
                    .gap(row_gap)
                    .center_y()
                    .justify_between()
                    .radius(if dens == SidebarDensity::Compact { tokens::RADIUS_SM } else { tokens::RADIUS_MD })
                    .continuous_corners()
                    .cursor(Cursor::Pointer)
                    .fill(if item.playing {
                        accent.alpha(0.15)
                    } else {
                        Color::TRANSPARENT
                    })
                    .border(
                        1.,
                        if item.playing && theme.high_contrast {
                            accent
                        } else {
                            Color::TRANSPARENT
                        },
                    )
                    .press(white().alpha(0.14))
                    .on_hover_change(move |s: &mut Player, over, tx| {
                        if over {
                            s.hover.enter(HoverGroup::SidebarList, vis_idx, tx);
                        }
                    })
                    .on_press(move |s: &mut Player, tx: &mut Tx| {
                        if let Some(i) = q_idx {
                            s.open_queue_index(i, None, tx);
                        } else {
                            s.open_from_sidebar(path_exec.clone(), pl_idx, tx);
                        }
                    })
                    .on_secondary_press(move |s: &mut Player, p, tx| {
                        s.open_context_menu(
                            p.x,
                            p.y,
                            context_menu::ContextMenuKind::Media {
                                path: path_for_ctx.clone(),
                                playlist_idx: pl_idx,
                                queue_idx: q_idx,
                                is_recent: is_recent_src,
                            },
                            tx,
                        );
                    })
                    .child(
                        row()
                            .gap(row_gap)
                            .center_y()
                            .child(thumb)
                            .child(
                                col()
                                    .w(txt_w)
                                    .gap(if dens == SidebarDensity::Compact { 0.5 } else { 1.5 })
                                    .child(
                                        styled_text(item.title, ct.ty_sub_strong())
                                            .color(if item.playing { accent } else { white() })
                                            .max_w(txt_w)
                                            .truncate_middle(),
                                    )
                                    .child(
                                        styled_text(item.subtitle, ct.ty_caption())
                                            .color(white().alpha(0.52))
                                            .max_w(txt_w)
                                            .truncate_fade(),
                                    ),
                            ),
                    );
                if item.playing {
                    r = r.child(
                        motion_icons::playback_icon(!s.media.playing(), accent, 12., dark_theme),
                    );
                }
                r
            })
            .collect();

        el().size(panel_w, list_h).padding(list_pad).child(
            col()
                .key("sidebar-playlist-scroll")
                .size(row_w, (list_h - list_pad * 2.).max(24.))
                .scroll(ScrollSpec::default())
                .scroll_edge_fade(12.)
                .child(inner.child(col().w_full().children(rows))),
        )
    };

    let mut content_col = col()
        .absolute(0., 0.)
        .size(panel_w, panel_h)
        .radius(panel_r)
        .clip_rounded(panel_r)
        .child(search_bar)
        .child(switcher_bar);
    if let Some(tabs) = tabs_el {
        content_col = content_col.child(tabs);
    }
    content_col = content_col.child(body);

    let panel_motion = dark_theme.motion.then_some(if is_peek {
        Curve::Spring(Spring::new(0.46, 0.0))
    } else {
        Curve::Spring(Spring::new(0.32, 0.14))
    });

    let mut shell = el()
        .key("left-sidebar")
        .role("region")
        .label("播放列表侧栏")
        .absolute(side_x, top_y)
        .size(panel_w, panel_h)
        .radius(panel_r)
        .continuous_corners()
        .origin(if compact_overlay { 0.5 } else { 0.0 }, if compact_overlay { 0.0 } else { 0.5 })
        .shadow(12., 32., Color::BLACK.alpha(0.31))
        .on_press(|_: &mut Player| {})
        .on_hover_change(|s: &mut Player, over, tx| {
            s.sidebar.hovered = over;
            if over {
                s.sidebar.close_at = None;
            } else if s.sidebar.is_peek()
                && !s.sidebar.switcher_open
                && s.sidebar.search.text.is_empty()
            {
                let due = tx.clock() + 0.26;
                s.sidebar.close_at = Some(due);
                tx.wake_at(due);
            }
        });
    if let Some(curve) = panel_motion {
        shell = shell.frame_motion(curve);
    }

    if dark_theme.glass {
        shell = transport::liquid_glass_on(
            shell,
            panel_r,
            transport::GlassMode::ModalSheet,
            dark_theme,
            None,
        );
    } else {
        shell = shell
            .fill(Color::srgb(0x181d26))
            .border(1., white().alpha(0.14));
    }

    shell = shell.child(content_col);

    // Subtle magnetic left-edge handle indicator in EdgePeek mode (SideSplit only).
    if is_peek && !compact_overlay {
        shell = shell.child(
            el().key("left-sidebar-peek-handle")
                .absolute(3.5, (panel_h - 36.) * 0.5)
                .size(3., 36.)
                .radius(1.5)
                .fill(white().alpha(0.26)),
        );
    }

    // Search-Everything-style unfolding source switcher card directly below the switcher pill!
    if s.sidebar.switcher_open {
        let anchor_y = search_row_h + switcher_row_h + 2.;
        let max_dd_h = (panel_h - anchor_y - 10.).max(96.);
        shell = shell.child(source_switcher_dropdown(
            s,
            active_src,
            panel_w,
            anchor_y,
            max_dd_h,
            dark_theme,
        ));
    }

    // Responsive transitions:
    // - CompactOverlay (w < 620): sleek top-down sheet pop-in matching our unified overlay language.
    // - SideSplit EdgePeek: silky, zero-overshoot magnetic horizontal edge glide.
    // - SideSplit Pinned: crisp macOS 26 Tahoe floating panel pop-in with gentle scale & spring presence.
    if dark_theme.motion {
        if compact_overlay {
            shell = shell
                .transition(
                    Transition::offset(0., -14.)
                        .combined(Transition::scale(0.97))
                        .combined(Transition::opacity()),
                )
                .transition_motion(
                    Curve::Spring(Spring::new(0.32, 0.14)),
                    Curve::tween(0.15, Easing::EASE_IN_OUT),
                );
        } else if is_peek {
            shell = shell
                .transition(Transition::offset(-24., 0.).combined(Transition::opacity()))
                .transition_motion(
                    Curve::Spring(Spring::new(0.46, 0.0)),
                    Curve::tween(0.22, Easing::EASE_OUT),
                );
        } else {
            shell = shell
                .transition(
                    Transition::offset(-36., 0.)
                        .combined(Transition::scale(0.955))
                        .combined(Transition::opacity()),
                )
                .transition_motion(
                    Curve::Spring(Spring::new(0.32, 0.16)),
                    Curve::tween(0.16, Easing::EASE_IN_OUT),
                );
        }
    }
    shell
}
