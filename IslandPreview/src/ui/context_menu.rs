//! Apple macOS 26 Tahoe Liquid Glass right-click context menu with cursor-anchored
//! elastic bloom animation, smooth re-positioning, and sliding hover plate.

use super::*;
use crate::library;
use rune::Icon;
use std::path::{Path, PathBuf};

static CTX_PLAY: Icon = Icon {
    name: "ctx-play",
    view: 24.,
    body: r#"<path fill="currentColor" d="M7.2 5.4Q7.2 4 8.4 4.7L18.8 11.2Q20 12 18.8 12.8L8.4 19.3Q7.2 20 7.2 18.6Z"/>"#,
};
static CTX_PAUSE: Icon = Icon {
    name: "ctx-pause",
    view: 24.,
    body: r#"<rect x="6.5" y="5" width="3.8" height="14" rx="1.4" fill="currentColor"/><rect x="13.7" y="5" width="3.8" height="14" rx="1.4" fill="currentColor"/>"#,
};
static CTX_FULL: Icon = Icon {
    name: "ctx-full",
    view: 24.,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" d="M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5"/>"#,
};
static CTX_EXIT_FULL: Icon = Icon {
    name: "ctx-exit-full",
    view: 24.,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" d="M9 4v5H4M15 4v5h5M9 20v-5H4M15 20v-5h5"/>"#,
};
static CTX_VOLUME: Icon = Icon {
    name: "ctx-volume",
    view: 24.,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" d="M4 9.5h4l5-4v13l-5-4H4Z M16.5 8.8a4.5 4.5 0 0 1 0 6.4M19 6.3a8 8 0 0 1 0 11.4"/>"#,
};
static CTX_MUTE: Icon = Icon {
    name: "ctx-mute",
    view: 24.,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" d="M4 9.5h4l5-4v13l-5-4H4Z M16.5 9.5l4.5 4.5M21 9.5l-4.5 4.5"/>"#,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ContextMenuKind {
    Stage,
    Pip,
    BackgroundIsland,
    HomeRecentList,
    HomePlaylistList {
        playlist_idx: Option<usize>,
    },
    Media {
        path: PathBuf,
        playlist_idx: Option<usize>,
        queue_idx: Option<usize>,
        is_recent: bool,
    },
    Playlist {
        index: usize,
        name: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ContextMenuState {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) kind: ContextMenuKind,
}

enum MenuRow {
    Action {
        key: &'static str,
        label: String,
        shortcut: Option<&'static str>,
        glyph: &'static Icon,
        destructive: bool,
        on_press: Box<dyn Fn(&mut Player, &mut Tx)>,
    },
    SpeedBar,
    Divider,
}

/// Opens Windows File Explorer highlighting `path` safely (without invoking a shell).
pub(crate) fn reveal_in_explorer(path: &Path) -> bool {
    if library::is_stream_url(path) || !path.exists() {
        return false;
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use std::os::windows::process::CommandExt;
        let mut arg = std::ffi::OsString::from("/select,");
        arg.push(path.as_os_str());
        let _ = arg.encode_wide().next();
        std::process::Command::new("explorer.exe")
            .arg(arg)
            .creation_flags(0x0800_0000)
            .spawn()
            .is_ok()
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        false
    }
}

fn build_rows(s: &Player, kind: &ContextMenuKind, full: bool) -> Vec<MenuRow> {
    match kind {
        ContextMenuKind::Stage => {
            let playing = s.media.playing();
            let audio = s.is_audio_media();
            let mut rows = vec![
                MenuRow::Action {
                    key: "ctx-toggle-play",
                    label: if playing { "暂停".into() } else { "播放".into() },
                    shortcut: Some("Space"),
                    glyph: if playing { &CTX_PAUSE } else { &CTX_PLAY },
                    destructive: false,
                    on_press: Box::new(|s, tx| {
                        s.toggle(tx);
                        tx.animated();
                    }),
                },
                MenuRow::SpeedBar,
                MenuRow::Divider,
                MenuRow::Action {
                    key: "ctx-tracks",
                    label: "字幕与音轨".into(),
                    shortcut: Some("S"),
                    glyph: &SUB,
                    destructive: false,
                    on_press: Box::new(|s, tx| {
                        s.reveal(tx);
                        s.show(Panel::Tracks);
                        tx.animated();
                    }),
                },
                MenuRow::Action {
                    key: "ctx-equalizer",
                    label: "均衡器".into(),
                    shortcut: Some("E"),
                    glyph: &EQUALIZER,
                    destructive: false,
                    on_press: Box::new(|s, tx| {
                        s.reveal(tx);
                        s.show(Panel::Equalizer);
                        tx.animated();
                    }),
                },
            ];
            if !audio {
                rows.push(MenuRow::Action {
                    key: "ctx-rotate",
                    label: "画面旋转 90°".into(),
                    shortcut: Some("R"),
                    glyph: &ROTATE,
                    destructive: false,
                    on_press: Box::new(|s, tx| {
                        s.rotate_video(tx);
                        tx.animated();
                    }),
                });
            }
            rows.push(MenuRow::Action {
                key: "ctx-fullscreen",
                label: if full { "退出全屏".into() } else { "切换全屏".into() },
                shortcut: Some("F"),
                glyph: if full { &CTX_EXIT_FULL } else { &CTX_FULL },
                destructive: false,
                on_press: Box::new(|s, tx| {
                    s.reveal(tx);
                    tx.toggle_full_screen();
                }),
            });
            rows.push(MenuRow::Divider);
            rows.push(MenuRow::Action {
                key: "ctx-mini",
                label: if audio {
                    "悬浮音乐岛".into()
                } else {
                    "画中画播放".into()
                },
                shortcut: Some("P"),
                glyph: &PIP,
                destructive: false,
                on_press: Box::new(|s, tx| {
                    s.toggle_mini(tx);
                }),
            });
            rows.push(MenuRow::Action {
                key: "ctx-info",
                label: "媒体与文件信息".into(),
                shortcut: Some("I"),
                glyph: &INFO,
                destructive: false,
                on_press: Box::new(|s, tx| {
                    s.reveal(tx);
                    s.show(Panel::Info);
                    tx.animated();
                }),
            });
            if let Some(file) = s.media.file.clone() {
                if library::is_stream_url(&file) {
                    let url_str = file.to_string_lossy().into_owned();
                    rows.push(MenuRow::Action {
                        key: "ctx-copy-stream",
                        label: "复制流媒体链接".into(),
                        shortcut: None,
                        glyph: &GLOBE,
                        destructive: false,
                        on_press: Box::new(move |s, tx| {
                            tx.copy(url_str.clone());
                            s.message("已复制流媒体链接", tx);
                            tx.animated();
                        }),
                    });
                } else {
                    rows.push(MenuRow::Action {
                        key: "ctx-reveal-file",
                        label: "在资源管理器中定位".into(),
                        shortcut: None,
                        glyph: &FOLDER,
                        destructive: false,
                        on_press: Box::new(move |s, tx| {
                            if reveal_in_explorer(&file) {
                                s.message("已在资源管理器中定位文件", tx);
                            } else {
                                s.message("文件不存在或无法打开所在位置", tx);
                            }
                            tx.animated();
                        }),
                    });
                }
            }
            rows.push(MenuRow::Divider);
            rows.push(MenuRow::Action {
                key: "ctx-open-file",
                label: "打开媒体文件…".into(),
                shortcut: Some("Ctrl+O"),
                glyph: &FILE_PLUS,
                destructive: false,
                on_press: Box::new(|s, tx| s.browse(false, tx)),
            });
            rows.push(MenuRow::Action {
                key: "ctx-settings",
                label: "设置".into(),
                shortcut: Some("F2"),
                glyph: &SETTINGS,
                destructive: false,
                on_press: Box::new(|s, tx| s.appearance(true, tx)),
            });
            rows
        }
        ContextMenuKind::Pip => {
            let playing = s.media.playing();
            let muted = s.media.muted;
            vec![
                MenuRow::Action {
                    key: "ctx-pip-restore",
                    label: "返回主窗口".into(),
                    shortcut: Some("P"),
                    glyph: &PIP_EXIT,
                    destructive: false,
                    on_press: Box::new(|s, tx| s.exit_mini(tx)),
                },
                MenuRow::Divider,
                MenuRow::Action {
                    key: "ctx-pip-toggle",
                    label: if playing { "暂停".into() } else { "播放".into() },
                    shortcut: Some("Space"),
                    glyph: if playing { &CTX_PAUSE } else { &CTX_PLAY },
                    destructive: false,
                    on_press: Box::new(|s, tx| {
                        s.toggle(tx);
                        tx.animated();
                    }),
                },
                MenuRow::Action {
                    key: "ctx-pip-mute",
                    label: if muted { "取消静音".into() } else { "静音".into() },
                    shortcut: Some("M"),
                    glyph: if muted { &CTX_VOLUME } else { &CTX_MUTE },
                    destructive: false,
                    on_press: Box::new(|s, tx| {
                        s.toggle_mute(tx);
                        tx.animated();
                    }),
                },
                MenuRow::Divider,
                MenuRow::Action {
                    key: "ctx-pip-stop",
                    label: "停止并关闭".into(),
                    shortcut: None,
                    glyph: &CLOSE,
                    destructive: true,
                    on_press: Box::new(|s, tx| {
                        s.exit_mini(tx);
                        s.stop_background(tx);
                    }),
                },
            ]
        }
        ContextMenuKind::BackgroundIsland => {
            let playing = s.media.playing();
            let audio = s.is_audio_media();
            vec![
                MenuRow::Action {
                    key: "ctx-bg-toggle",
                    label: if playing { "暂停".into() } else { "播放".into() },
                    shortcut: Some("Space"),
                    glyph: if playing { &CTX_PAUSE } else { &CTX_PLAY },
                    destructive: false,
                    on_press: Box::new(|s, tx| {
                        s.toggle(tx);
                        tx.animated();
                    }),
                },
                MenuRow::Action {
                    key: "ctx-bg-resume",
                    label: "回到播放画面".into(),
                    shortcut: None,
                    glyph: &PIP_EXIT,
                    destructive: false,
                    on_press: Box::new(|s, tx| s.resume_stage(tx)),
                },
                MenuRow::Action {
                    key: "ctx-bg-mini",
                    label: if audio {
                        "悬浮音乐岛".into()
                    } else {
                        "画中画播放".into()
                    },
                    shortcut: Some("P"),
                    glyph: &PIP,
                    destructive: false,
                    on_press: Box::new(|s, tx| s.toggle_mini(tx)),
                },
                MenuRow::Divider,
                MenuRow::Action {
                    key: "ctx-bg-stop",
                    label: "停止后台播放".into(),
                    shortcut: None,
                    glyph: &CLOSE,
                    destructive: true,
                    on_press: Box::new(|s, tx| s.stop_background(tx)),
                },
            ]
        }
        ContextMenuKind::HomeRecentList => {
            let mut rows = Vec::new();
            if s.home_drawer != Some(crate::HomeDrawer::Recent) {
                rows.push(MenuRow::Action {
                    key: "ctx-recent-open",
                    label: "打开最近播放".into(),
                    shortcut: None,
                    glyph: &HISTORY,
                    destructive: false,
                    on_press: Box::new(|s, tx| {
                        s.open_home_drawer(crate::HomeDrawer::Recent, tx);
                    }),
                });
            }
            rows.push(MenuRow::Action {
                key: "ctx-recent-open-file",
                label: "打开本地文件…".into(),
                shortcut: Some("Ctrl+O"),
                glyph: &FILE_PLUS,
                destructive: false,
                on_press: Box::new(|s, tx| s.browse(false, tx)),
            });
            if !s.library.recent.is_empty() {
                rows.push(MenuRow::Divider);
                rows.push(MenuRow::Action {
                    key: "ctx-recent-clear",
                    label: "清空最近播放".into(),
                    shortcut: None,
                    glyph: &CLOSE,
                    destructive: true,
                    on_press: Box::new(|s, tx| {
                        s.home_search = rune::TextEdit::default();
                        s.library.clear_recent();
                        s.covers.clear();
                        s.hover.clear();
                        s.message("已清空最近播放记录", tx);
                        tx.animated();
                    }),
                });
            }
            rows
        }
        ContextMenuKind::HomePlaylistList { playlist_idx } => {
            let mut rows = Vec::new();
            if s.home_drawer != Some(crate::HomeDrawer::Playlist) {
                rows.push(MenuRow::Action {
                    key: "ctx-pl-list-open",
                    label: "打开播放列表".into(),
                    shortcut: None,
                    glyph: &LIST,
                    destructive: false,
                    on_press: Box::new(|s, tx| {
                        s.open_home_drawer(crate::HomeDrawer::Playlist, tx);
                    }),
                });
            }
            if let Some(idx) = *playlist_idx
                && let Some(pl) = s.library.playlists.get(idx)
            {
                let pl_name = pl.name.clone();
                rows.push(MenuRow::Action {
                    key: "ctx-pl-list-edit",
                    label: "编辑播放列表".into(),
                    shortcut: None,
                    glyph: &EDIT,
                    destructive: false,
                    on_press: Box::new(move |s, tx| {
                        s.edit_playlist_modal(idx, tx);
                    }),
                });
                rows.push(MenuRow::Action {
                    key: "ctx-pl-list-refresh",
                    label: "刷新当前列表".into(),
                    shortcut: None,
                    glyph: &REFRESH,
                    destructive: false,
                    on_press: Box::new(|s, tx| {
                        s.library.rescan();
                        s.covers.clear();
                        s.hover.clear();
                        s.message("已重新扫描播放列表", tx);
                        tx.animated();
                    }),
                });
                rows.push(MenuRow::Action {
                    key: "ctx-pl-list-new",
                    label: "新建播放列表…".into(),
                    shortcut: None,
                    glyph: &PLUS,
                    destructive: false,
                    on_press: Box::new(|s, tx| s.open_playlist_modal(tx)),
                });
                rows.push(MenuRow::Divider);
                rows.push(MenuRow::Action {
                    key: "ctx-pl-list-delete",
                    label: "移除此播放列表".into(),
                    shortcut: None,
                    glyph: &CLOSE,
                    destructive: true,
                    on_press: Box::new(move |s, tx| {
                        s.library.remove_playlist(idx);
                        s.source_menu = false;
                        s.message(format!("已移除播放列表「{pl_name}」"), tx);
                        tx.animated();
                    }),
                });
            } else {
                rows.push(MenuRow::Action {
                    key: "ctx-pl-list-new",
                    label: "新建播放列表…".into(),
                    shortcut: None,
                    glyph: &PLUS,
                    destructive: false,
                    on_press: Box::new(|s, tx| s.open_playlist_modal(tx)),
                });
            }
            rows
        }
        ContextMenuKind::Media {
            path,
            playlist_idx,
            queue_idx,
            is_recent,
        } => {
            let is_stream = library::is_stream_url(path);
            let p_play = path.clone();
            let p_action = path.clone();
            let pl_idx = *playlist_idx;
            let q_idx = *queue_idx;
            let file_name = library::file_label(path);
            let mut rows = vec![
                MenuRow::Action {
                    key: "ctx-media-play",
                    label: "立即播放".into(),
                    shortcut: None,
                    glyph: &CTX_PLAY,
                    destructive: false,
                    on_press: Box::new(move |s, tx| {
                        if let Some(qi) = q_idx {
                            s.open_queue_index(qi, None, tx);
                        } else {
                            s.open_from_search_media(p_play.clone(), pl_idx, tx);
                        }
                    }),
                },
                MenuRow::Divider,
            ];
            if is_stream {
                let url_str = p_action.to_string_lossy().into_owned();
                rows.push(MenuRow::Action {
                    key: "ctx-media-copy-url",
                    label: "复制流媒体链接".into(),
                    shortcut: None,
                    glyph: &GLOBE,
                    destructive: false,
                    on_press: Box::new(move |s, tx| {
                        tx.copy(url_str.clone());
                        s.message("已复制流媒体链接", tx);
                        tx.animated();
                    }),
                });
            } else {
                rows.push(MenuRow::Action {
                    key: "ctx-media-reveal",
                    label: "在资源管理器中显示".into(),
                    shortcut: None,
                    glyph: &FOLDER,
                    destructive: false,
                    on_press: Box::new(move |s, tx| {
                        if reveal_in_explorer(&p_action) {
                            s.message("已在资源管理器中定位文件", tx);
                        } else {
                            s.message("文件不存在或已被移动", tx);
                        }
                        tx.animated();
                    }),
                });
            }
            rows.push(MenuRow::Action {
                key: "ctx-media-copy-name",
                label: "复制文件名称".into(),
                shortcut: None,
                glyph: &FILE_PLUS,
                destructive: false,
                on_press: Box::new(move |s, tx| {
                    tx.copy(file_name.clone());
                    s.message("已复制文件名称", tx);
                    tx.animated();
                }),
            });
            if let Some(qi) = q_idx {
                rows.push(MenuRow::Divider);
                rows.push(MenuRow::Action {
                    key: "ctx-media-remove-queue",
                    label: "从播放队列移除".into(),
                    shortcut: None,
                    glyph: &CLOSE,
                    destructive: true,
                    on_press: Box::new(move |s, tx| {
                        s.remove_from_queue(qi, tx);
                    }),
                });
            } else if *is_recent {
                let p_remove = path.clone();
                rows.push(MenuRow::Divider);
                rows.push(MenuRow::Action {
                    key: "ctx-media-remove-recent",
                    label: "从最近播放移除".into(),
                    shortcut: None,
                    glyph: &CLOSE,
                    destructive: true,
                    on_press: Box::new(move |s, tx| {
                        if s.library.remove_recent(&p_remove) {
                            s.covers.clear();
                            s.hover.clear();
                            s.message("已从最近播放记录中移除", tx);
                            tx.animated();
                        }
                    }),
                });
            } else if let Some(idx) = pl_idx {
                let p_remove = path.clone();
                rows.push(MenuRow::Divider);
                rows.push(MenuRow::Action {
                    key: "ctx-media-remove-playlist",
                    label: "从播放列表移除".into(),
                    shortcut: None,
                    glyph: &CLOSE,
                    destructive: true,
                    on_press: Box::new(move |s, tx| {
                        if s.library.remove_from_playlist(idx, &p_remove) {
                            s.covers.clear();
                            s.hover.clear();
                            s.message("已从播放列表中移除", tx);
                            tx.animated();
                        }
                    }),
                });
            }
            rows
        }
        ContextMenuKind::Playlist { index, name } => {
            let idx = *index;
            let pl_name = name.clone();
            vec![
                MenuRow::Action {
                    key: "ctx-pl-open",
                    label: "打开播放列表".into(),
                    shortcut: None,
                    glyph: &LIST,
                    destructive: false,
                    on_press: Box::new(move |s, tx| {
                        s.select_home_source(library::HomeSource::Playlist(idx));
                        if s.showing_home() {
                            s.open_home_drawer(crate::HomeDrawer::Playlist, tx);
                        } else {
                            s.select_sidebar_source(sidebar::SidebarSource::Playlist(idx), tx);
                        }
                    }),
                },
                MenuRow::Action {
                    key: "ctx-pl-edit",
                    label: "编辑播放列表".into(),
                    shortcut: None,
                    glyph: &EDIT,
                    destructive: false,
                    on_press: Box::new(move |s, tx| {
                        s.edit_playlist_modal(idx, tx);
                    }),
                },
                MenuRow::Divider,
                MenuRow::Action {
                    key: "ctx-pl-delete",
                    label: "删除播放列表".into(),
                    shortcut: None,
                    glyph: &CLOSE,
                    destructive: true,
                    on_press: Box::new(move |s, tx| {
                        s.library.remove_playlist(idx);
                        s.source_menu = false;
                        s.message(format!("已删除播放列表「{pl_name}」"), tx);
                        tx.animated();
                    }),
                },
            ]
        }
    }
}

pub(super) fn view(host: El, s: &Player, w: f32, h: f32, full: bool, theme: Theme) -> El {
    let Some(menu) = s.context_menu.as_ref() else {
        return host;
    };
    let rows = build_rows(s, &menu.kind, full);
    if rows.is_empty() {
        return host;
    }

    let ls = theme.layout_scale().clamp(0.95, 1.12);
    let accent = theme.highlight();
    let pad = 6.0_f32;
    let menu_w = match menu.kind {
        ContextMenuKind::Stage => (246. * ls).round(),
        ContextMenuKind::Pip => (194. * ls).round(),
        _ => (224. * ls).round(),
    }
    .min((w - 20.).max(168.));
    let opt_w = menu_w - pad * 2.;
    let row_h = (30. * ls).round();
    let speed_h = (32. * ls).round();
    let div_h = 9.0_f32;
    let gap = 2.0_f32;

    // Precompute vertical offset of every clickable action row for our sliding hover plate.
    let mut y_cursor = 0.0_f32;
    let mut action_rects: Vec<(usize, f32)> = Vec::new();
    for (idx, r) in rows.iter().enumerate() {
        if idx > 0 {
            y_cursor += gap;
        }
        let rh = match r {
            MenuRow::Action { .. } => {
                action_rects.push((action_rects.len(), y_cursor));
                row_h
            }
            MenuRow::SpeedBar => speed_h,
            MenuRow::Divider => div_h,
        };
        y_cursor += rh;
    }
    let list_h = y_cursor;
    let menu_h = list_h + pad * 2.;
    let menu_r = tokens::RADIUS_LG;
    let item_r = tokens::concentric(menu_r, pad);
    let edge = tokens::SPACE_2_5;

    // Smart cursor-anchored placement with automatic flip at right & bottom window edges.
    let flip_x = menu.x + 2. + menu_w > w - edge && menu.x - 2. - menu_w >= edge;
    let flip_y = menu.y + 2. + menu_h > h - edge && menu.y - 2. - menu_h >= edge;
    let raw_x = if flip_x { menu.x - 2. - menu_w } else { menu.x + 2. };
    let raw_y = if flip_y { menu.y - 2. - menu_h } else { menu.y + 2. };
    let x = raw_x.clamp(edge, (w - menu_w - edge).max(edge)).floor();
    let y = raw_y.clamp(edge, (h - menu_h - edge).max(edge)).floor();

    // Directional spring entrance vector blooming right out of the user's cursor tip!
    let enter_ox = if flip_x { 8.0 } else { -8.0 };
    let enter_oy = if flip_y { 8.0 } else { -8.0 };

    let dark_stage = !s.showing_home();
    let fg = if dark_stage { white() } else { theme.fg };
    let danger_fg = tokens::semantic_coral(!dark_stage && theme.light);
    let div_col = fg.alpha(if dark_stage { 0.075 } else { 0.068 });

    let mut list_wrap = el()
        .absolute(pad, pad)
        .size(opt_w, list_h)
        .on_hover_change(|s: &mut Player, over, tx| {
            if !over {
                s.hover.leave_group(HoverGroup::ContextMenu, tx);
            }
        });

    if let Some(h_idx) = s.hover.index(HoverGroup::ContextMenu)
        && let Some((_, hy)) = action_rects.get(h_idx).copied()
    {
        list_wrap = list_wrap.child(sliding_plate(
            "ctx-menu-hover",
            [0., hy, opt_w, row_h],
            item_r,
            fg.alpha(if dark_stage { 0.12 } else if theme.light { 0.065 } else { 0.11 }),
            theme,
        ));
    }

    let mut items_col = col().size(opt_w, list_h).gap(gap);
    let mut action_idx = 0usize;
    for row_kind in rows {
        match row_kind {
            MenuRow::Divider => {
                items_col = items_col.child(
                    el().size(opt_w, div_h)
                        .center_y()
                        .px(10.)
                        .child(el().size(opt_w - 20., tokens::HAIRLINE).fill(div_col)),
                );
            }
            MenuRow::SpeedBar => {
                let speeds: [(&str, f64); 5] = [
                    ("0.75×", 0.75),
                    ("1×", 1.0),
                    ("1.25×", 1.25),
                    ("1.5×", 1.5),
                    ("2×", 2.0),
                ];
                let cell_gap = 3.0_f32;
                let cell_w = ((opt_w - cell_gap * 4.) / 5.).floor();
                let mut strip = row()
                    .key("ctx-speed-strip")
                    .size(opt_w, speed_h)
                    .gap(cell_gap)
                    .center_y()
                    .px(2.);
                for (i, (lbl, spd)) in speeds.into_iter().enumerate() {
                    let active = (s.media.speed - spd).abs() < 0.03;
                    strip = strip.child(
                        el().key(format!("ctx-speed-{i}"))
                            .role("menuitem")
                            .label(format!("播放倍速 {lbl}"))
                            .focusable(true)
                            .focus_ring(1.5, 0., accent)
                            .size(cell_w, speed_h - 4.)
                            .radius(8.)
                            .continuous_corners()
                            .center()
                            .cursor(Cursor::Pointer)
                            .fill(if active {
                                accent.alpha(if dark_stage { 0.28 } else { 0.16 })
                            } else {
                                fg.alpha(if dark_stage { 0.06 } else { 0.045 })
                            })
                            .hover(fg.alpha(if dark_stage { 0.14 } else { 0.09 }))
                            .press_scale(0.95)
                            .on_press(move |s: &mut Player, tx: &mut Tx| {
                                s.close_context_menu(tx);
                                s.set_speed(spd, tx);
                                tx.animated();
                            })
                            .child(
                                styled_text(
                                    lbl,
                                    if active {
                                        theme.ty_caption().features("'tnum' 1")
                                    } else {
                                        theme.ty_caption().features("'tnum' 1")
                                    },
                                )
                                .color(if active { accent } else { fg.alpha(0.84) }),
                            ),
                    );
                }
                items_col = items_col.child(strip);
            }
            MenuRow::Action {
                key,
                label,
                shortcut,
                glyph,
                destructive,
                on_press,
            } => {
                let hover_i = action_idx;
                action_idx += 1;
                let text_col = if destructive { danger_fg } else { fg.alpha(0.92) };
                let icon_col = if destructive { danger_fg } else { fg.alpha(0.68) };
                let shortcut_w = shortcut.map_or(0., |_| 48.);
                let label_w = (opt_w - 44. - shortcut_w).max(80.);

                let mut left = row()
                    .gap(9.)
                    .center_y()
                    .child(icon(glyph, 13.5).color(icon_col))
                    .child(
                        styled_text(label.clone(), theme.ty_sub())
                            .color(text_col)
                            .max_w(label_w)
                            .truncate_fade(),
                    );
                if shortcut.is_none() {
                    left = left.w((opt_w - 20.).max(80.));
                }

                let mut item_row = row()
                    .key(key)
                    .role("menuitem")
                    .label(label)
                    .focusable(true)
                    .focus_ring(1.5, 0., accent)
                    .size(opt_w, row_h)
                    .px(10.)
                    .gap(6.)
                    .center_y()
                    .justify_between()
                    .radius(9.)
                    .continuous_corners()
                    .cursor(Cursor::Pointer)
                    .press(fg.alpha(0.14))
                    .press_scale(0.975)
                    .on_hover_change(move |s: &mut Player, over, tx| {
                        if over {
                            s.hover.enter(HoverGroup::ContextMenu, hover_i, tx);
                        }
                    })
                    .on_press(move |s: &mut Player, tx: &mut Tx| {
                        s.close_context_menu(tx);
                        on_press(s, tx);
                    })
                    .child(left);
                if let Some(sc) = shortcut {
                    item_row = item_row.child(
                        styled_text(sc, theme.ty_caption().features("'tnum' 1"))
                            .color(fg.alpha(0.44)),
                    );
                }
                items_col = items_col.child(item_row);
            }
        }
    }

    let mut card = el()
        .key("context-menu")
        .role("menu")
        .label("右键菜单")
        .absolute(x, y)
        .size(menu_w, menu_h)
        .radius(menu_r)
        .continuous_corners()
        .shadow(
            12.,
            32.,
            Color::BLACK.alpha(if dark_stage || !theme.light { 0.48 } else { 0.16 }),
        )
        .on_press(|_: &mut Player| {})
        .on_secondary_press(|_: &mut Player, _, _| {})
        .child(list_wrap.child(items_col));

    if theme.glass {
        card = transport::liquid_glass_on(
            card,
            menu_r,
            if dark_stage {
                transport::GlassMode::Regular
            } else {
                transport::GlassMode::AdaptiveRegular
            },
            theme,
            None,
        );
    } else {
        card = card
            .fill(if dark_stage || !theme.light {
                Color::srgb(0x1f222a)
            } else {
                Color::srgb(0xffffff)
            })
            .border(1., fg.alpha(if theme.high_contrast { 0.28 } else { 0.14 }));
    }

    if theme.motion {
        card = card
            .frame_motion(Curve::Spring(Spring::new(0.24, 0.14)))
            .transition(
                Transition::scale(0.92)
                    .combined(Transition::offset(enter_ox, enter_oy))
                    .combined(Transition::opacity()),
            )
            .transition_motion(
                Curve::Spring(Spring::new(0.24, 0.18)),
                Curve::tween(0.08, Easing::EASE_OUT),
            )
            .transition_opacity_motion(
                Curve::tween(0.14, Easing::EASE_OUT),
                Curve::tween(0.08, Easing::EASE_OUT),
            );
    } else {
        card = card.transition(Transition::none()).mount_whole();
    }

    // Keep the click-catcher scrim separate with `Transition::none()` inside the persistent
    // `context-menu-host` so Rune never wraps the glass menu in an isolated retiring group layer.
    let scrim = el()
        .key("context-menu-scrim")
        .absolute(0., 0.)
        .size(w, h)
        .transition(Transition::none())
        .modal_secondary_repost(true)
        .on_press(|s: &mut Player, tx: &mut Tx| {
            s.close_context_menu(tx);
        })
        .on_wheel(|s: &mut Player, _, tx| {
            s.close_context_menu(tx);
            true
        });

    host.child(scrim).child(card)
}
