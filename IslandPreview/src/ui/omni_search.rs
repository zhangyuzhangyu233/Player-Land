//! Experimental "一切皆可搜 (Search Everything)" unified Omnibox engine for Player Land Home.
//!
//! Searches across all domains in-memory with zero per-keystroke disk I/O:
//! 1. Direct stream URL (`http/https/rtsp/rtmp`) or existing local media file / folder path
//! 2. Active background playback ("正在播放")
//! 3. All media across Recent history AND every Playlist (`Library::playlist_items`, deduplicated)
//! 4. All Playlists (opens that playlist drawer)
//! 5. All 26 Settings items (`appearance::search_settings`)
//! 6. Quick Commands (open file, new playlist, theme/glass/motion toggles, check updates, bg controls)

use super::*;
use crate::library;
use crate::{HomeDrawer, SettingsTab};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SearchScope {
    #[default]
    All,
    Media,
    Playlists,
    Settings,
    Commands,
}

impl SearchScope {
    pub(super) const ALL: [Self; 5] = [
        Self::All,
        Self::Media,
        Self::Playlists,
        Self::Settings,
        Self::Commands,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::All => "全部",
            Self::Media => "媒体",
            Self::Playlists => "播放列表",
            Self::Settings => "设置",
            Self::Commands => "指令",
        }
    }

    pub(super) fn key(self) -> &'static str {
        match self {
            Self::All => "omni-scope-all",
            Self::Media => "omni-scope-media",
            Self::Playlists => "omni-scope-playlists",
            Self::Settings => "omni-scope-settings",
            Self::Commands => "omni-scope-commands",
        }
    }

    pub(super) fn index(self) -> usize {
        match self {
            Self::All => 0,
            Self::Media => 1,
            Self::Playlists => 2,
            Self::Settings => 3,
            Self::Commands => 4,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OmniCommand {
    OpenFile,
    NewPlaylist,
    OpenRecent,
    OpenPlaylists,
    OpenSettings,
    OpenHelp,
    ToggleScheme,
    ToggleGlass,
    ToggleMotion,
    CheckUpdates,
    ToggleBgPlayback,
    ResumeBgStage,
    StopBgPlayback,
}

#[derive(Clone, Debug)]
pub(super) enum OmniHitKind {
    DirectStream(PathBuf),
    DirectLocalFile(PathBuf),
    DirectLocalFolder(PathBuf),
    NowPlaying,
    Media {
        path: PathBuf,
        playlist_idx: Option<usize>,
        progress: Option<f32>,
    },
    Playlist(usize),
    Setting {
        tab: SettingsTab,
        index: usize,
        title: &'static str,
    },
    Command(OmniCommand),
}

#[derive(Clone, Debug)]
pub(super) struct OmniHit {
    pub(super) scope: SearchScope,
    pub(super) title: String,
    pub(super) subtitle: String,
    pub(super) badge: &'static str,
    pub(super) score: i32,
    pub(super) kind: OmniHitKind,
}

pub(super) struct QueryBundle {
    pub(super) hits: Vec<OmniHit>,
    pub(super) counts: [usize; 5],
}

/// Lightweight snapshot of the user's library for zero-lock Search Everything inside
/// the floating native desktop Music Island overlay.
#[derive(Clone, Default)]
pub(crate) struct OmniCatalog {
    tags: std::sync::Arc<crate::voice::MediaTags>,
    experimental_mode: bool,
    recent: Vec<(PathBuf, f64, f64)>,
    playlists: Vec<(String, usize, Vec<(PathBuf, String, u64, bool)>)>,
}

impl OmniCatalog {
    pub(crate) fn from_library(
        lib: &library::Library,
        tags: std::sync::Arc<crate::voice::MediaTags>,
        experimental_mode: bool,
    ) -> Self {
        let recent = lib
            .recent
            .iter()
            .map(|r| (r.path.clone(), r.time, r.duration))
            .collect();
        let playlists = lib
            .playlists
            .iter()
            .enumerate()
            .map(|(idx, pl)| {
                let items = lib
                    .media_for_playlist(idx)
                    .iter()
                    .map(|m| (m.path.clone(), m.name.clone(), m.size, m.is_stream))
                    .collect();
                (pl.name.clone(), pl.source_count(), items)
            })
            .collect();
        Self {
            recent,
            playlists,
            tags,
            experimental_mode,
        }
    }
}

pub(super) fn query_catalog(cat: &OmniCatalog, raw_query: &str) -> Vec<OmniHit> {
    let trimmed = raw_query.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let full_lower = trimmed.to_lowercase();
    let words: Vec<&str> = full_lower.split_whitespace().collect();
    let mut all: Vec<OmniHit> = Vec::new();

    if library::is_stream_url_str(trimmed) {
        all.push(OmniHit {
            scope: SearchScope::Media,
            title: library::stream_label(trimmed),
            subtitle: format!("直连播放网络流 · {}", library::stream_host(trimmed)),
            badge: "直连流",
            score: 1200,
            kind: OmniHitKind::DirectStream(PathBuf::from(trimmed)),
        });
    } else {
        let unquoted = trimmed.trim_matches('"').trim();
        if (unquoted.contains('\\') || unquoted.contains('/')) && !unquoted.is_empty() {
            let p = Path::new(unquoted);
            if p.exists() {
                if p.is_dir() {
                    all.push(OmniHit {
                        scope: SearchScope::Playlists,
                        title: library::file_label(p),
                        subtitle: format!("导入本地文件夹 · {}", p.display()),
                        badge: "本地目录",
                        score: 1180,
                        kind: OmniHitKind::DirectLocalFolder(p.to_path_buf()),
                    });
                } else if library::validate_media(p).is_ok() {
                    all.push(OmniHit {
                        scope: SearchScope::Media,
                        title: library::file_label(p),
                        subtitle: format!("立即播放 · {}", library::parent_label(p)),
                        badge: "本地文件",
                        score: 1190,
                        kind: OmniHitKind::DirectLocalFile(p.to_path_buf()),
                    });
                }
            }
        }
    }

    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    for (path, time, duration) in &cat.recent {
        let title = library::file_label(path);
        let parent = library::parent_label(path);
        let is_stream = library::is_stream_url(path);
        let is_audio = library::is_audio(path);
        let kind_tags = if is_stream {
            "网络 流媒体 stream"
        } else if is_audio {
            "音频 音乐 歌曲 music audio"
        } else {
            "视频 影片 电影 video movie"
        };
        let hay = format!("{title} {parent} {} 最近播放 {kind_tags} {}", path.display(), cat.tags.search(path));
        if let Some(base) = match_score(&hay, &title, &full_lower, &words) {
            let subtitle = if *duration > 0. {
                format!("最近播放 · {} / {}", clock(*time), clock(*duration))
            } else if !parent.is_empty() {
                format!("最近播放 · {parent}")
            } else {
                "最近播放".into()
            };
            seen.insert(path_dedup_key(path));
            all.push(OmniHit {
                scope: SearchScope::Media,
                title,
                subtitle,
                badge: if is_stream {
                    "流媒体"
                } else if is_audio {
                    "音乐"
                } else {
                    "视频"
                },
                score: base + 120,
                kind: OmniHitKind::Media {
                    path: path.clone(),
                    playlist_idx: None,
                    progress: (*duration > 0.).then_some((*time / *duration) as f32),
                },
            });
        }
    }

    for (pl_idx, (pl_name, _, items)) in cat.playlists.iter().enumerate() {
        for (path, name, size, is_stream) in items {
            let dedup_key = path_dedup_key(path);
            if seen.contains(&dedup_key) {
                continue;
            }
            let is_audio = library::is_audio(path);
            let kind_tags = if *is_stream {
                "网络 流媒体 stream"
            } else if is_audio {
                "音频 音乐 歌曲 music audio"
            } else {
                "视频 影片 电影 video movie"
            };
            let hay = format!("{name} {pl_name} {} {kind_tags} {}", path.display(), cat.tags.search(path));
            if let Some(base) = match_score(&hay, name, &full_lower, &words) {
                let extra = if *is_stream {
                    library::parent_label(path)
                } else {
                    library::format_size(*size)
                };
                seen.insert(dedup_key);
                all.push(OmniHit {
                    scope: SearchScope::Media,
                    title: name.clone(),
                    subtitle: if extra.is_empty() {
                        format!("播放列表 · {pl_name}")
                    } else {
                        format!("播放列表 · {pl_name} · {extra}")
                    },
                    badge: if *is_stream {
                        "流媒体"
                    } else if is_audio {
                        "音乐"
                    } else {
                        "视频"
                    },
                    score: base + 100,
                    kind: OmniHitKind::Media {
                        path: path.clone(),
                        playlist_idx: Some(pl_idx),
                        progress: None,
                    },
                });
            }
        }
    }

    for (pl_idx, (pl_name, src_count, items)) in cat.playlists.iter().enumerate() {
        let hay = format!("{pl_name} 播放列表 playlist 列表");
        if let Some(base) = match_score(&hay, pl_name, &full_lower, &words) {
            all.push(OmniHit {
                scope: SearchScope::Playlists,
                title: pl_name.clone(),
                subtitle: format!("{src_count} 个来源 · {} 个媒体", items.len()),
                badge: "播放列表",
                score: base + 95,
                kind: OmniHitKind::Playlist(pl_idx),
            });
        }
    }

    for hit in appearance::search_settings(trimmed, cat.experimental_mode) {
        let title_lower = hit.title.to_lowercase();
        let mut score = 185;
        if title_lower == full_lower {
            score += 180;
        } else if title_lower.starts_with(&full_lower) {
            score += 95;
        } else if title_lower.contains(&full_lower) {
            score += 55;
        }
        all.push(OmniHit {
            scope: SearchScope::Settings,
            title: hit.title.into(),
            subtitle: format!("设置 · {}", hit.tab_title),
            badge: "设置",
            score,
            kind: OmniHitKind::Setting {
                tab: hit.tab,
                index: hit.index,
                title: hit.title,
            },
        });
    }

    for def in &COMMANDS {
        if def.requires_bg {
            continue;
        }
        let hay = format!("{} {} {}", def.title, def.subtitle, def.keywords);
        if let Some(base) = match_score(&hay, def.title, &full_lower, &words) {
            all.push(OmniHit {
                scope: SearchScope::Commands,
                title: def.title.into(),
                subtitle: def.subtitle.into(),
                badge: "指令",
                score: base + 70,
                kind: OmniHitKind::Command(def.cmd),
            });
        }
    }

    all.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| scope_priority(a.scope).cmp(&scope_priority(b.scope)))
            .then_with(|| a.title.cmp(&b.title))
    });
    all.into_iter().take(24).collect()
}

/// Executes a Search Everything hit triggered from the floating Desktop Music Island.
/// Media plays seamlessly (staying in the island if audio, or opening video), while Settings /
/// Playlists / File commands bring the main window forward cleanly first.
pub(super) fn execute_from_overlay(s: &mut Player, kind: OmniHitKind, tx: &mut Tx) {
    let needs_window = matches!(
        kind,
        OmniHitKind::DirectLocalFolder(_)
            | OmniHitKind::Playlist(_)
            | OmniHitKind::Setting { .. }
            | OmniHitKind::Command(
                OmniCommand::OpenFile
                    | OmniCommand::NewPlaylist
                    | OmniCommand::OpenRecent
                    | OmniCommand::OpenPlaylists
                    | OmniCommand::OpenSettings
                    | OmniCommand::OpenHelp
            )
    );
    if needs_window && s.is_mini() {
        s.exit_mini(tx);
    }
    execute_hit(s, kind, tx);
}

fn path_dedup_key(path: &Path) -> String {
    let raw = path.to_string_lossy();
    if cfg!(windows) {
        raw.replace('/', "\\").to_ascii_lowercase()
    } else {
        raw.into_owned()
    }
}

fn match_score(haystack: &str, title: &str, full_lower: &str, words: &[&str]) -> Option<i32> {
    if words.is_empty() {
        return None;
    }
    let hay_lower = haystack.to_lowercase();
    if !words.iter().all(|w| hay_lower.contains(w)) {
        return None;
    }
    let title_lower = title.to_lowercase();
    let mut score = 100;
    if title_lower == full_lower {
        score += 180;
    } else if title_lower.starts_with(full_lower) {
        score += 105;
    } else if title_lower.contains(full_lower) {
        score += 65;
    } else if words.iter().all(|w| title_lower.contains(w)) {
        score += 40;
    }
    score -= (title.chars().count().min(80) as i32) / 4;
    Some(score)
}

fn scope_priority(scope: SearchScope) -> u8 {
    match scope {
        SearchScope::Media => 0,
        SearchScope::Playlists => 1,
        SearchScope::Settings => 2,
        SearchScope::Commands => 3,
        SearchScope::All => 4,
    }
}

struct CmdDef {
    cmd: OmniCommand,
    title: &'static str,
    subtitle: &'static str,
    keywords: &'static str,
    requires_bg: bool,
}

const COMMANDS: [CmdDef; 13] = [
    CmdDef {
        cmd: OmniCommand::OpenFile,
        title: "打开本地视频或音频",
        subtitle: "选择本地媒体文件立即播放",
        keywords: "打开 文件 视频 音频 播放 浏览 open file media video audio browse",
        requires_bg: false,
    },
    CmdDef {
        cmd: OmniCommand::NewPlaylist,
        title: "新建播放列表",
        subtitle: "混合关联本地文件夹、单曲与流媒体链接",
        keywords: "新建 创建 添加 播放列表 文件夹 流媒体 new create playlist folder stream",
        requires_bg: false,
    },
    CmdDef {
        cmd: OmniCommand::OpenRecent,
        title: "打开最近播放",
        subtitle: "查看与继续播放历史记录",
        keywords: "最近 历史 播放记录 recent history",
        requires_bg: false,
    },
    CmdDef {
        cmd: OmniCommand::OpenPlaylists,
        title: "打开播放列表",
        subtitle: "浏览全部已保存的播放列表",
        keywords: "播放列表 媒体库 列表 playlists library",
        requires_bg: false,
    },
    CmdDef {
        cmd: OmniCommand::OpenSettings,
        title: "打开设置中心",
        subtitle: "外观、液态玻璃调参、播放岛、均衡器与实验性功能",
        keywords: "设置 偏好 配置 选项 settings preferences config",
        requires_bg: false,
    },
    CmdDef {
        cmd: OmniCommand::OpenHelp,
        title: "查看快捷键与帮助",
        subtitle: "全部键盘快捷键与播放操作说明",
        keywords: "快捷键 帮助 指南 按键 shortcut keys help",
        requires_bg: false,
    },
    CmdDef {
        cmd: OmniCommand::ToggleScheme,
        title: "切换浅色 / 深色主题",
        subtitle: "在明亮与暗夜视觉之间立即切换",
        keywords: "切换 主题 深色 浅色 暗黑 明亮 夜间 dark light theme scheme",
        requires_bg: false,
    },
    CmdDef {
        cmd: OmniCommand::ToggleGlass,
        title: "切换液态玻璃材质",
        subtitle: "开关窗口、搜索框与播放岛的 Liquid Glass 折射效果",
        keywords: "切换 液态玻璃 透明 磨砂 玻璃 材质 liquid glass blur",
        requires_bg: false,
    },
    CmdDef {
        cmd: OmniCommand::ToggleMotion,
        title: "切换界面动效",
        subtitle: "开启或减弱弹性弹簧动画与音乐流光",
        keywords: "切换 动效 动画 弹簧 流光 motion animation",
        requires_bg: false,
    },
    CmdDef {
        cmd: OmniCommand::CheckUpdates,
        title: "检查应用更新",
        subtitle: "查询 Player Land 最新版本",
        keywords: "更新 检查 升级 版本 update upgrade version",
        requires_bg: false,
    },
    CmdDef {
        cmd: OmniCommand::ResumeBgStage,
        title: "返回正在播放页面",
        subtitle: "从后台播放岛无缝切回全屏播放舞台",
        keywords: "返回 正在播放 后台 舞台 恢复 resume stage now playing back",
        requires_bg: true,
    },
    CmdDef {
        cmd: OmniCommand::ToggleBgPlayback,
        title: "播放 / 暂停当前后台媒体",
        subtitle: "快速控制底部后台播放岛",
        keywords: "播放 暂停 继续 后台 play pause toggle background",
        requires_bg: true,
    },
    CmdDef {
        cmd: OmniCommand::StopBgPlayback,
        title: "停止并关闭后台播放",
        subtitle: "结束当前媒体播放并收起后台播放岛",
        keywords: "停止 关闭 结束 退出 后台 stop close background",
        requires_bg: true,
    },
];

pub(super) fn query_bundle(s: &Player, raw_query: &str, scope: SearchScope) -> QueryBundle {
    let trimmed = raw_query.trim();
    if trimmed.is_empty() {
        return QueryBundle {
            hits: Vec::new(),
            counts: [0; 5],
        };
    }

    let full_lower = trimmed.to_lowercase();
    let words: Vec<&str> = full_lower.split_whitespace().collect();
    let mut all: Vec<OmniHit> = Vec::new();

    // 1. Direct URL or existing local path instant action (highest priority).
    if library::is_stream_url_str(trimmed) {
        let label = library::stream_label(trimmed);
        let host = library::stream_host(trimmed);
        all.push(OmniHit {
            scope: SearchScope::Media,
            title: label,
            subtitle: format!("直连播放网络流 · {host}"),
            badge: "直连流",
            score: 1200,
            kind: OmniHitKind::DirectStream(PathBuf::from(trimmed)),
        });
    } else {
        let unquoted = trimmed.trim_matches('"').trim();
        if (unquoted.contains('\\') || unquoted.contains('/')) && !unquoted.is_empty() {
            let p = Path::new(unquoted);
            if p.exists() {
                if p.is_dir() {
                    all.push(OmniHit {
                        scope: SearchScope::Playlists,
                        title: library::file_label(p),
                        subtitle: format!("导入本地文件夹为播放列表 · {}", p.display()),
                        badge: "本地目录",
                        score: 1180,
                        kind: OmniHitKind::DirectLocalFolder(p.to_path_buf()),
                    });
                } else if library::validate_media(p).is_ok() {
                    all.push(OmniHit {
                        scope: SearchScope::Media,
                        title: library::file_label(p),
                        subtitle: format!("立即播放本地文件 · {}", library::parent_label(p)),
                        badge: "本地文件",
                        score: 1190,
                        kind: OmniHitKind::DirectLocalFile(p.to_path_buf()),
                    });
                }
            }
        }
    }

    // 2. Active background playback ("正在播放").
    if s.has_background_playback() {
        let (title, artist) = if s.is_audio_media() {
            s.audio_title_artist()
        } else {
            (s.name(), None)
        };
        let display = match &artist {
            Some(a) => format!("{title} · {a}"),
            None => title.clone(),
        };
        let hay = format!("{display} 正在播放 后台 播放中 now playing background");
        if let Some(base) = match_score(&hay, &display, &full_lower, &words) {
            all.push(OmniHit {
                scope: SearchScope::Media,
                title: display,
                subtitle: if s.media.playing() {
                    "后台播放中 · 点击回到播放页".into()
                } else {
                    "后台已暂停 · 点击回到播放页".into()
                },
                badge: "正在播放",
                score: base + 420,
                kind: OmniHitKind::NowPlaying,
            });
        }
    }

    // 3. Cross-library media: Recent + ALL Playlists (O(1) deduplicated).
    let mut seen_paths: std::collections::HashSet<String> = std::collections::HashSet::new();
    for item in &s.library.recent {
        let title = library::file_label(&item.path);
        let parent = library::parent_label(&item.path);
        let is_stream = library::is_stream_url(&item.path);
        let is_audio = library::is_audio(&item.path);
        let kind_tags = if is_stream {
            "网络 流媒体 stream"
        } else if is_audio {
            "音频 音乐 歌曲 music audio"
        } else {
            "视频 影片 电影 video movie"
        };
        let hay = format!("{title} {parent} {} 最近播放 {kind_tags} {}", item.path.display(), s.voice.media_tags.search(&item.path));
        if let Some(base) = match_score(&hay, &title, &full_lower, &words) {
            let (subtitle, progress) = if item.duration > 0. {
                (
                    format!("最近播放 · {} / {}", clock(item.time), clock(item.duration)),
                    Some((item.time / item.duration) as f32),
                )
            } else if !parent.is_empty() {
                (format!("最近播放 · {parent}"), None)
            } else {
                ("最近播放".into(), None)
            };
            let badge = if is_stream {
                "流媒体"
            } else if is_audio {
                "音乐"
            } else {
                "视频"
            };
            seen_paths.insert(path_dedup_key(&item.path));
            all.push(OmniHit {
                scope: SearchScope::Media,
                title,
                subtitle,
                badge,
                score: base + 120,
                kind: OmniHitKind::Media {
                    path: item.path.clone(),
                    playlist_idx: None,
                    progress,
                },
            });
        }
    }

    for (pl_idx, pl) in s.library.playlists.iter().enumerate() {
        for item in s.library.media_for_playlist(pl_idx) {
            let dedup_key = path_dedup_key(&item.path);
            if seen_paths.contains(&dedup_key) {
                continue;
            }
            let is_audio = library::is_audio(&item.path);
            let kind_tags = if item.is_stream {
                "网络 流媒体 stream"
            } else if is_audio {
                "音频 音乐 歌曲 music audio"
            } else {
                "视频 影片 电影 video movie"
            };
            let hay = format!(
                "{} {} {} {kind_tags} {}",
                item.name,
                pl.name,
                item.path.display(),
                s.voice.media_tags.search(&item.path)
            );
            if let Some(base) = match_score(&hay, &item.name, &full_lower, &words) {
                let extra = if item.is_stream {
                    library::parent_label(&item.path)
                } else {
                    library::format_size(item.size)
                };
                let subtitle = if extra.is_empty() {
                    format!("播放列表 · {}", pl.name)
                } else {
                    format!("播放列表 · {} · {extra}", pl.name)
                };
                let badge = if item.is_stream {
                    "流媒体"
                } else if is_audio {
                    "音乐"
                } else {
                    "视频"
                };
                seen_paths.insert(dedup_key);
                all.push(OmniHit {
                    scope: SearchScope::Media,
                    title: item.name.clone(),
                    subtitle,
                    badge,
                    score: base + 100,
                    kind: OmniHitKind::Media {
                        path: item.path.clone(),
                        playlist_idx: Some(pl_idx),
                        progress: None,
                    },
                });
            }
        }
    }

    // 4. Playlists themselves.
    for (pl_idx, pl) in s.library.playlists.iter().enumerate() {
        let mut hay = format!("{} 播放列表 playlist 列表", pl.name);
        for f in &pl.folders {
            hay.push(' ');
            hay.push_str(&library::file_label(f));
        }
        if let Some(base) = match_score(&hay, &pl.name, &full_lower, &words) {
            let media_count = s.library.media_for_playlist(pl_idx).len();
            all.push(OmniHit {
                scope: SearchScope::Playlists,
                title: pl.name.clone(),
                subtitle: format!("{} 个来源 · {} 个媒体", pl.source_count(), media_count),
                badge: "播放列表",
                score: base + 95,
                kind: OmniHitKind::Playlist(pl_idx),
            });
        }
    }

    // 5. All Settings items from appearance::catalog (Experimental hidden until unlocked).
    for hit in appearance::search_settings(trimmed, s.settings.experimental_mode) {
        let title_lower = hit.title.to_lowercase();
        let mut score = 185;
        if title_lower == full_lower {
            score += 180;
        } else if title_lower.starts_with(&full_lower) {
            score += 95;
        } else if title_lower.contains(&full_lower) {
            score += 55;
        }
        all.push(OmniHit {
            scope: SearchScope::Settings,
            title: hit.title.into(),
            subtitle: format!("设置 · {}", hit.tab_title),
            badge: "设置",
            score,
            kind: OmniHitKind::Setting {
                tab: hit.tab,
                index: hit.index,
                title: hit.title,
            },
        });
    }

    // 6. Quick Commands.
    let has_bg = s.has_background_playback();
    for def in &COMMANDS {
        if def.requires_bg && !has_bg {
            continue;
        }
        let hay = format!("{} {} {}", def.title, def.subtitle, def.keywords);
        if let Some(base) = match_score(&hay, def.title, &full_lower, &words) {
            all.push(OmniHit {
                scope: SearchScope::Commands,
                title: def.title.into(),
                subtitle: def.subtitle.into(),
                badge: "指令",
                score: base + 70,
                kind: OmniHitKind::Command(def.cmd),
            });
        }
    }

    all.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| scope_priority(a.scope).cmp(&scope_priority(b.scope)))
            .then_with(|| a.title.cmp(&b.title))
    });

    let mut counts = [0usize; 5];
    counts[SearchScope::All.index()] = all.len();
    for hit in &all {
        counts[hit.scope.index()] += 1;
    }

    let hits = if scope == SearchScope::All {
        all.into_iter().take(48).collect()
    } else {
        all.into_iter()
            .filter(|h| h.scope == scope)
            .take(48)
            .collect()
    };

    QueryBundle { hits, counts }
}

pub(super) fn execute_hit(s: &mut Player, kind: OmniHitKind, tx: &mut Tx) {
    match kind {
        OmniHitKind::DirectStream(path)
        | OmniHitKind::DirectLocalFile(path)
        | OmniHitKind::DirectLocalFolder(path) => {
            s.open(path, tx);
        }
        OmniHitKind::NowPlaying => {
            s.resume_stage(tx);
        }
        OmniHitKind::Media {
            path, playlist_idx, ..
        } => {
            s.open_from_search_media(path, playlist_idx, tx);
        }
        OmniHitKind::Playlist(idx) => {
            s.select_home_source(library::HomeSource::Playlist(idx));
            if s.showing_home() {
                s.open_home_drawer(HomeDrawer::Playlist, tx);
            } else {
                s.open_playlist_picker(tx);
            }
        }
        OmniHitKind::Setting { tab, index, title } => {
            s.home_search = rune::TextEdit::default();
            s.home_search_scope = SearchScope::All;
            s.home_search_idx = 0;
            s.omni_overlay = false;
            s.open_settings_item(tab, index, title, tx);
        }
        OmniHitKind::Command(cmd) => {
            s.home_search = rune::TextEdit::default();
            s.home_search_scope = SearchScope::All;
            s.home_search_idx = 0;
            s.omni_overlay = false;
            s.hover.clear();
            match cmd {
                OmniCommand::OpenFile => s.browse(false, tx),
                OmniCommand::NewPlaylist => s.open_playlist_modal(tx),
                OmniCommand::OpenRecent => {
                    if s.showing_home() {
                        s.open_home_drawer(HomeDrawer::Recent, tx);
                    } else {
                        s.select_home_source(library::HomeSource::Recent);
                        s.open_playlist_picker(tx);
                    }
                }
                OmniCommand::OpenPlaylists => {
                    if s.showing_home() {
                        s.open_home_drawer(HomeDrawer::Playlist, tx);
                    } else {
                        if let Some(idx) = s.library.selected_playlist_index() {
                            s.select_home_source(library::HomeSource::Playlist(idx));
                        }
                        s.open_playlist_picker(tx);
                    }
                }
                OmniCommand::OpenSettings => s.appearance(true, tx),
                OmniCommand::OpenHelp => s.open_settings(SettingsTab::Help, tx),
                OmniCommand::ToggleScheme => {
                    let next_scheme = match s.settings.scheme {
                        rune::ColorScheme::Dark => rune::ColorScheme::Light,
                        _ => rune::ColorScheme::Dark,
                    };
                    let mut next = s.settings;
                    next.scheme = next_scheme;
                    s.apply_settings(next, tx);
                    s.message(
                        if next_scheme == rune::ColorScheme::Dark {
                            "已切换至深色主题"
                        } else {
                            "已切换至浅色主题"
                        },
                        tx,
                    );
                    tx.animated();
                }
                OmniCommand::ToggleGlass => {
                    let mut next = s.settings;
                    next.glass = !next.glass;
                    let on = next.glass;
                    s.apply_settings(next, tx);
                    s.message(
                        if on {
                            "已开启液态玻璃材质"
                        } else {
                            "已关闭液态玻璃材质"
                        },
                        tx,
                    );
                    tx.animated();
                }
                OmniCommand::ToggleMotion => {
                    let mut next = s.settings;
                    next.motion = !next.motion;
                    let on = next.motion;
                    s.apply_settings(next, tx);
                    s.message(
                        if on {
                            "已开启界面动效"
                        } else {
                            "已减弱界面动效"
                        },
                        tx,
                    );
                    tx.animated();
                }
                OmniCommand::CheckUpdates => s.check_for_updates(true, tx),
                OmniCommand::ToggleBgPlayback => {
                    s.toggle(tx);
                    tx.animated();
                }
                OmniCommand::ResumeBgStage => s.resume_stage(tx),
                OmniCommand::StopBgPlayback => s.stop_background(tx),
            }
        }
    }
}
