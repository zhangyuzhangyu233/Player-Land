//! A bounded, per-session vocabulary. Only the local recognizer ever sees this data.
use crate::{
    library::{self, Library},
    lyrics::SongQuery,
};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};

const MAX_FILES: usize = 384;
const MAX_TERMS: usize = 1200;
/// Skip redundant `std::fs::metadata()` calls for files already checked within this window.
const TAG_RECHECK_INTERVAL: Duration = Duration::from_secs(60);

/// Built-in "Search Everything" settings & command phrases so voice dictation accurately
/// recognizes Player Land's own controls as well as media files.
const BUILTIN_HOTWORDS: &[&str] = &[
    "液态玻璃",
    "Liquid Glass",
    "均衡器",
    "深色主题",
    "浅色主题",
    "切换主题",
    "播放岛",
    "最近播放",
    "播放列表",
    "新建播放列表",
    "快捷键",
    "歌词动效",
    "语音听写",
    "检查更新",
    "后台播放",
    "界面动效",
];

#[derive(Default)]
pub(crate) struct MediaTags(HashMap<PathBuf, Tag>);

#[derive(Clone)]
struct Tag {
    modified: SystemTime,
    checked_at: Instant,
    title: Option<String>,
    artist: Option<String>,
    search: String,
}

impl MediaTags {
    pub(crate) fn search(&self, path: &Path) -> &str {
        self.0.get(path).map_or("", |t| &t.search)
    }
}

pub(super) struct Sources {
    paths: Vec<PathBuf>,
    playing: Option<SongQuery>,
    previous: Arc<MediaTags>,
}

impl Sources {
    // Only clone a small snapshot on the UI thread. No folder scans or file reads.
    pub(super) fn snapshot(
        library: &Library,
        media: &ktp_core::Snapshot,
        previous: Arc<MediaTags>,
    ) -> Self {
        let current = media.file.as_deref().filter(|p| !library::is_stream_url(p));
        let playing = current
            .filter(|p| library::is_audio(p))
            .map(|p| SongQuery::from_media(p, media.audio.as_ref(), media.duration));
        let mut seen = HashSet::new();
        let paths = current
            .into_iter()
            .chain(library.recent.iter().map(|r| r.path.as_path()))
            .chain(library.playlist_media.iter().map(|m| m.path.as_path()))
            .chain(
                library
                    .playlist_items
                    .iter()
                    .flatten()
                    .map(|m| m.path.as_path()),
            )
            .filter(|p| !library::is_stream_url(p) && library::is_media(p) && seen.insert(*p))
            .take(MAX_FILES)
            .map(Path::to_owned)
            .collect();
        Self {
            paths,
            playing,
            previous,
        }
    }

    pub(super) fn prepare(self) -> (Hotwords, Arc<MediaTags>) {
        let mut words = Hotwords::default();
        let mut tags = MediaTags::default();
        let now = Instant::now();
        let deadline = now + Duration::from_millis(120);
        // Lazy single-COM-init property reader; avoids initializing COM at all if every tag is cached.
        #[cfg(windows)]
        let mut tag_reader: Option<player_land_voice::tags::Reader> = None;

        for (index, path) in self.paths.iter().enumerate() {
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if !library::is_audio(path) {
                words.add(stem);
                if let Some(base) = strip_bracket_suffix(stem) {
                    words.add(base);
                }
                continue;
            }
            // Music downloaded by several clients has an opaque numeric ID before the title.
            let stem = stem
                .split_once('_')
                .filter(|(id, _)| !id.is_empty() && id.bytes().all(|c| c.is_ascii_digit()))
                .map_or(stem, |(_, name)| name);
            let (artist, title) = crate::lyrics::parse_filename(stem);
            words.song(&title, artist.as_deref());

            if index == 0
                && let Some(song) = &self.playing
            {
                words.song(&song.title, song.artist.as_deref());
                tags.insert(
                    path,
                    SystemTime::UNIX_EPOCH,
                    now,
                    Some(song.title.clone()),
                    song.artist.clone(),
                );
                continue;
            }
            if !path.is_absolute() || path.as_os_str().to_string_lossy().starts_with(r"\\") {
                continue;
            }
            let cached = self.previous.0.get(path);
            // Fast path: recently validated cache avoids disk metadata & shell property I/O altogether.
            if let Some(t) = cached
                && now.saturating_duration_since(t.checked_at) < TAG_RECHECK_INTERVAL
            {
                if t.title.is_some() || t.artist.is_some() {
                    words.song(
                        t.title.as_deref().unwrap_or(stem),
                        t.artist.as_deref().or(artist.as_deref()),
                    );
                }
                tags.0.insert(path.clone(), t.clone());
                continue;
            }
            if Instant::now() >= deadline {
                // Preserve any previously cached tag even when the budget expires.
                if let Some(t) = cached {
                    if t.title.is_some() || t.artist.is_some() {
                        words.song(
                            t.title.as_deref().unwrap_or(stem),
                            t.artist.as_deref().or(artist.as_deref()),
                        );
                    }
                    tags.0.insert(path.clone(), t.clone());
                }
                continue;
            }
            let Ok(modified) = std::fs::metadata(path).and_then(|m| m.modified()) else {
                continue;
            };
            let (title, artist_tag) = if let Some(t) = cached.filter(|t| t.modified == modified) {
                (t.title.clone(), t.artist.clone())
            } else {
                #[cfg(windows)]
                {
                    let reader = tag_reader.get_or_insert_with(player_land_voice::tags::Reader::new);
                    reader.read(path).unwrap_or_default()
                }
                #[cfg(not(windows))]
                {
                    (None, None)
                }
            };
            if title.is_some() || artist_tag.is_some() {
                words.song(
                    title.as_deref().unwrap_or(stem),
                    artist_tag.as_deref().or(artist.as_deref()),
                );
            }
            tags.insert(path, modified, now, title, artist_tag);
        }

        // Register built-in Everything Search terms after user media so songs keep priority
        // while settings & commands remain voice-searchable too.
        for &term in BUILTIN_HOTWORDS {
            words.add(term);
        }
        (words, Arc::new(tags))
    }
}

impl MediaTags {
    fn insert(
        &mut self,
        path: &Path,
        modified: SystemTime,
        checked_at: Instant,
        title: Option<String>,
        artist: Option<String>,
    ) {
        let search = format!(
            "{} {}",
            artist.as_deref().unwrap_or_default(),
            title.as_deref().unwrap_or_default()
        )
        .trim()
        .to_owned();
        self.0.insert(
            path.to_owned(),
            Tag {
                modified,
                checked_at,
                title,
                artist,
                search,
            },
        );
    }
}

/// Strip trailing parenthetical/bracket annotations such as `(feat. ...)`, `[Hi-Res]`,
/// `（Live）`, `【无损】` so speaking the clean core title still hits the hotword grammar.
fn strip_bracket_suffix(s: &str) -> Option<&str> {
    let cut = s
        .find(['(', '[', '（', '【'])
        .map(|idx| s[..idx].trim())
        .filter(|base| base.chars().count() >= 2)?;
    (cut.len() < s.trim().len()).then_some(cut)
}

#[derive(Default)]
pub(super) struct Hotwords {
    pub(super) phrases: Vec<String>,
    queries: HashMap<String, String>,
}

// SAPI may add/remove spaces at Han/Latin boundaries. Ignore these only for exact
// vocabulary lookups. Never fuzzy-replace unrelated dictation with the closest song.
fn key(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn tokens(s: &str) -> String {
    let mut normalized = String::new();
    let mut latin = None;
    for c in s.chars() {
        if !c.is_alphanumeric() {
            latin = None;
            continue;
        }
        let ascii = c.is_ascii();
        if !normalized.is_empty() && latin != Some(ascii) {
            normalized.push(' ');
        }
        normalized.push(c);
        latin = Some(ascii);
    }
    normalized
}

impl Hotwords {
    fn phrase(&mut self, spoken: String, query: String) {
        if self.phrases.len() >= MAX_TERMS || spoken.chars().count() > 72 {
            return;
        }
        let lookup = key(&spoken);
        if lookup.chars().count() < 2 || lookup.bytes().all(|c| c.is_ascii_digit()) {
            return;
        }
        if let std::collections::hash_map::Entry::Vacant(entry) = self.queries.entry(lookup) {
            self.phrases.push(spoken);
            entry.insert(query);
        }
    }

    fn add(&mut self, s: &str) {
        let term = tokens(s);
        self.phrase(term.clone(), term);
    }

    fn song(&mut self, title: &str, artist: Option<&str>) {
        self.add(title);
        let base_title = strip_bracket_suffix(title);
        if let Some(base) = base_title {
            self.add(base);
        }
        let Some(artist) = artist else { return };
        self.add(artist);
        let artist_tok = tokens(artist);
        if artist_tok.is_empty() {
            return;
        }
        for t in [Some(title), base_title].into_iter().flatten() {
            let title_tok = tokens(t);
            if title_tok.is_empty() {
                continue;
            }
            let query = format!("{artist_tok} {title_tok}");
            self.phrase(format!("{artist_tok} 的 {title_tok}"), query.clone());
            self.phrase(query.clone(), query);
        }
    }

    pub(super) fn query(&self, transcript: &str) -> String {
        let cleaned = super::spoken_query(transcript);
        self.queries
            .get(&key(cleaned))
            .cloned()
            .unwrap_or_else(|| cleaned.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_library_names_without_teaching_urls_or_folder_names() {
        let mut library = Library::default();
        library.record_recent("private/6902_周杰伦 - Mojito.flac".as_ref(), 2., 90.);
        library.record_recent(
            "https://host.invalid/private/demo.mp4?token=secret".as_ref(),
            0.,
            1.,
        );
        let video = library::PlaylistMedia {
            path: "private/OpenAI_发布会.mp4".into(),
            name: "OpenAI_发布会.mp4".into(),
            size: 30,
            is_stream: false,
        };
        library.playlist_items = vec![vec![video.clone()], vec![video]];
        let (hints, _) = Sources::snapshot(&library, &Default::default(), Arc::default()).prepare();
        assert!(hints.phrases.iter().any(|s| s == "周杰伦"));
        assert!(hints.phrases.iter().any(|s| s == "Mojito"));
        assert!(hints.phrases.iter().any(|s| s == "液态玻璃"));
        assert!(hints.phrases.iter().any(|s| s == "均衡器"));
        assert_eq!(hints.query("搜索周杰伦的Mojito。"), "周杰伦 Mojito");
        assert_eq!(hints.query("帮我播放周杰伦的Mojito"), "周杰伦 Mojito");
        assert_eq!(hints.query("播放 稻香"), "稻香");
        assert_eq!(hints.query("打开均衡器"), "均衡器");
        assert_eq!(hints.query("搜索OpenAI发布会"), "OpenAI 发布会");
        assert_eq!(hints.query("搜索窗外的雨声"), "窗外的雨声");
        assert_eq!(
            hints.phrases.iter().filter(|s| *s == "OpenAI 发布会").count(),
            1
        );
        assert!(
            !hints
                .phrases
                .iter()
                .any(|s| s.contains("private") || s.contains("secret") || s.contains("6902"))
        );
    }

    #[test]
    fn bracketed_song_titles_register_clean_spoken_base_alias() {
        let mut library = Library::default();
        library.record_recent(
            "Vicetone - Nevada (feat. Cozi Zuehlsdorff) [Hi-Res].flac".as_ref(),
            0.,
            200.,
        );
        let (hints, _) = Sources::snapshot(&library, &Default::default(), Arc::default()).prepare();
        assert!(hints.phrases.iter().any(|s| s == "Nevada"));
        assert_eq!(hints.query("播放Vicetone的Nevada"), "Vicetone Nevada");
        assert_eq!(hints.query("搜索Nevada"), "Nevada");
    }

    #[test]
    fn embedded_artist_and_title_also_match_opaque_filenames() {
        let mut library = Library::default();
        let path = Path::new("0042.flac");
        library.record_recent(path, 0., 60.);
        let media = ktp_core::Snapshot {
            file: Some(path.into()),
            audio: Some(ktp_core::AudioInfo {
                title: Some("Always Online".into()),
                artist: Some("林俊杰".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let (hints, tags) = Sources::snapshot(&library, &media, Arc::default()).prepare();
        let query = hints.query("搜索林俊杰的Always Online");
        assert_eq!(query, "林俊杰 Always Online");
        assert_eq!(tags.search(path), query);
        assert_eq!(hints.query("搜索林俊杰"), "林俊杰");
        assert_eq!(hints.query("搜索AlwaysOnline"), "Always Online");
    }
}
