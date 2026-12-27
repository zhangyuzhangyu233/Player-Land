#![cfg_attr(
    not(any(debug_assertions, feature = "playback-test")),
    windows_subsystem = "windows"
)]

mod covers;
mod eq_store;
mod icons;
mod island;
mod library;
mod lyrics;
mod palette;
mod settings;
use settings::{Accent, EqPreset, EqScope, EqScopeMode, EqualizerSettings, PlayOrder, Settings};
#[cfg(feature = "playback-test")]
mod playback_test;
mod system_font;
mod ui;
mod updater;
mod video;
mod voice;

use ktp_core::{Command, Engine, Phase, Snapshot};
use rune::{
    Align, App, AppHandle, AppSpec, Curve, FileDialogOptions, Key, KeyEvent, KeyPolicy, MediaKey,
    NativeSurface, OverlayHandle, OverlayInput, OverlayOptions, OverlaySpec, ScreenEdge, TextEdit,
    Titlebar, Tx, Waker, WindowHandle, WindowOptions,
};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

static MAIN_WINDOW: OnceLock<Mutex<Option<WindowHandle>>> = OnceLock::new();
static MAIN_APP: OnceLock<Mutex<Option<AppHandle<Player>>>> = OnceLock::new();
static AUDIO_OVERLAY: OnceLock<Mutex<Option<OverlayHandle<ui::AudioOverlayState>>>> =
    OnceLock::new();

fn main_window() -> Option<WindowHandle> {
    MAIN_WINDOW
        .get()
        .and_then(|slot| slot.lock().ok())
        .and_then(|guard| guard.clone())
}

fn store_main_window(handle: WindowHandle) {
    if let Ok(mut guard) = MAIN_WINDOW.get_or_init(|| Mutex::new(None)).lock() {
        *guard = Some(handle);
    }
}

fn main_app() -> Option<AppHandle<Player>> {
    MAIN_APP
        .get()
        .and_then(|slot| slot.lock().ok())
        .and_then(|guard| guard.clone())
}

fn store_main_app(handle: AppHandle<Player>) {
    if let Ok(mut guard) = MAIN_APP.get_or_init(|| Mutex::new(None)).lock() {
        *guard = Some(handle);
    }
}

fn audio_overlay() -> Option<OverlayHandle<ui::AudioOverlayState>> {
    AUDIO_OVERLAY
        .get()
        .and_then(|slot| slot.lock().ok())
        .and_then(|guard| guard.clone())
}

fn store_audio_overlay(handle: OverlayHandle<ui::AudioOverlayState>) {
    if let Ok(mut guard) = AUDIO_OVERLAY.get_or_init(|| Mutex::new(None)).lock() {
        *guard = Some(handle);
    }
}

pub(crate) fn send_to_main(f: impl FnOnce(&mut Player, &mut Tx) + Send + 'static) {
    if let Some(app) = main_app() {
        app.update(f);
    }
}

pub(crate) fn reposition_audio_overlay(placement: rune::OverlayPlacement) {
    if let Some(overlay) = audio_overlay() {
        overlay.set_placement(Some(placement));
        ui::desktop_backdrop::request_refresh(true);
    }
}

pub(crate) fn request_audio_overlay_keys() {
    if let Some(overlay) = audio_overlay() {
        overlay.request_keys();
    }
}

pub(crate) fn release_audio_overlay_keys() {
    if let Some(overlay) = audio_overlay() {
        overlay.release_keys();
    }
}

const FADE_OUT: f32 = 0.19;
const RETURN_DURATION: f64 = 0.24;

struct ReturnFrame {
    picture: NativeSurface,
    key: covers::CoverKey,
    start: f64,
}

impl ReturnFrame {
    fn opacity(&self, now: f64) -> f32 {
        let t = ((now - self.start) / RETURN_DURATION).clamp(0., 1.) as f32;
        1. - t * t * (3. - 2. * t)
    }
}

#[derive(Clone, Copy, Debug)]
enum Controls {
    Shown { hide_at: f64 },
    Leaving { restore_captions_at: f64 },
    Hidden,
}

impl Controls {
    fn shown(now: f64, delay: u32) -> Self {
        Self::Shown {
            hide_at: now + f64::from(delay) / 1000.,
        }
    }

    fn visible(self) -> bool {
        matches!(self, Self::Shown { .. })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum EqPanelMode {
    #[default]
    None,
    Save,
    Import,
    Manage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Panel {
    Speed,
    Tracks,
    Chapters,
    Equalizer,
    Info,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HomeDrawer {
    Recent,
    Playlist,
    NewPlaylist,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SettingsTab {
    #[default]
    Appearance,
    Island,
    Playback,
    Library,
    Experimental,
    Help,
    About,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum PlaylistSourceKind {
    #[default]
    LocalFolder,
    LocalFile,
    StreamUrl,
}

#[derive(Default)]
pub(crate) struct PlaylistDraft {
    pub(crate) editing: Option<usize>,
    pub(crate) name: TextEdit,
    pub(crate) folders: Vec<PathBuf>,
    pub(crate) files: Vec<PathBuf>,
    pub(crate) url_input: TextEdit,
    pub(crate) source_kind: PlaylistSourceKind,
    pub(crate) source_picker_open: bool,
    pub(crate) error: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum AbLoop {
    #[default]
    Off,
    PointA(f64),
    Range { a: f64, b: f64 },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum MiniMode {
    #[default]
    None,
    VideoPip,
    AudioIsland,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum IslandDrop {
    Play,
    Queue,
    Lyrics,
    Unsupported,
}

fn is_lrc(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("lrc"))
}

#[derive(Clone, Copy, Debug)]
struct PipRestore {
    size: (f32, f32),
    frame: Option<[f32; 4]>,
    maximized: bool,
    full_screen: bool,
}

#[derive(Default)]
pub(crate) struct Queue {
    pub(crate) items: Vec<PathBuf>,
    pub(crate) index: usize,
    pub(crate) history: Vec<usize>,
    pub(crate) label: Option<String>,
    rng: u64,
}

impl Queue {
    fn set(&mut self, current: &Path, items: Vec<PathBuf>, label: Option<String>) {
        let mut dedup = library::dedup_paths(items);
        let idx = if let Some(pos) = dedup.iter().position(|p| library::same_path(p, current)) {
            pos
        } else {
            dedup.insert(0, current.to_path_buf());
            0
        };
        self.items = dedup;
        self.index = idx;
        self.history.clear();
        self.label = label;
    }

    fn append(&mut self, current: Option<&Path>, items: Vec<PathBuf>) -> usize {
        if self.items.is_empty() && let Some(current) = current {
            self.items.push(current.to_owned());
            self.index = 0;
        }
        // Keep first occurrences so the current index and playback history stay valid.
        let before = self.items.len();
        self.items.extend(items);
        self.items = library::dedup_paths(std::mem::take(&mut self.items));
        let added = self.items.len() - before;
        if added > 0 {
            self.label = Some("临时播放队列".into());
        }
        added
    }

    fn next_rand(&mut self, seed_hint: u64) -> u64 {
        if self.rng == 0 {
            self.rng = seed_hint ^ 0x9e37_79b9_7f4a_7c15;
            if self.rng == 0 {
                self.rng = 0xd1b5_4a32_d192_ed03;
            }
        }
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        x
    }

    fn pick_next(&mut self, order: PlayOrder, manual: bool, seed_hint: u64) -> Option<usize> {
        let len = self.items.len();
        if len == 0 {
            return None;
        }
        if len == 1 {
            return (!manual && matches!(order, PlayOrder::LoopAll | PlayOrder::LoopOne)).then_some(0);
        }
        match order {
            PlayOrder::LoopOne if !manual => Some(self.index),
            PlayOrder::Sequential | PlayOrder::LoopOne => {
                (self.index + 1 < len).then_some(self.index + 1)
            }
            PlayOrder::LoopAll => Some((self.index + 1) % len),
            PlayOrder::Shuffle => {
                let offset = (self.next_rand(seed_hint) as usize % (len - 1)) + 1;
                Some((self.index + offset) % len)
            }
        }
    }

    fn pick_prev(&mut self, order: PlayOrder) -> Option<usize> {
        let len = self.items.len();
        if len <= 1 {
            return None;
        }
        if order == PlayOrder::Shuffle
            && let Some(prev) = self.history.pop()
            && prev < len
        {
            return Some(prev);
        }
        if self.index > 0 {
            Some(self.index - 1)
        } else if matches!(order, PlayOrder::LoopAll | PlayOrder::Shuffle) {
            Some(len - 1)
        } else {
            None
        }
    }

    pub(crate) fn can_prev(&self, order: PlayOrder) -> bool {
        let len = self.items.len();
        if len <= 1 {
            return false;
        }
        if order == PlayOrder::Shuffle && !self.history.is_empty() {
            return true;
        }
        self.index > 0 || matches!(order, PlayOrder::LoopAll | PlayOrder::Shuffle)
    }

    pub(crate) fn can_next(&self, order: PlayOrder) -> bool {
        let len = self.items.len();
        if len <= 1 {
            return false;
        }
        match order {
            PlayOrder::LoopAll | PlayOrder::Shuffle => true,
            PlayOrder::Sequential | PlayOrder::LoopOne => self.index + 1 < len,
        }
    }
}

enum Feedback {
    Message(String),
    Volume,
    Jump(f64),
    Speed(f64),
    Playing,
    Paused,
    Order(PlayOrder),
    Track { next: bool, title: String },
    FrameStep(bool),
    Rotate(u16),
    AbLoop(AbLoop),
    Pip(bool),
}

struct Player {
    settings: Settings,
    bg_home: bool,
    home_drawer: Option<HomeDrawer>,
    home_search: TextEdit,
    home_search_scope: ui::SearchScope,
    home_search_idx: usize,
    omni_overlay: bool,
    playlist_picker: bool,
    sidebar: ui::SidebarState,
    context_menu: Option<ui::ContextMenuState>,
    settings_ui: ui::SettingsUiState,
    updater: updater::UpdateService,
    voice: voice::VoiceService,
    voice_wave: ui::VoiceWave,
    voice_pre_text: Option<(voice::VoiceTarget, String)>,
    /// True when Player Land auto-paused active media upon entering voice dictation so we
    /// seamlessly resume it once dictation finishes or cancels.
    voice_paused_playback: bool,
    eq_store: eq_store::EqStore,
    eq_settings_scope: EqScope,
    eq_active_band: Option<usize>,
    eq_panel_mode: EqPanelMode,
    eq_save_input: TextEdit,
    eq_import_input: TextEdit,
    eq_panel_error: Option<String>,
    eq_import_target: Option<eq_store::EqTarget>,
    last_eq_target: Option<eq_store::EqTarget>,
    island: island::Island,
    hover: island::HoverState,
    library: library::Library,
    omni_catalog_cache: std::cell::RefCell<Option<(u64, std::sync::Arc<ui::OmniCatalog>)>>,
    queue: Queue,
    covers: covers::Covers,
    source_menu: bool,
    playlist_modal: Option<PlaylistDraft>,
    mini_mode: MiniMode,
    pip: bool,
    main_window_mini_shaped: bool,
    pip_restore: Option<PipRestore>,
    lyrics: lyrics::LyricsService,
    lyric_view: ui::LyricView,
    music_light: ui::MusicLight,
    lyrics_key: Option<(PathBuf, Option<String>, Option<String>)>,
    audio_palette_path: Option<PathBuf>,
    last_music_hue: Option<f32>,
    switching_media: bool,
    rotation: u16,
    ab_loop: AbLoop,
    generation: u64,
    adaptive: palette::Adaptive,
    now: f64,
    wake: Option<Waker>,
    engine: Option<Engine>,
    media: Snapshot,
    video: Option<video::Video>,
    surface: NativeSurface,
    return_frame: Option<ReturnFrame>,
    ready: bool,
    dragging: bool,
    panel: Option<Panel>,
    scrub: Option<island::Scrub>,
    adjusting_volume: bool,
    seek_hover: Option<f64>,
    controls: Controls,
    pointer: Option<(f32, f32)>,
    viewport: Option<(f32, f32)>,
    window_size_save_at: Option<f64>,
    error: Option<String>,
    toast: Option<(Feedback, f64)>,
}

fn subtitle(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "srt" | "ssa" | "ass" | "vtt" | "sup" | "sub" | "idx" | "lrc"
            )
        })
}

impl Player {
    fn new(file: Option<PathBuf>) -> Self {
        let mut media = Snapshot::default();
        let mut error = None;
        if let Some(path) = file {
            if let Err(msg) = library::validate_media(&path) {
                error = Some(msg.into());
            } else {
                media.file = Some(path.into());
                media.phase = Phase::Opening;
            }
        }
        let settings = Settings::initial();
        let voice = voice::VoiceService::initial();
        let mut settings_ui = ui::SettingsUiState::default();
        settings_ui.sync_voice_inputs(&voice.config);
        let mut island = island::Island::default();
        let mut queue = Queue::default();
        if let Some(p) = media.file.as_deref() {
            island.expanded = settings.start_expanded;
            let siblings = library::scan_siblings(p);
            let label = library::parent_label(p);
            queue.set(
                p,
                siblings,
                (!label.is_empty()).then_some(label),
            );
        }
        Self {
            settings,
            bg_home: false,
            home_drawer: None,
            home_search: TextEdit::default(),
            home_search_scope: ui::SearchScope::All,
            home_search_idx: 0,
            omni_overlay: false,
            playlist_picker: false,
            sidebar: ui::SidebarState::default(),
            context_menu: None,
            settings_ui,
            updater: updater::UpdateService::default(),
            voice,
            voice_wave: ui::VoiceWave::default(),
            voice_pre_text: None,
            voice_paused_playback: false,
            eq_store: eq_store::EqStore::initial(),
            eq_settings_scope: EqScope::Audio,
            eq_active_band: None,
            eq_panel_mode: EqPanelMode::None,
            eq_save_input: TextEdit::default(),
            eq_import_input: TextEdit::default(),
            eq_panel_error: None,
            eq_import_target: None,
            last_eq_target: None,
            island,
            hover: island::HoverState::default(),
            library: library::Library::initial(),
            omni_catalog_cache: std::cell::RefCell::new(None),
            queue,
            covers: covers::Covers::default(),
            source_menu: false,
            playlist_modal: None,
            mini_mode: MiniMode::None,
            pip: false,
            main_window_mini_shaped: false,
            pip_restore: None,
            lyrics: lyrics::LyricsService::default(),
            lyric_view: ui::LyricView::default(),
            music_light: ui::MusicLight::default(),
            lyrics_key: None,
            audio_palette_path: None,
            last_music_hue: None,
            switching_media: false,
            rotation: 0,
            ab_loop: AbLoop::Off,
            generation: 1,
            adaptive: palette::Adaptive::default(),
            now: 0.,
            wake: None,
            engine: None,
            media,
            video: None,
            surface: NativeSurface::new(),
            return_frame: None,
            ready: false,
            dragging: false,
            panel: None,
            scrub: None,
            adjusting_volume: false,
            seek_hover: None,
            controls: Controls::shown(0., settings.delay_ms),
            pointer: None,
            viewport: None,
            window_size_save_at: None,
            error,
            toast: None,
        }
    }

    fn setup(&mut self, wake: Waker) {
        self.surface.set_waker(wake.clone());
        self.wake = Some(wake);
        if self.media.file.is_some() {
            self.start_engine();
        }
    }

    fn start_engine(&mut self) {
        let wake = self.wake.clone().expect("window setup precedes playback");
        match Engine::new(wake.clone()) {
            Ok((engine, source)) => {
                self.video = Some(video::Video::start(source, self.surface.clone(), wake));
                self.engine = Some(engine);
            }
            Err(e) => {
                self.media = Snapshot::default();
                self.error = Some(format!("启动播放内核失败 · {e}"));
            }
        }
    }

    fn name(&self) -> String {
        self.media
            .file
            .as_deref()
            .map(library::file_label)
            .unwrap_or_else(|| "打开视频或音频".into())
    }

    fn message(&mut self, s: impl Into<String>, tx: &mut Tx) {
        self.feedback(Feedback::Message(s.into()), 1.15, tx);
    }

    fn feedback(&mut self, value: Feedback, duration: f64, tx: &mut Tx) {
        let due = tx.clock() + duration;
        self.toast = Some((value, due));
        tx.wake_at(due);
    }

    fn send(&self, command: Command) {
        if let Some(engine) = &self.engine {
            engine.send(command);
        }
    }

    fn open(&mut self, path: PathBuf, tx: &mut Tx) {
        self.context_menu = None;
        self.voice_paused_playback = false;
        self.open_internal(path, None, tx);
    }

    pub(crate) fn showing_home(&self) -> bool {
        self.bg_home || self.media.file.is_none()
    }

    pub(crate) fn has_background_playback(&self) -> bool {
        self.bg_home && self.media.file.is_some()
    }

    pub(crate) fn toggle_home_drawer(&mut self, drawer: HomeDrawer, tx: &mut Tx) {
        if !self.showing_home() {
            self.omni_overlay = false;
            match drawer {
                HomeDrawer::Recent => {
                    self.select_home_source(library::HomeSource::Recent);
                    self.open_playlist_picker(tx);
                }
                HomeDrawer::Playlist => {
                    if let Some(idx) = self.library.selected_playlist_index() {
                        self.select_home_source(library::HomeSource::Playlist(idx));
                    }
                    self.open_playlist_picker(tx);
                }
                HomeDrawer::NewPlaylist => self.open_playlist_modal(tx),
            }
            return;
        }
        self.source_menu = false;
        self.hover.clear();
        if self.home_drawer == Some(drawer) && self.home_search.text.trim().is_empty() {
            if drawer == HomeDrawer::NewPlaylist {
                self.close_playlist_modal(tx);
            } else {
                self.home_drawer = None;
                tx.animated();
            }
        } else if drawer == HomeDrawer::NewPlaylist {
            self.open_playlist_modal(tx);
        } else {
            self.open_home_drawer(drawer, tx);
        }
    }

    pub(crate) fn open_home_drawer(&mut self, drawer: HomeDrawer, tx: &mut Tx) {
        self.reset_home_query();
        self.source_menu = false;
        self.hover.clear();
        if drawer != HomeDrawer::NewPlaylist {
            self.playlist_modal = None;
        }
        match drawer {
            HomeDrawer::Recent => self.library.select_source(library::HomeSource::Recent),
            HomeDrawer::Playlist => {
                if let Some(idx) = self.library.selected_playlist_index() {
                    self.library
                        .select_source(library::HomeSource::Playlist(idx));
                }
            }
            HomeDrawer::NewPlaylist => {
                if self.playlist_modal.is_none() {
                    self.playlist_modal = Some(PlaylistDraft::default());
                }
            }
        }
        self.home_drawer = Some(drawer);
        tx.animated();
    }

    pub(crate) fn close_home_drawer(&mut self, tx: &mut Tx) {
        if self.home_drawer == Some(HomeDrawer::NewPlaylist) {
            self.playlist_modal = None;
        }
        self.home_drawer = None;
        self.source_menu = false;
        self.hover.clear();
        tx.animated();
    }

    pub(crate) fn resume_stage(&mut self, tx: &mut Tx) {
        if self.media.file.is_none() {
            return;
        }
        self.bg_home = false;
        self.home_drawer = None;
        self.omni_overlay = false;
        self.source_menu = false;
        self.home_search = TextEdit::default();
        self.home_search_scope = ui::SearchScope::All;
        self.home_search_idx = 0;
        self.island.bg_island_hovered = false;
        self.island.bg_island_hover_w = 0.;
        self.hover.clear();
        self.dragging = false;
        self.controls = Controls::shown(tx.clock(), self.settings.delay_ms);
        self.sync_sampling();
        tx.set_title(format!("{} · Player Land", self.name()));
        self.reveal(tx);
        tx.animated();
    }

    pub(crate) fn open_omni_overlay(&mut self, tx: &mut Tx) {
        if self.showing_home() {
            self.source_menu = false;
            self.hover.clear();
            tx.focus_when_shown("home-search", true);
            tx.animated();
            return;
        }
        if self.is_mini() {
            self.exit_mini(tx);
        }
        self.panel = None;
        self.sidebar.close();
        self.settings_ui.close_modal();
        self.playlist_picker = false;
        self.playlist_modal = None;
        self.source_menu = false;
        self.home_search = TextEdit::default();
        self.home_search_scope = ui::SearchScope::All;
        self.home_search_idx = 0;
        self.omni_overlay = true;
        self.hover.clear();
        tx.focus_when_shown("home-search", false);
        tx.animated();
    }

    pub(crate) fn close_omni_overlay(&mut self, tx: &mut Tx) {
        if !self.omni_overlay && self.playlist_modal.is_none() {
            return;
        }
        self.omni_overlay = false;
        self.playlist_modal = None;
        self.home_drawer = None;
        self.home_search = TextEdit::default();
        self.home_search_scope = ui::SearchScope::All;
        self.home_search_idx = 0;
        self.hover.clear();
        tx.blur();
        if self.media.loaded() {
            self.reveal(tx);
        }
        tx.animated();
    }

    pub(crate) fn open_settings_item(
        &mut self,
        tab: SettingsTab,
        index: usize,
        query: &str,
        tx: &mut Tx,
    ) {
        self.appearance(true, tx);
        self.settings_ui.open_modal(Some(tab));
        self.settings_ui.search = TextEdit::new(query);
        self.settings_ui.focused_item = Some(index);
        self.hover.clear();
        tx.animated();
    }

    pub(crate) fn open_context_menu(
        &mut self,
        x: f32,
        y: f32,
        kind: ui::ContextMenuKind,
        tx: &mut Tx,
    ) {
        if self.settings_ui.is_open() || self.is_audio_island() {
            return;
        }
        self.panel = None;
        self.source_menu = false;
        self.hover.leave_group(island::HoverGroup::ContextMenu, tx);
        self.context_menu = Some(ui::ContextMenuState { x, y, kind });
        tx.animated();
    }

    pub(crate) fn close_context_menu(&mut self, tx: &mut Tx) {
        if self.context_menu.take().is_some() {
            self.hover.leave_group(island::HoverGroup::ContextMenu, tx);
            tx.animated();
        }
    }

    pub(crate) fn voice_button_visible(&self) -> bool {
        self.settings.experimental_mode && self.settings.voice_input_enabled
    }

    pub(crate) fn tap_about_version(&mut self, tx: &mut Tx) {
        if self.settings.experimental_mode {
            self.message("已开启实验性模式与候选版（RC）更新通道", tx);
            tx.animated();
            return;
        }
        let taps = self.settings_ui.record_about_version_tap(self.now);
        match taps {
            3 => self.message("再点击 2 次开启实验性功能与候选版更新通道", tx),
            4 => self.message("再点击 1 次开启实验性功能与候选版更新通道", tx),
            5.. => {
                self.hover.clear();
            }
            _ => {}
        }
        tx.animated();
    }

    pub(crate) fn close_exp_unlock_modal(&mut self, tx: &mut Tx) {
        if self.settings_ui.close_exp_unlock_modal() {
            self.hover.clear();
            tx.animated();
        }
    }

    pub(crate) fn enable_experimental_mode(&mut self, tx: &mut Tx) {
        if self.settings_ui.exp_unlock_remaining_secs(self.now) > 0 {
            return;
        }
        self.settings_ui.exp_unlock_modal = false;
        self.settings_ui.about_version_taps = 0;
        let next = Settings {
            experimental_mode: true,
            ..self.settings
        };
        self.apply_settings(next, tx);
        self.settings_ui.select_tab(SettingsTab::Experimental);
        self.sync_audio_overlay();
        self.message("已开启实验性模式，已切换至候选版（RC）更新通道", tx);
        self.check_for_updates(false, tx);
        tx.animated();
    }

    pub(crate) fn disable_experimental_mode(&mut self, tx: &mut Tx) {
        self.cancel_voice_dictation(tx);
        self.voice.shutdown_offline();
        self.updater.clear_prerelease();
        let next = Settings {
            experimental_mode: false,
            voice_input_enabled: false,
            ..self.settings
        };
        self.apply_settings(next, tx);
        if self.settings_ui.tab == SettingsTab::Experimental {
            self.settings_ui.select_tab(SettingsTab::Appearance);
        }
        self.sync_audio_overlay();
        self.message("已退出实验性模式，已恢复正式版更新通道", tx);
        tx.animated();
    }

    pub(crate) fn set_voice_input_enabled(&mut self, enabled: bool, tx: &mut Tx) {
        if !enabled {
            self.cancel_voice_dictation(tx);
            self.voice.shutdown_offline();
        } else {
            self.voice.warmup_offline();
        }
        let next = Settings {
            voice_input_enabled: enabled,
            ..self.settings
        };
        self.apply_settings(next, tx);
        self.sync_audio_overlay();
        tx.animated();
    }

    pub(crate) fn download_voice_module(&mut self, tx: &mut Tx) {
        self.voice.start_download(self.wake.clone());
        tx.animated();
    }

    pub(crate) fn browse_voice_module(&mut self, tx: &mut Tx) {
        let options = FileDialogOptions {
            title: "选择 experimental/voice-input 语音模块 (player-land-voice.exe)".into(),
            ..Default::default()
        }
        .filter("实验性语音模块", &["exe"]);
        tx.open_file(options, |s: &mut Player, result, tx| match result {
            Ok(Some(path)) => match s.voice.import_local_binary(&path) {
                Ok(version) => {
                    s.settings_ui.sync_voice_inputs(&s.voice.config);
                    let next = Settings {
                        voice_input_enabled: true,
                        ..s.settings
                    };
                    s.apply_settings(next, tx);
                    s.message(format!("已导入语音输入模块 v{version}"), tx);
                    tx.animated();
                }
                Err(err) => {
                    s.voice.last_error = Some(err.clone());
                    s.message(err, tx);
                    tx.animated();
                }
            },
            Ok(None) => {}
            Err(e) => s.message(format!("无法打开选择窗口 · {e}"), tx),
        });
    }

    pub(crate) fn uninstall_voice_module(&mut self, tx: &mut Tx) {
        match self.voice.uninstall() {
            Ok(()) => {
                if self.settings.voice_input_enabled {
                    let next = Settings {
                        voice_input_enabled: false,
                        ..self.settings
                    };
                    self.apply_settings(next, tx);
                }
                self.sync_audio_overlay();
                self.message("已彻底卸载语音输入实验性模块", tx);
                tx.animated();
            }
            Err(err) => {
                self.message(err, tx);
                tx.animated();
            }
        }
    }

    pub(crate) fn sync_voice_config_from_inputs(&mut self, tx: &mut Tx) {
        self.voice.config.endpoint = self.settings_ui.voice_endpoint.text.trim().to_owned();
        self.voice.config.api_key = self.settings_ui.voice_api_key.text.trim().to_owned();
        self.voice.config.model = self.settings_ui.voice_model.text.trim().to_owned();
        self.voice.last_error = None;
        self.voice.clear_test_state();
        self.voice.save_config();
        tx.instant();
    }

    pub(crate) fn test_voice_connection(&mut self, tx: &mut Tx) {
        self.voice.start_connection_test(self.wake.clone());
        tx.animated();
    }

    pub(crate) fn select_voice_mic(&mut self, device: String, tx: &mut Tx) {
        self.voice.config.mic_device = device;
        self.voice.save_config();
        tx.animated();
    }

    pub(crate) fn refresh_voice_mics(&mut self, tx: &mut Tx) {
        self.voice.refresh_microphones();
        tx.animated();
    }

    pub(crate) fn toggle_voice_dictation(&mut self, target: voice::VoiceTarget, tx: &mut Tx) {
        if self.voice.is_recording() {
            self.voice.stop_and_transcribe();
            self.sync_audio_overlay();
            tx.animated();
            return;
        }
        if self.voice.is_transcribing() {
            self.cancel_voice_dictation(tx);
            return;
        }
        if self.voice.config.use_api && (!self.voice.is_installed() || !self.voice.config.is_ready()) {
            if self.is_audio_island() {
                self.exit_mini(tx);
            }
            self.settings_ui.sync_voice_inputs(&self.voice.config);
            self.open_settings(SettingsTab::Experimental, tx);
            self.message("请在「设置 → 实验性」中选择离线听写或配置语音 API", tx);
            return;
        }
        let prev_text = match target {
            voice::VoiceTarget::HomeSearch => self.home_search.text.clone(),
            voice::VoiceTarget::AudioIslandSearch => self.island.audio_island_search.text.clone(),
        };
        let was_playing = self.media.playing();
        if was_playing {
            self.send(Command::TogglePause);
            self.voice_paused_playback = true;
        }
        match self.voice.start_recording(target, self.wake.clone(), &self.library, &self.media) {
            Ok(()) => {
                self.voice_pre_text = Some((target, prev_text));
                self.sync_audio_overlay();
                tx.animated();
            }
            Err(err) => {
                if was_playing {
                    self.resume_voice_paused_playback();
                }
                self.message(err, tx);
                tx.animated();
            }
        }
    }

    fn resume_voice_paused_playback(&mut self) {
        if !self.voice_paused_playback {
            return;
        }
        self.voice_paused_playback = false;
        if self.media.loaded() && !self.media.playing() && self.media.phase != Phase::Ended {
            self.send(Command::TogglePause);
        }
    }

    pub(crate) fn cancel_voice_dictation(&mut self, tx: &mut Tx) {
        if !self.voice.is_busy() {
            self.resume_voice_paused_playback();
            return;
        }
        self.voice.cancel();
        self.resume_voice_paused_playback();
        self.restore_voice_search(tx);
    }

    fn restore_voice_search(&mut self, tx: &mut Tx) {
        if let Some((target, prev)) = self.voice_pre_text.take() {
            match target {
                voice::VoiceTarget::HomeSearch => {
                    self.home_search = TextEdit::new(&prev);
                    self.home_search_idx = 0;
                }
                voice::VoiceTarget::AudioIslandSearch => {
                    self.island.audio_island_search = TextEdit::new(&prev);
                    self.island.audio_island_search_idx = 0;
                    if let Some(ov) = audio_overlay() {
                        let prev_clone = prev.clone();
                        ov.update(move |st, otx| {
                            st.search = TextEdit::new(&prev_clone);
                            st.search_idx = 0;
                            otx.animated();
                        });
                    }
                }
            }
        }
        self.sync_audio_overlay();
        tx.animated();
    }

    pub(crate) fn open_from_search_media(
        &mut self,
        path: PathBuf,
        playlist_idx: Option<usize>,
        tx: &mut Tx,
    ) {
        let queue_seed = if let Some(idx) = playlist_idx {
            let items: Vec<PathBuf> = self
                .library
                .media_for_playlist(idx)
                .iter()
                .map(|m| m.path.clone())
                .collect();
            let label = self.library.playlists.get(idx).map(|p| p.name.clone());
            (!items.is_empty()).then_some((items, label))
        } else if self.library.recent.len() > 1
            && self
                .library
                .recent
                .iter()
                .any(|r| library::same_path(&r.path, &path))
        {
            let items: Vec<PathBuf> = self
                .library
                .recent
                .iter()
                .map(|r| r.path.clone())
                .collect();
            Some((items, Some("最近播放".into())))
        } else {
            None
        };
        self.open_internal(path, queue_seed, tx);
    }

    pub(crate) fn bg_wheel(&mut self, e: rune::WheelEvent, tx: &mut Tx) -> bool {
        if !self.has_background_playback()
            || !self.media.loaded()
            || !self.settings.wheel_volume
            || e.touch
            || e.dy.abs() <= e.dx.abs()
        {
            return false;
        }
        let step = self.settings.volume_step as f32;
        let delta = if e.precise {
            (e.dy / 9.).clamp(-step, step)
        } else {
            e.dy.signum() * step
        };
        if delta.abs() >= 1. {
            self.step_volume(delta as f64, tx);
            true
        } else {
            false
        }
    }

    fn select_home_source(&mut self, source: library::HomeSource) {
        if self.library.source != source {
            self.home_search = TextEdit::default();
            self.home_search_idx = 0;
            self.hover.clear();
        }
        self.library.select_source(source);
    }

    fn reset_home_query(&mut self) {
        self.home_search = TextEdit::default();
        self.home_search_scope = ui::SearchScope::All;
        self.home_search_idx = 0;
    }

    fn dismiss_home_panels(&mut self, tx: &mut Tx) {
        self.reset_home_query();
        self.playlist_modal = None;
        self.close_home_drawer(tx);
        tx.blur();
    }

    fn clear_home_search(&mut self, tx: &mut Tx) {
        self.reset_home_query();
        self.hover.clear();
        tx.focus_when_shown("home-search", false);
        tx.animated();
    }

    fn open_from_home(&mut self, path: PathBuf, tx: &mut Tx) {
        let queue_seed = match self.library.source {
            library::HomeSource::Playlist(idx) => {
                let items: Vec<PathBuf> = self
                    .library
                    .playlist_media
                    .iter()
                    .map(|m| m.path.clone())
                    .collect();
                let label = self.library.playlists.get(idx).map(|p| p.name.clone());
                Some((items, label))
            }
            library::HomeSource::Recent if self.library.recent.len() > 1 => {
                let items: Vec<PathBuf> = self
                    .library
                    .recent
                    .iter()
                    .map(|r| r.path.clone())
                    .collect();
                Some((items, Some("最近播放".into())))
            }
            _ => None,
        };
        self.open_internal(path, queue_seed, tx);
    }

    fn open_island_drop(&mut self, paths: Vec<PathBuf>, action: IslandDrop, tx: &mut Tx) {
        if action == IslandDrop::Lyrics {
            if let [path] = paths.as_slice() && is_lrc(path) && self.is_audio_media() {
                self.open(path.clone(), tx);
            }
            return;
        }
        if action == IslandDrop::Unsupported {
            return;
        }
        let folder = paths.iter().any(|p| p.is_dir());
        if (folder || paths.len() > 1) && main_app().is_some() {
            let current = self.media.file.clone();
            std::thread::spawn(move || {
                let items = library::island_selection(paths);
                send_to_main(move |s, tx| {
                    if s.media.file == current {
                        s.apply_island_selection(items, action, folder, tx);
                        s.sync_audio_overlay();
                    }
                });
            });
            return;
        }
        self.apply_island_selection(library::island_selection(paths), action, folder, tx);
    }

    fn apply_island_selection(
        &mut self,
        selection: Result<Vec<PathBuf>, &'static str>,
        action: IslandDrop,
        folder: bool,
        tx: &mut Tx,
    ) {
        let items = match selection {
            Ok(items) => items,
            Err(reason) => {
                self.message(reason, tx);
                return;
            }
        };
        if action == IslandDrop::Queue {
            let added = self.queue.append(self.media.file.as_deref(), items);
            if added == 0 {
                self.message("已在队列中", tx);
            } else {
                self.message(format!("已加入队列 · {added} 项"), tx);
            }
            tx.animated();
            return;
        }
        let first = items[0].clone();
        let queue = (folder || items.len() > 1).then(|| (items, Some("拖入的媒体".into())));
        self.open_internal(first, queue, tx);
    }

    fn open_internal(
        &mut self,
        path: PathBuf,
        queue_seed: Option<(Vec<PathBuf>, Option<String>)>,
        tx: &mut Tx,
    ) {
        self.panel = None;
        self.source_menu = false;
        self.dragging = false;
        if path.is_dir() {
            let label = library::file_label(&path);
            self.home_search = TextEdit::default();
            self.home_search_idx = 0;
            self.library.add_folder(path);
            if self.showing_home() {
                self.home_drawer = Some(HomeDrawer::Playlist);
            }
            self.message(format!("已创建播放列表 · {label}"), tx);
            tx.animated();
            return;
        }
        if subtitle(&path) {
            if self.is_audio_media() && is_lrc(&path) {
                let lyrics = std::fs::read(&path).ok().and_then(|bytes| {
                    let text = lyrics::decode_text_bytes(&bytes);
                    lyrics::parse_lrc(&text, lyrics::LyricSource::LocalFile)
                });
                if let Some(parsed) = lyrics {
                    self.lyrics.load_sidecar(parsed);
                    self.lyric_view = ui::LyricView::default();
                    self.message("已载入外挂歌词", tx);
                } else {
                    self.message("无法读取歌词文件", tx);
                }
                tx.animated();
                return;
            }
            self.reveal(tx);
            if self.media.loaded() {
                self.send(Command::AddSubtitle(path))
            } else {
                self.message("请先打开视频", tx)
            }
            return;
        }
        if let Err(msg) = library::validate_media(&path) {
            self.playback_failed(msg.into(), tx);
            return;
        }
        if let Some((items, label)) = queue_seed {
            self.queue.set(&path, items, label);
        } else if !self
            .queue
            .items
            .iter()
            .any(|p| library::same_path(p, &path))
        {
            let siblings = library::scan_siblings(&path);
            let label = library::parent_label(&path);
            self.queue
                .set(&path, siblings, (!label.is_empty()).then_some(label));
        } else if let Some(pos) = self
            .queue
            .items
            .iter()
            .position(|p| library::same_path(p, &path))
        {
            self.queue.index = pos;
        }
        self.start_media(path, None, tx);
    }

    fn start_media(&mut self, path: PathBuf, track_feedback: Option<bool>, tx: &mut Tx) {
        self.remember_position();
        let prev_loaded = self.media.loaded() || self.switching_media;
        let was_audio = self.media.file.is_some() && self.is_audio_media();
        let next_is_audio = library::is_audio(&path);
        let keep_home = self.bg_home && track_feedback.is_some();
        let keep_sidebar_open = !keep_home && self.sidebar_open();
        let keep_sidebar_pinned = !keep_home && self.panel == Some(Panel::Chapters);
        let keep_drawer = if keep_home { self.home_drawer } else { None };
        let keep_search = if keep_home {
            self.home_search.clone()
        } else {
            TextEdit::default()
        };
        let keep_scope = if keep_home {
            self.home_search_scope
        } else {
            ui::SearchScope::All
        };
        let keep_idx = if keep_home { self.home_search_idx } else { 0 };
        let keep_music_light = was_audio && next_is_audio;
        let saved_music_light = self.music_light;
        if !keep_music_light {
            self.music_light = ui::MusicLight::default();
        }
        self.library.record_recent(&path, 0., 0.);
        let press = tx.press_point().map(|p| (p.window_x, p.window_y));
        let keep_expanded = self.media.file.is_some() && self.island.expanded;
        let prev_adaptive = self.media.file.is_some().then(|| std::mem::take(&mut self.adaptive));
        let label = library::file_label(&path);
        self.reset_view();
        if keep_music_light {
            self.music_light = saved_music_light;
        }
        if let Some(prev) = prev_adaptive {
            self.adaptive = prev;
        }
        self.bg_home = keep_home;
        self.switching_media = prev_loaded && !keep_home;
        if keep_sidebar_pinned {
            self.panel = Some(Panel::Chapters);
        }
        self.home_drawer = keep_drawer;
        self.home_search = keep_search;
        self.home_search_scope = keep_scope;
        self.home_search_idx = keep_idx;
        self.controls = Controls::shown(tx.clock(), self.settings.delay_ms);
        self.pointer = press;
        self.island.expanded = if keep_sidebar_open {
            true
        } else if track_feedback.is_some() {
            keep_expanded
        } else if self.pip {
            false
        } else {
            self.settings.start_expanded
        };
        if let Some(next) = track_feedback {
            self.kick_track_impulse(if next { 1. } else { -1. }, tx);
            self.feedback(
                Feedback::Track {
                    next,
                    title: label,
                },
                1.35,
                tx,
            );
        }
        self.media.file = Some(path.into());
        self.media.phase = Phase::Opening;
        self.sync_audio_assets();
        // Keep the existing window until update_playback confirms the new
        // stream type. A failed probe must never open a second mini window.
        if self.ready {
            self.load(tx)
        } else if self.engine.is_none() {
            self.start_engine();
            if let Some(error) = self.error.take() {
                self.playback_failed(error, tx);
            }
        }
    }

    fn open_queue_index(&mut self, idx: usize, track_feedback: Option<bool>, tx: &mut Tx) {
        let Some(path) = self.queue.items.get(idx).cloned() else {
            return;
        };
        // Previous, manual selection and natural EOF all bypass open_internal.
        if let Err(msg) = library::validate_media(&path) {
            self.playback_failed(msg.into(), tx);
            return;
        }
        if track_feedback != Some(false)
            && idx != self.queue.index
            && self.queue.index < self.queue.items.len()
        {
            self.queue.history.push(self.queue.index);
            if self.queue.history.len() > 64 {
                self.queue.history.remove(0);
            }
        }
        self.queue.index = idx;
        self.start_media(path, track_feedback, tx);
    }

    pub(crate) fn remove_from_queue(&mut self, idx: usize, tx: &mut Tx) -> bool {
        if idx >= self.queue.items.len() {
            return false;
        }
        let removing_current = idx == self.queue.index;
        self.queue.items.remove(idx);
        self.queue.history.retain_mut(|h| {
            if *h == idx {
                false
            } else {
                if *h > idx {
                    *h -= 1;
                }
                true
            }
        });
        if idx < self.queue.index {
            self.queue.index = self.queue.index.saturating_sub(1);
            self.message("已从播放队列移除", tx);
            tx.animated();
        } else if removing_current {
            if self.queue.items.is_empty() {
                self.queue.index = 0;
                self.stop_background(tx);
                self.message("已从播放队列移除", tx);
            } else {
                let next_idx = idx.min(self.queue.items.len() - 1);
                self.queue.index = next_idx;
                let next_path = self.queue.items[next_idx].clone();
                self.start_media(next_path, None, tx);
                self.message("已从播放队列移除", tx);
            }
        } else {
            self.message("已从播放队列移除", tx);
            tx.animated();
        }
        self.hover.clear();
        true
    }

    fn prev_video(&mut self, tx: &mut Tx) {
        if let Some(idx) = self.queue.pick_prev(self.settings.play_order) {
            self.open_queue_index(idx, Some(false), tx);
        } else if self.media.loaded() && self.media.time > 3. {
            self.seek(0., true);
            self.kick_track_impulse(-1., tx);
            self.feedback(
                Feedback::Track {
                    next: false,
                    title: "从头播放".into(),
                },
                1.10,
                tx,
            );
        } else {
            self.kick_track_impulse(-1., tx);
            self.feedback(
                Feedback::Track {
                    next: false,
                    title: "已是第一个视频".into(),
                },
                1.10,
                tx,
            );
        }
        tx.animated();
    }

    fn next_video(&mut self, tx: &mut Tx) {
        let seed = (tx.clock().to_bits()) ^ self.generation.wrapping_mul(0x517cc1b727220a95);
        if let Some(idx) = self.queue.pick_next(self.settings.play_order, true, seed) {
            self.open_queue_index(idx, Some(true), tx);
        } else {
            self.kick_track_impulse(1., tx);
            self.feedback(
                Feedback::Track {
                    next: true,
                    title: "已是最后一个视频".into(),
                },
                1.10,
                tx,
            );
        }
        tx.animated();
    }

    fn cycle_play_order(&mut self, tx: &mut Tx) {
        let next = self.settings.play_order.next();
        self.set_play_order(next, tx);
    }

    fn set_play_order(&mut self, order: PlayOrder, tx: &mut Tx) {
        if self.panel != Some(Panel::Chapters) {
            self.panel = None;
        }
        let next = Settings {
            play_order: order,
            ..self.settings
        };
        self.apply_settings(next, tx);
        self.kick_order_pulse(tx);
        self.feedback(Feedback::Order(order), 1.15, tx);
        tx.animated();
    }

    fn frame_step(&mut self, forward: bool, tx: &mut Tx) {
        if !self.media.loaded() {
            return;
        }
        self.send(Command::FrameStep(forward));
        self.feedback(Feedback::FrameStep(forward), 0.95, tx);
        tx.animated();
    }

    fn rotate_video(&mut self, tx: &mut Tx) {
        if !self.media.loaded() {
            return;
        }
        self.rotation = (self.rotation + 90) % 360;
        self.send(Command::Rotate(self.rotation));
        if self.pip {
            self.sync_pip_aspect(tx);
        }
        self.feedback(Feedback::Rotate(self.rotation), 1.05, tx);
        tx.animated();
    }

    fn cycle_ab_loop(&mut self, tx: &mut Tx) {
        if !self.media.loaded() || self.media.duration <= 0. {
            return;
        }
        let now = self.media.time.clamp(0., self.media.duration);
        self.ab_loop = match self.ab_loop {
            AbLoop::Off => AbLoop::PointA(now),
            AbLoop::PointA(a) => {
                if (now - a).abs() < 0.35 {
                    AbLoop::Off
                } else {
                    let (start, end) = if now >= a { (a, now) } else { (now, a) };
                    self.seek(start, true);
                    AbLoop::Range { a: start, b: end }
                }
            }
            AbLoop::Range { .. } => AbLoop::Off,
        };
        self.feedback(Feedback::AbLoop(self.ab_loop), 1.25, tx);
        tx.animated();
    }

    fn pip_aspect(&self) -> (f32, f32) {
        let (mut w, mut h) = self
            .media
            .video
            .as_ref()
            .filter(|v| v.width > 0 && v.height > 0)
            .map(|v| (v.width as f32, v.height as f32))
            .unwrap_or((16., 9.));
        if self.rotation % 180 == 90 {
            std::mem::swap(&mut w, &mut h);
        }
        let ratio = (w / h).clamp(0.55, 2.45);
        (ratio * 100., 100.)
    }

    fn pip_target_size(&self) -> (f32, f32) {
        let (aw, ah) = self.pip_aspect();
        let ratio = aw / ah;
        if ratio >= 1.0 {
            let w = 420.0_f32;
            let h = (w / ratio).round().clamp(160., 340.);
            (w, h)
        } else {
            let h = 420.0_f32;
            let w = (h * ratio).round().clamp(240., 360.);
            (w, h)
        }
    }

    pub(crate) fn is_audio_media(&self) -> bool {
        if self.media.is_audio_only() {
            return true;
        }
        self.media.video.is_none()
            && self
                .media
                .file
                .as_deref()
                .is_some_and(library::is_audio)
    }

    pub(crate) fn audio_title_artist(&self) -> (String, Option<String>) {
        if let Some(q) = &self.lyrics.query {
            let title = q.title.trim();
            if !title.is_empty() {
                let artist = q
                    .artist
                    .as_deref()
                    .map(str::trim)
                    .filter(|a| !a.is_empty())
                    .map(str::to_owned);
                return (title.to_owned(), artist);
            }
        }
        if let Some(a) = &self.media.audio {
            let title = a
                .title
                .as_deref()
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| self.name());
            let artist = a
                .artist
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            return (title, artist);
        }
        (self.name(), None)
    }

    pub(crate) fn is_mini(&self) -> bool {
        self.mini_mode != MiniMode::None
    }

    pub(crate) fn is_audio_island(&self) -> bool {
        self.mini_mode == MiniMode::AudioIsland
    }

    fn sync_audio_assets(&mut self) {
        let Some(path) = self.media.file.as_deref().map(Path::to_path_buf) else {
            self.lyrics.clear();
            self.lyrics_key = None;
            return;
        };
        if !self.is_audio_media() {
            self.lyrics.clear();
            self.lyrics_key = None;
            return;
        }
        ui::desktop_backdrop::prewarm();
        self.covers.visible(&covers::CoverKey::artwork(&path), true);
        let title = self.media.audio.as_ref().and_then(|a| a.title.clone());
        let artist = self.media.audio.as_ref().and_then(|a| a.artist.clone());
        let key = (path.clone(), title, artist);
        if self.lyrics_key.as_ref() != Some(&key) {
            self.lyrics_key = Some(key);
            self.lyrics.request(
                &path,
                self.media.audio.as_ref(),
                self.media.duration,
                self.settings.online_lyrics,
                self.wake.as_ref(),
            );
        }
    }

    fn sync_pip_aspect(&self, tx: &mut Tx) {
        tx.set_window_aspect_ratio(Some(self.pip_aspect()));
    }

    fn toggle_mini(&mut self, tx: &mut Tx) {
        if self.is_mini() {
            self.exit_mini(tx);
        } else if self.media.file.is_some() {
            self.enter_mini(tx);
        }
    }

    fn sync_audio_palette(&mut self, now: f64) -> bool {
        if !self.is_audio_media() || self.settings.accent != Accent::Video {
            return false;
        }
        let Some(file) = self.media.file.as_deref() else {
            return false;
        };
        if self.audio_palette_path.as_deref() == Some(file) {
            return false;
        }
        let key = covers::CoverKey::artwork(file);
        if let Some(pal) = self.covers.palette(&key) {
            self.audio_palette_path = Some(file.to_path_buf());
            self.last_music_hue = palette::hue_degrees(pal.accent).or(self.last_music_hue);
            self.adaptive.set_target(pal, now);
            return true;
        }
        // When a track has no embedded album cover, pick a fresh random harmonious palette
        // (separated from the previous track's hue) instead of reusing the prior track's color.
        let confirmed_no_art = !self.media.album_art_only
            && (self.covers.has_checked(&key)
                || library::is_stream_url(file)
                || (self.wake.is_none() && !self.covers.pending(&key)));
        if !confirmed_no_art {
            return false;
        }
        let pal = palette::random_music_palette(self.last_music_hue);
        self.audio_palette_path = Some(file.to_path_buf());
        self.last_music_hue = palette::hue_degrees(pal.accent).or(self.last_music_hue);
        self.adaptive.set_target(pal, now);
        true
    }

    pub(crate) fn cached_omni_catalog(&self) -> std::sync::Arc<ui::OmniCatalog> {
        use std::hash::{Hash, Hasher};
        use std::sync::Arc;
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.library.recent.len().hash(&mut h);
        for r in &self.library.recent {
            r.path.hash(&mut h);
            (r.time as i64).hash(&mut h);
            (r.duration as i64).hash(&mut h);
        }
        self.library.playlists.len().hash(&mut h);
        for (idx, pl) in self.library.playlists.iter().enumerate() {
            pl.name.hash(&mut h);
            pl.source_count().hash(&mut h);
            let items = self.library.media_for_playlist(idx);
            items.len().hash(&mut h);
            if let Some(first) = items.first() {
                first.path.hash(&mut h);
            }
            if let Some(last) = items.last() {
                last.path.hash(&mut h);
            }
        }
        (Arc::as_ptr(&self.voice.media_tags) as usize).hash(&mut h);
        self.settings.experimental_mode.hash(&mut h);
        let fingerprint = h.finish();

        if let Some((cached_fp, cat)) = self.omni_catalog_cache.borrow().as_ref()
            && *cached_fp == fingerprint
        {
            return Arc::clone(cat);
        }
        let fresh = Arc::new(ui::OmniCatalog::from_library(
            &self.library,
            self.voice.media_tags.clone(),
            self.settings.experimental_mode,
        ));
        *self.omni_catalog_cache.borrow_mut() = Some((fingerprint, Arc::clone(&fresh)));
        fresh
    }

    pub(crate) fn sync_audio_overlay(&self) {
        if !self.is_audio_island() {
            return;
        }
        if let Some(overlay) = audio_overlay() {
            let snap = ui::AudioIslandSnapshot::from_player(self);
            overlay.update_if(move |st, tx| st.apply(snap, tx));
        }
    }

    fn place_video_frame(&self, to: [f32; 4], tx: &mut Tx) {
        tx.set_window_frame(to);
        if let Some(video) = &self.video {
            video.resize(to[2] * tx.scale(), to[3] * tx.scale());
        }
    }

    fn hide_music_page() {
        if let Some(app) = main_app() {
            app.hide();
        } else if let Some(h) = main_window() {
            h.hide();
        }
    }

    fn apply_mini_window(&mut self, mode: MiniMode, tx: &mut Tx) {
        let handle = main_window();
        let placement = handle.as_ref().and_then(WindowHandle::placement);
        let scale = placement
            .map(|p| p.scale)
            .filter(|&s| s > 0. && s.is_finite())
            .unwrap_or(f64::from(tx.scale()).max(1.));
        let work_area = placement
            .and_then(|p| p.work_area)
            .or_else(|| handle.as_ref().and_then(WindowHandle::display).map(|d| d.work_area()));
        match mode {
            MiniMode::VideoPip => {
                ui::desktop_backdrop::set_active(false);
                if let Some(overlay) = audio_overlay() {
                    overlay.release_keys();
                    overlay.hide();
                    overlay.update(|st, _| st.reset_hover());
                }
                if let Some(app) = main_app() {
                    app.show();
                } else if let Some(h) = &handle {
                    h.show();
                }
                tx.set_full_screen(false);
                if let Some(h) = &handle {
                    h.set_always_on_top(true);
                }
                let (pip_w, pip_h) = self.pip_target_size();
                tx.set_window_backdrop(self.settings.backdrop());
                tx.set_window_size_limits(Some((256., 144.)), Some((720., 540.)));
                self.sync_pip_aspect(tx);
                if let Some(((wx, wy), (ww, wh))) = work_area {
                    let margin = 24.;
                    let x = (f64::from(wx + ww as i32) / scale) as f32 - pip_w - margin;
                    let y = (f64::from(wy + wh as i32) / scale) as f32 - pip_h - margin;
                    self.place_video_frame([x, y, pip_w, pip_h], tx);
                } else {
                    tx.resize_window((pip_w, pip_h));
                }
                self.main_window_mini_shaped = true;
            }
            MiniMode::AudioIsland => {
                if let Some(overlay) = audio_overlay() {
                    // Production desktop path: host the floating Dynamic Island pill inside a
                    // native transparent click-through Overlay and hide the main window cleanly.
                    let snap = ui::AudioIslandSnapshot::from_player(self);
                    Self::hide_music_page();
                    overlay.update(move |st, tx| st.reveal(snap, tx));
                    overlay.show();
                    ui::desktop_backdrop::set_active(true);
                } else {
                    // Single-window fallback for unit tests & real-GPU playback_test captures.
                    const CANVAS_W: f32 = 680.;
                    const CANVAS_H: f32 = ui::AUDIO_OVERLAY_H;
                    tx.set_full_screen(false);
                    if let Some(h) = &handle {
                        h.set_always_on_top(true);
                    }
                    tx.set_window_aspect_ratio(None);
                    tx.set_window_backdrop(rune::WindowBackdrop::None);
                    tx.set_window_size_limits(Some((420., CANVAS_H)), Some((760., CANVAS_H)));
                    if let Some(((wx, wy), (ww, _))) = work_area {
                        let work_x = (f64::from(wx) / scale) as f32;
                        let work_y = (f64::from(wy) / scale) as f32;
                        let work_w = (f64::from(ww) / scale) as f32;
                        let x = (work_x + (work_w - CANVAS_W) * 0.5).round();
                        let y = (work_y + 2.).round();
                        tx.set_window_frame([x, y, CANVAS_W, CANVAS_H]);
                    } else {
                        tx.resize_window((CANVAS_W, CANVAS_H));
                    }
                    self.main_window_mini_shaped = true;
                }
            }
            MiniMode::None => {}
        }
    }

    fn switch_mini_mode(&mut self, mode: MiniMode, tx: &mut Tx) {
        if mode == MiniMode::None {
            self.exit_mini(tx);
            return;
        }
        self.mini_mode = mode;
        self.pip = mode == MiniMode::VideoPip;
        self.island.audio_drop_intent = None;
        self.island.expanded = false;
        self.island.audio_island_hovered = false;
        self.island.audio_island_pointer_over = false;
        self.island.audio_island_hover_w = 0.;
        self.reset_volume_bar();
        self.apply_mini_window(mode, tx);
        self.reveal(tx);
        if self.pip {
            tx.instant();
        } else {
            tx.animated();
        }
    }

    fn enter_mini(&mut self, tx: &mut Tx) {
        if self.is_mini() || self.media.file.is_none() {
            return;
        }
        self.bg_home = false;
        self.home_drawer = None;
        self.panel = None;
        self.sidebar.close();
        self.scrub = None;
        self.adjusting_volume = false;
        self.settings_ui.close_modal();
        self.playlist_picker = false;
        self.omni_overlay = false;
        self.source_menu = false;
        self.playlist_modal = None;
        self.hover.clear();

        let fallback_size = self.viewport.unwrap_or_else(|| self.settings.startup_window_size());
        let handle = main_window();
        let placement = handle.as_ref().and_then(WindowHandle::placement);
        let scale = placement
            .map(|p| p.scale)
            .filter(|&s| s > 0. && s.is_finite())
            .unwrap_or(f64::from(tx.scale()).max(1.));
        let restore = if let Some(p) = placement {
            // Rune's frame request takes the client origin. Using the outer
            // frame here shifts the window by a resize border on each return.
            let (pos, sz) = p.restore.unwrap_or((p.content_position, p.content_size));
            let w = (f64::from(sz.0) / scale) as f32;
            let h = (f64::from(sz.1) / scale) as f32;
            let x = (f64::from(pos.0) / scale) as f32;
            let y = (f64::from(pos.1) / scale) as f32;
            let valid = w >= 200. && h >= 140.;
            PipRestore {
                size: if valid { (w, h) } else { fallback_size },
                frame: valid.then_some([x, y, w, h]),
                maximized: p.maximized,
                full_screen: p.full_screen,
            }
        } else {
            PipRestore {
                size: fallback_size,
                frame: None,
                maximized: tx.window_maximized(),
                full_screen: false,
            }
        };

        let mode = if self.is_audio_media() {
            MiniMode::AudioIsland
        } else {
            MiniMode::VideoPip
        };
        self.pip_restore = Some(restore);
        self.switch_mini_mode(mode, tx);
        if mode == MiniMode::VideoPip {
            self.feedback(Feedback::Pip(true), 1.0, tx);
        }
    }

    #[cfg(feature = "playback-test")]
    fn enter_pip(&mut self, tx: &mut Tx) {
        self.enter_mini(tx);
    }

    fn exit_mini(&mut self, tx: &mut Tx) {
        self.restore_main_window(self.settings.motion, tx);
    }

    fn restore_main_window(&mut self, animate_audio: bool, tx: &mut Tx) {
        if !self.is_mini() {
            return;
        }
        tx.set_window_backdrop(self.settings.backdrop());
        let was_pip = self.mini_mode == MiniMode::VideoPip;
        let was_audio_island = self.mini_mode == MiniMode::AudioIsland;
        let reshaped = self.main_window_mini_shaped;
        self.mini_mode = MiniMode::None;
        self.pip = false;
        self.main_window_mini_shaped = false;
        self.island.audio_drop_intent = None;
        self.island.audio_island_hovered = false;
        self.island.audio_island_pointer_over = false;
        self.island.audio_island_hover_w = 0.;
        let restore = self.pip_restore.take();

        self.adjusting_volume = false;
        self.scrub = None;
        self.reset_volume_bar();
        if let Some(overlay) = audio_overlay() {
            ui::desktop_backdrop::set_active(false);
            overlay.release_keys();
            if was_audio_island && animate_audio {
                // Start restoring the player while the floating card folds back and fades.
                overlay.update(|st, tx| {
                    st.reset_hover();
                    st.snap.feedback = None;
                    st.snap.volume_dragging = false;
                    tx.animated();
                });
                overlay.fade_out(std::time::Duration::from_millis(190));
            } else {
                overlay.hide();
                overlay.update(|st, _| st.reset_hover());
            }
            if was_audio_island {
                if let Some(app) = main_app() {
                    app.open();
                } else if let Some(h) = main_window() {
                    h.open();
                }
            }
        }

        if reshaped {
            if let Some(h) = main_window() {
                h.set_always_on_top(false);
            }
            tx.set_window_aspect_ratio(None);
            tx.set_window_size_limits(Some((400., 280.)), None);
            if let Some(r) = restore {
                if let Some(mut frame) = r.frame {
                    // Windows' maximized restore record has an outer origin.
                    // Measure the normal border while the window is still PiP.
                    if cfg!(target_os = "windows") && r.maximized
                        && let Some(p) = main_window().and_then(|h| h.placement())
                    {
                        frame[0] += (p.content_position.0 - p.position.0) as f32 / p.scale as f32;
                        frame[1] += (p.content_position.1 - p.position.1) as f32 / p.scale as f32;
                    }
                    self.place_video_frame(frame, tx);
                } else {
                    tx.resize_window(r.size);
                }
                if r.full_screen {
                    tx.set_full_screen(true);
                } else if r.maximized && !tx.window_maximized() {
                    // A Win32 frame request clears WS_MAXIMIZE. Queue zoom
                    // after that request has established the restore bounds.
                    if cfg!(target_os = "windows") && let Some(h) = main_window() {
                        h.zoom();
                    } else {
                        tx.toggle_maximized();
                    }
                }
            } else {
                tx.resize_window(self.settings.startup_window_size());
            }
        }
        if self.media.loaded() {
            if was_pip {
                self.feedback(Feedback::Pip(false), 0.9, tx);
            }
            self.reveal(tx);
        }
        if was_audio_island && animate_audio {
            tx.animated();
        } else {
            tx.instant();
        }
    }

    fn exit_pip(&mut self, tx: &mut Tx) {
        self.exit_mini(tx);
    }

    fn playback_failed(&mut self, message: String, tx: &mut Tx) {
        // The normal Home action may keep playing in the background. A failed
        // open must instead release native window constraints before resetting UI.
        self.remember_position();
        self.restore_main_window(false, tx);
        self.send(Command::Stop);
        self.reset_view();
        self.sidebar.close();
        self.dragging = false;
        self.queue = Queue::default();
        self.error = Some(message.clone());
        self.message(message, tx);
        tx.set_full_screen(false);
        tx.set_title("Player Land");
        tx.instant();
    }

    fn reset_view(&mut self) {
        self.bg_home = false;
        self.home_drawer = None;
        self.home_search_scope = ui::SearchScope::All;
        self.home_search_idx = 0;
        self.media = Snapshot::default();
        self.scrub = None;
        self.adjusting_volume = false;
        self.seek_hover = None;
        self.panel = None;
        self.pointer = None;
        self.error = None;
        self.toast = None;
        self.rotation = 0;
        self.ab_loop = AbLoop::Off;
        self.controls = Controls::shown(0., self.settings.delay_ms);
        self.home_search = TextEdit::default();
        self.omni_overlay = false;
        self.playlist_picker = false;
        self.settings_ui.reset();
        self.source_menu = false;
        self.playlist_modal = None;
        self.island = island::Island::default();
        self.hover.clear();
        self.adaptive = palette::Adaptive::default();
        self.generation += 1;
        self.sync_sampling();
        self.surface.clear();
        self.return_frame = None;
        self.lyrics.clear();
        self.lyric_view = ui::LyricView::default();
        self.lyrics_key = None;
        self.audio_palette_path = None;
        self.switching_media = false;
    }

    pub(crate) fn observe_window_size(
        &mut self,
        width: f32,
        height: f32,
        maximized: bool,
        full_screen: bool,
        tx: &mut Tx,
    ) {
        if self.is_mini() || self.main_window_mini_shaped || maximized || full_screen || tx.window_maximized() {
            return;
        }
        if main_window()
            .and_then(|h| h.placement())
            .is_some_and(|p| p.maximized || p.full_screen)
        {
            return;
        }
        if !width.is_finite() || !height.is_finite() {
            return;
        }
        let w = width.round() as u32;
        let h = height.round() as u32;
        if !(Settings::MIN_WINDOW_WIDTH..=Settings::MAX_WINDOW_WIDTH).contains(&w)
            || !(Settings::MIN_WINDOW_HEIGHT..=Settings::MAX_WINDOW_HEIGHT).contains(&h)
        {
            return;
        }
        if self.settings.window_width != w || self.settings.window_height != h {
            self.settings.window_width = w;
            self.settings.window_height = h;
            let due = tx.clock() + 0.35;
            self.window_size_save_at = Some(due);
            tx.wake_at(due);
        }
    }

    pub(crate) fn flush_window_size(&mut self) {
        if !self.is_mini()
            && !self.main_window_mini_shaped
            && let Some(p) = main_window().and_then(|h| h.placement())
            && !p.maximized
            && !p.full_screen
        {
            let scale = if p.scale > 0. && p.scale.is_finite() {
                p.scale
            } else {
                1.
            };
            let w = (f64::from(p.content_size.0) / scale).round() as u32;
            let h = (f64::from(p.content_size.1) / scale).round() as u32;
            if (Settings::MIN_WINDOW_WIDTH..=Settings::MAX_WINDOW_WIDTH).contains(&w)
                && (Settings::MIN_WINDOW_HEIGHT..=Settings::MAX_WINDOW_HEIGHT).contains(&h)
                && (self.settings.window_width != w || self.settings.window_height != h)
            {
                self.settings.window_width = w;
                self.settings.window_height = h;
                self.window_size_save_at = Some(self.now);
            }
        }
        if self.window_size_save_at.take().is_some() {
            let _ = self.settings.save();
        }
    }

    fn remember_position(&mut self) {
        if let Some(file) = self.media.file.as_deref()
            && self.media.loaded()
        {
            let time = if !self.settings.remember_position {
                0.
            } else if self.media.phase == Phase::Ended && self.media.duration > 0. {
                self.media.duration
            } else {
                self.media.time
            };
            self.library.record_recent(file, time, self.media.duration);
        }
    }

    #[cfg(feature = "playback-test")]
    fn show_playlist(&mut self, tx: &mut Tx) {
        self.library.select_source(library::HomeSource::Recent);
        self.home_drawer = Some(HomeDrawer::Recent);
        self.home(tx);
    }

    fn home(&mut self, tx: &mut Tx) {
        if self.is_mini() {
            self.exit_mini(tx);
        }
        if self.settings.background_playback && self.media.loaded() {
            // Keep active media running seamlessly in the background while navigating to Home,
            // hosted inside the persistent Liquid Glass mini player island.
            self.remember_position();
            self.panel = None;
            self.sidebar.close();
            self.playlist_picker = false;
            self.omni_overlay = false;
            self.settings_ui.close_modal();
            self.source_menu = false;
            self.playlist_modal = None;
            self.scrub = None;
            self.adjusting_volume = false;
            self.seek_hover = None;
            self.island.bg_island_hovered = false;
            self.island.bg_island_hover_w = 0.;
            self.hover.clear();
            self.dragging = false;
            self.bg_home = true;
            self.sync_sampling();
            self.library.rescan();
            tx.set_full_screen(false);
            tx.set_title(format!("{} · Player Land", self.name()));
            if self.settings.motion {
                tx.animated();
            } else {
                tx.instant();
            }
        } else {
            self.stop_background(tx);
        }
    }

    pub(crate) fn stop_background(&mut self, tx: &mut Tx) {
        if self.is_mini() {
            self.exit_mini(tx);
        }
        self.remember_position();
        // Keep the displayed GPU frame alive across Stop without reading its pixels back.
        let returning = if !self.bg_home
            && self.media.loaded()
            && let Some(file) = self.media.file.as_deref()
            && let Some(frame) = self.surface.latest_video_frame()
        {
            let picture = NativeSurface::new();
            picture.push_video_frame(&frame);
            Some(ReturnFrame {
                picture,
                key: covers::CoverKey::new(&self.library, file),
                start: tx.clock(),
            })
        } else {
            None
        };
        let keep_drawer = if self.bg_home { self.home_drawer } else { None };
        self.send(Command::Stop);
        self.reset_view();
        self.home_drawer = keep_drawer;
        self.return_frame = returning;
        self.library.rescan();
        if self.library.source == library::HomeSource::Recent
            && let Some(frame) = &self.return_frame
        {
            self.covers.visible(&frame.key, true);
        }
        self.dragging = false;
        tx.set_full_screen(false);
        tx.set_title("Player Land");
        if self.settings.motion {
            tx.animated();
        } else {
            tx.instant();
        }
    }

    pub(crate) fn sidebar_open(&self) -> bool {
        self.sidebar.is_open() || self.panel == Some(Panel::Chapters)
    }

    pub(crate) fn toggle_sidebar_pinned(&mut self, tx: &mut Tx) {
        if self.panel == Some(Panel::Chapters) {
            self.close_sidebar(tx);
        } else {
            self.show(Panel::Chapters);
            self.expand(tx);
            tx.animated();
        }
    }

    pub(crate) fn promote_sidebar_pinned(&mut self, tx: &mut Tx) {
        if self.sidebar.is_peek() {
            self.sidebar.promote_to_pinned();
            self.panel = Some(Panel::Chapters);
            self.expand(tx);
            tx.animated();
        }
    }

    pub(crate) fn close_sidebar(&mut self, tx: &mut Tx) {
        let was_open = self.sidebar_open();
        self.sidebar.close();
        if self.panel == Some(Panel::Chapters) {
            self.panel = None;
        }
        self.hover.clear();
        if was_open {
            tx.animated();
        }
    }

    pub(crate) fn select_sidebar_source(&mut self, src: ui::SidebarSource, tx: &mut Tx) {
        self.sidebar.source = src;
        self.sidebar.tab = ui::SidebarTab::Playlist;
        self.sidebar.switcher_open = false;
        self.sidebar.search = TextEdit::default();
        if let ui::SidebarSource::Playlist(idx) = src {
            self.library.select_source(library::HomeSource::Playlist(idx));
        }
        self.hover.clear();
        tx.animated();
    }

    pub(crate) fn open_from_sidebar(
        &mut self,
        path: PathBuf,
        playlist_idx: Option<usize>,
        tx: &mut Tx,
    ) {
        let queue_seed = if let Some(idx) = playlist_idx {
            self.library.select_source(library::HomeSource::Playlist(idx));
            let items: Vec<PathBuf> = self
                .library
                .playlist_media
                .iter()
                .map(|m| m.path.clone())
                .collect();
            let label = self.library.playlists.get(idx).map(|p| p.name.clone());
            Some((items, label))
        } else if self.library.recent.len() > 1 {
            let items: Vec<PathBuf> = self
                .library
                .recent
                .iter()
                .map(|r| r.path.clone())
                .collect();
            Some((items, Some("最近播放".into())))
        } else {
            None
        };
        self.sidebar.source = ui::SidebarSource::Queue;
        self.open_internal(path, queue_seed, tx);
    }

    fn open_playlist_picker(&mut self, tx: &mut Tx) {
        if self.is_mini() {
            self.exit_mini(tx);
        }
        self.settings_ui.close_modal();
        self.playlist_modal = None;
        self.omni_overlay = false;
        self.playlist_picker = false;
        self.source_menu = false;
        self.panel = Some(Panel::Chapters);
        self.sidebar.source = match self.library.source {
            library::HomeSource::Recent => ui::SidebarSource::Recent,
            library::HomeSource::Playlist(idx) => ui::SidebarSource::Playlist(idx),
        };
        self.sidebar.open_pinned();
        self.sidebar.switcher_open = true;
        self.expand(tx);
        self.hover.clear();
        tx.animated();
    }

    fn close_playlist_picker(&mut self, tx: &mut Tx) {
        if !self.playlist_picker {
            return;
        }
        self.playlist_picker = false;
        self.source_menu = false;
        self.home_search = TextEdit::default();
        self.hover.clear();
        if self.media.loaded() {
            self.reveal(tx);
        }
        tx.animated();
    }

    fn open_playlist_modal(&mut self, tx: &mut Tx) {
        self.source_menu = false;
        self.hover.clear();
        self.home_search = TextEdit::default();
        self.home_search_scope = ui::SearchScope::All;
        self.home_search_idx = 0;
        self.playlist_modal = Some(PlaylistDraft::default());
        self.home_drawer = Some(HomeDrawer::NewPlaylist);
        if !self.showing_home() {
            if self.is_mini() {
                self.exit_mini(tx);
            }
            self.sidebar.close();
            self.panel = None;
            self.settings_ui.close_modal();
            self.playlist_picker = false;
            self.omni_overlay = true;
        }
        tx.focus_when_shown("playlist-name-input", false);
        tx.animated();
    }

    fn edit_playlist_modal(&mut self, idx: usize, tx: &mut Tx) {
        let Some(pl) = self.library.playlists.get(idx).cloned() else {
            return;
        };
        self.source_menu = false;
        self.hover.clear();
        self.home_search = TextEdit::default();
        self.home_search_scope = ui::SearchScope::All;
        self.home_search_idx = 0;
        let mut name = TextEdit::new(&pl.name);
        name.set_caret(pl.name.len());
        self.playlist_modal = Some(PlaylistDraft {
            editing: Some(idx),
            name,
            folders: pl.folders,
            files: pl.files,
            url_input: TextEdit::default(),
            source_kind: PlaylistSourceKind::LocalFolder,
            source_picker_open: false,
            error: None,
        });
        self.home_drawer = Some(HomeDrawer::NewPlaylist);
        if !self.showing_home() {
            if self.is_mini() {
                self.exit_mini(tx);
            }
            self.sidebar.close();
            self.panel = None;
            self.settings_ui.close_modal();
            self.playlist_picker = false;
            self.omni_overlay = true;
        }
        tx.focus_when_shown("playlist-name-input", false);
        tx.animated();
    }

    fn close_playlist_modal(&mut self, tx: &mut Tx) {
        let was_editing = self
            .playlist_modal
            .as_ref()
            .and_then(|d| d.editing)
            .is_some();
        self.playlist_modal = None;
        if self.showing_home() {
            if self.home_drawer == Some(HomeDrawer::NewPlaylist) {
                self.home_drawer = if was_editing {
                    Some(HomeDrawer::Playlist)
                } else {
                    None
                };
            }
        } else {
            self.home_drawer = None;
            self.omni_overlay = false;
            if self.media.loaded() {
                self.reveal(tx);
            }
        }
        self.hover.clear();
        tx.animated();
    }

    fn pick_playlist_folder(&mut self, tx: &mut Tx) {
        if let Some(d) = &mut self.playlist_modal {
            d.source_picker_open = false;
            d.error = None;
        }
        let options = FileDialogOptions {
            title: "添加文件夹到播放列表".into(),
            ..Default::default()
        };
        tx.open_folder(options, |s: &mut Player, result, tx| match result {
            Ok(Some(dir)) => {
                if let Some(d) = &mut s.playlist_modal {
                    if !d.folders.iter().any(|f| library::same_path(f, &dir)) {
                        d.folders.push(dir);
                    }
                    d.error = None;
                    tx.animated();
                }
            }
            Ok(None) => {}
            Err(e) => {
                if let Some(d) = &mut s.playlist_modal {
                    d.error = Some(format!("无法打开文件夹选择窗口 · {e}"));
                    tx.animated();
                }
            }
        });
    }

    fn pick_playlist_file(&mut self, tx: &mut Tx) {
        if let Some(d) = &mut self.playlist_modal {
            d.source_picker_open = false;
            d.error = None;
        }
        let options = FileDialogOptions {
            title: "添加音视频文件到播放列表".into(),
            ..Default::default()
        }
        .filter("视频与音频", library::MEDIA_EXTS);
        tx.open_file(options, |s: &mut Player, result, tx| match result {
            Ok(Some(file)) => {
                if let Some(d) = &mut s.playlist_modal {
                    match library::validate_media(&file) {
                        Ok(()) => {
                            if !d.files.iter().any(|f| library::same_path(f, &file)) {
                                d.files.push(file);
                            }
                            d.error = None;
                        }
                        Err(msg) => d.error = Some(msg.into()),
                    }
                    tx.animated();
                }
            }
            Ok(None) => {}
            Err(e) => {
                if let Some(d) = &mut s.playlist_modal {
                    d.error = Some(format!("无法打开文件选择窗口 · {e}"));
                    tx.animated();
                }
            }
        });
    }

    fn add_playlist_url(&mut self, tx: &mut Tx) -> bool {
        let Some(d) = &mut self.playlist_modal else {
            return false;
        };
        match library::validate_stream_url(&d.url_input.text) {
            Ok(url) => {
                if !d.files.iter().any(|f| library::same_path(f, &url)) {
                    d.files.push(url);
                }
                d.url_input = TextEdit::default();
                d.error = None;
                tx.animated();
                true
            }
            Err(msg) => {
                d.error = Some(msg.into());
                tx.animated();
                false
            }
        }
    }

    fn commit_playlist_modal(&mut self, tx: &mut Tx) {
        let pending_url = self.playlist_modal.as_ref().is_some_and(|d| {
            d.source_kind == PlaylistSourceKind::StreamUrl && !d.url_input.text.trim().is_empty()
        });
        if pending_url && !self.add_playlist_url(tx) {
            return;
        }
        let Some(d) = self.playlist_modal.as_mut() else {
            return;
        };
        let has_name = !d.name.text.trim().is_empty();
        if !has_name && d.folders.is_empty() && d.files.is_empty() {
            d.error = Some("请输入播放列表名称或添加至少一个媒体来源".into());
            tx.animated();
            return;
        }
        let draft = self.playlist_modal.take().unwrap();
        let edited = draft.editing;
        let idx = if let Some(idx) = edited {
            self.library
                .update_playlist(idx, draft.name.text.clone(), draft.folders, draft.files);
            idx
        } else {
            self.library
                .create_playlist(draft.name.text.clone(), draft.folders, draft.files)
        };
        self.home_search = TextEdit::default();
        self.home_search_idx = 0;
        self.covers.clear();
        self.hover.clear();
        if self.showing_home() {
            self.home_drawer = Some(HomeDrawer::Playlist);
        } else {
            self.omni_overlay = false;
            self.home_drawer = None;
            self.sidebar.source = ui::SidebarSource::Playlist(idx);
            self.sidebar.tab = ui::SidebarTab::Playlist;
            self.sidebar.open_pinned();
            self.panel = Some(Panel::Chapters);
            self.expand(tx);
        }
        if let Some(pl) = self.library.playlists.get(idx) {
            let verb = if edited.is_some() { "已更新" } else { "已创建" };
            self.message(format!("{verb}播放列表 · {}", pl.name), tx);
        }
        tx.animated();
    }

    fn active_eq_scope(&self) -> EqScope {
        if self.is_audio_media() {
            EqScope::Audio
        } else {
            EqScope::Video
        }
    }

    fn active_playlist_name(&self) -> Option<String> {
        if let Some(label) = self
            .queue
            .label
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "最近播放")
        {
            return Some(label.to_owned());
        }
        if let Some(path) = self.media.file.as_deref() {
            for pl in &self.library.playlists {
                if pl.files.iter().any(|f| library::same_path(f, path))
                    || pl
                        .folders
                        .iter()
                        .any(|dir| path.starts_with(dir))
                {
                    return Some(pl.name.clone());
                }
            }
        }
        None
    }

    fn active_eq_target(&self) -> eq_store::EqTarget {
        let media_scope = self.active_eq_scope();
        match self.settings.eq_scope_mode {
            EqScopeMode::Global => eq_store::EqTarget::Global(media_scope),
            EqScopeMode::Playlist => match self.active_playlist_name() {
                Some(name) => eq_store::EqTarget::Playlist(name),
                None => eq_store::EqTarget::Global(media_scope),
            },
            EqScopeMode::File => match self.media.file.as_deref() {
                Some(path) => eq_store::EqTarget::File {
                    key: eq_store::file_scope_key(path),
                    label: self.name(),
                    audio: self.is_audio_media(),
                },
                None => eq_store::EqTarget::Global(media_scope),
            },
        }
    }

    fn eq_for(&self, scope: EqScope) -> EqualizerSettings {
        match scope {
            EqScope::Audio => self.settings.audio_eq,
            EqScope::Video => self.settings.video_eq,
        }
    }

    fn eq_for_target(&self, target: &eq_store::EqTarget) -> EqualizerSettings {
        match target {
            eq_store::EqTarget::Global(scope) => self.eq_for(*scope),
            eq_store::EqTarget::Playlist(name) => self
                .eq_store
                .playlist_get(name)
                .unwrap_or_else(|| self.eq_for(self.active_eq_scope())),
            eq_store::EqTarget::File { key, audio, .. } => self
                .eq_store
                .file_get(key)
                .or_else(|| {
                    self.active_playlist_name()
                        .and_then(|pl| self.eq_store.playlist_get(&pl))
                })
                .unwrap_or_else(|| {
                    self.eq_for(if *audio {
                        EqScope::Audio
                    } else {
                        EqScope::Video
                    })
                }),
        }
    }

    fn active_eq(&self) -> EqualizerSettings {
        self.eq_for_target(&self.active_eq_target())
    }

    fn write_eq_target(
        &mut self,
        target: &eq_store::EqTarget,
        eq: EqualizerSettings,
        persist: bool,
        tx: &mut Tx,
    ) {
        match target {
            eq_store::EqTarget::Global(scope) => {
                match scope {
                    EqScope::Audio => self.settings.audio_eq = eq,
                    EqScope::Video => self.settings.video_eq = eq,
                }
                if persist {
                    if let Err(e) = self.settings.save() {
                        self.feedback(Feedback::Message(format!("设置未保存 · {e}")), 3., tx);
                    }
                }
            }
            eq_store::EqTarget::Playlist(name) => {
                self.eq_store.playlist_set(name, eq);
                if persist {
                    if let Err(e) = self.eq_store.save() {
                        self.feedback(Feedback::Message(format!("均衡器未保存 · {e}")), 3., tx);
                    }
                }
            }
            eq_store::EqTarget::File { key, .. } => {
                self.eq_store.file_set(key, eq);
                if persist {
                    if let Err(e) = self.eq_store.save() {
                        self.feedback(Feedback::Message(format!("均衡器未保存 · {e}")), 3., tx);
                    }
                }
            }
        }
        if self.media.file.is_some() && &self.active_eq_target() == target {
            self.sync_equalizer();
        }
    }

    fn sync_equalizer(&mut self) {
        if self.media.file.is_none() {
            self.last_eq_target = None;
            return;
        }
        let target = self.active_eq_target();
        let gains = self.eq_for_target(&target).active_gains_db();
        self.last_eq_target = Some(target);
        self.send(Command::Equalizer(gains));
    }

    fn toggle_eq(&mut self, target: &eq_store::EqTarget, tx: &mut Tx) {
        let mut eq = self.eq_for_target(target);
        eq.enabled = !eq.enabled;
        self.write_eq_target(target, eq, true, tx);
        tx.animated();
    }

    fn set_eq_preset_entry(&mut self, target: &eq_store::EqTarget, entry_id: &str, tx: &mut Tx) {
        let Some(entry) = self.eq_store.presets.iter().find(|p| p.id == entry_id).cloned() else {
            return;
        };
        let mut eq = self.eq_for_target(target);
        eq.bands = entry.bands;
        eq.preset = EqPreset::ALL
            .into_iter()
            .find(|&p| p != EqPreset::Custom && p.half_db_bands() == entry.bands)
            .unwrap_or(EqPreset::Custom);
        if !eq.is_flat() {
            eq.enabled = true;
        }
        self.write_eq_target(target, eq, true, tx);
        tx.animated();
    }

    fn set_eq_band(
        &mut self,
        target: &eq_store::EqTarget,
        idx: usize,
        half_db: i8,
        persist: bool,
        tx: &mut Tx,
    ) {
        let mut eq = self.eq_for_target(target);
        eq.set_band(idx, half_db);
        self.write_eq_target(target, eq, persist, tx);
        tx.animated();
    }

    fn commit_eq(&mut self, target: &eq_store::EqTarget, tx: &mut Tx) {
        match target {
            eq_store::EqTarget::Global(_) => {
                if let Err(e) = self.settings.save() {
                    self.feedback(Feedback::Message(format!("设置未保存 · {e}")), 3., tx);
                }
            }
            eq_store::EqTarget::Playlist(_) | eq_store::EqTarget::File { .. } => {
                if let Err(e) = self.eq_store.save() {
                    self.feedback(Feedback::Message(format!("均衡器未保存 · {e}")), 3., tx);
                }
            }
        }
        tx.animated();
    }

    fn reset_eq(&mut self, target: &eq_store::EqTarget, tx: &mut Tx) {
        let mut eq = self.eq_for_target(target);
        eq.reset();
        self.write_eq_target(target, eq, true, tx);
        tx.animated();
    }

    fn set_eq_panel_mode(&mut self, mode: EqPanelMode, tx: &mut Tx) {
        self.eq_panel_mode = if self.eq_panel_mode == mode {
            EqPanelMode::None
        } else {
            mode
        };
        self.eq_panel_error = None;
        match self.eq_panel_mode {
            EqPanelMode::Save => {
                if self.eq_save_input.text.trim().is_empty() {
                    let count = self
                        .eq_store
                        .presets
                        .iter()
                        .filter(|p| matches!(p.source, eq_store::EqPresetSource::User))
                        .count()
                        + 1;
                    self.eq_save_input = TextEdit::new(format!("自定义预设 {count}"));
                }
                tx.focus_when_shown("eq-save-input", false);
            }
            EqPanelMode::Import => {
                tx.focus_when_shown("eq-import-input", false);
            }
            _ => {}
        }
        tx.animated();
    }

    fn save_current_eq_preset(&mut self, target: &eq_store::EqTarget, tx: &mut Tx) {
        let eq = self.eq_for_target(target);
        let name = self.eq_save_input.text.trim().to_owned();
        match self.eq_store.save_custom_preset(&name, eq.bands) {
            Ok(_) => {
                self.eq_save_input = TextEdit::default();
                self.eq_panel_mode = EqPanelMode::None;
                self.eq_panel_error = None;
                let _ = self.eq_store.save();
                self.message(format!("已保存预设 · {name}"), tx);
                tx.animated();
            }
            Err(msg) => {
                self.eq_panel_error = Some(msg.into());
                tx.animated();
            }
        }
    }

    fn delete_eq_preset(&mut self, id: &str, tx: &mut Tx) {
        if self.eq_store.delete_preset(id) {
            let _ = self.eq_store.save();
            tx.animated();
        }
    }

    fn restore_builtin_eq_presets(&mut self, tx: &mut Tx) {
        self.eq_store.restore_builtins();
        let _ = self.eq_store.save();
        self.message("已恢复全部系统默认预设", tx);
        tx.animated();
    }

    fn apply_imported_batch(
        &mut self,
        target: &eq_store::EqTarget,
        entries: Vec<eq_store::EqPresetEntry>,
        origin: &str,
        tx: &mut Tx,
    ) {
        let first_name = entries.first().map(|e| e.name.clone());
        let count = self.eq_store.merge_imported(entries);
        if count > 0 {
            let _ = self.eq_store.save();
            if let Some(name) = first_name
                && let Some(id) = self
                    .eq_store
                    .presets
                    .iter()
                    .find(|p| p.name.eq_ignore_ascii_case(&name))
                    .map(|p| p.id.clone())
            {
                self.set_eq_preset_entry(target, &id, tx);
            }
            self.eq_import_input = TextEdit::default();
            self.eq_panel_error = None;
            self.eq_panel_mode = EqPanelMode::None;
            self.message(format!("已从{origin}导入 {count} 个均衡器预设"), tx);
            tx.animated();
        }
    }

    fn import_eq_from_input(&mut self, target: eq_store::EqTarget, tx: &mut Tx) {
        let raw = self.eq_import_input.text.trim().to_owned();
        if raw.is_empty() {
            self.eq_panel_error = Some("请粘贴 GitHub / 在线链接，或直接粘贴 JSON / AutoEQ / AI 预设文本".into());
            tx.animated();
            return;
        }
        if raw.starts_with("http://") || raw.starts_with("https://") {
            self.eq_import_target = Some(target);
            self.eq_panel_error = None;
            if let Err(err) = self.eq_store.start_url_import(raw, self.wake.clone()) {
                self.eq_panel_error = Some(err);
                self.eq_import_target = None;
            }
            tx.animated();
        } else {
            match eq_store::parse_presets_text(&raw, "AI 预设", "AI / 文本") {
                Ok(entries) => self.apply_imported_batch(&target, entries, "文本", tx),
                Err(err) => {
                    self.eq_panel_error = Some(err);
                    tx.animated();
                }
            }
        }
    }

    fn import_eq_from_file(&mut self, target: eq_store::EqTarget, tx: &mut Tx) {
        self.eq_panel_error = None;
        let options = FileDialogOptions {
            title: "导入均衡器预设（支持 JSON / AutoEQ / EqualizerAPO / TXT）".into(),
            ..Default::default()
        }
        .filter("均衡器预设文件", &["json", "txt", "apo", "eq", "cfg"]);
        tx.open_file(options, move |s: &mut Player, result, tx| match result {
            Ok(Some(path)) => match eq_store::read_bounded_text(&path, eq_store::MAX_IMPORT_BYTES) {
                Ok(text) => {
                    let stem = path
                        .file_stem()
                        .and_then(|n| n.to_str())
                        .unwrap_or("导入预设");
                    match eq_store::parse_presets_text(&text, stem, "文件") {
                        Ok(entries) => s.apply_imported_batch(&target, entries, "文件", tx),
                        Err(err) => {
                            s.eq_panel_error = Some(err);
                            tx.animated();
                        }
                    }
                }
                Err(e) => {
                    s.eq_panel_error = Some(format!("无法读取预设文件 · {e}"));
                    tx.animated();
                }
            },
            Ok(None) => {}
            Err(e) => {
                s.eq_panel_error = Some(format!("无法打开文件窗口 · {e}"));
                tx.animated();
            }
        });
    }

    fn export_eq_preset(&mut self, target: &eq_store::EqTarget, export_all: bool, tx: &mut Tx) {
        let entries = if export_all {
            self.eq_store.presets.clone()
        } else {
            let eq = self.eq_for_target(target);
            let name = self
                .eq_store
                .matching_preset(eq.bands)
                .map(|p| p.name.clone())
                .unwrap_or_else(|| target.badge_text());
            vec![eq_store::EqPresetEntry {
                id: "export".into(),
                name,
                bands: eq.bands,
                source: eq_store::EqPresetSource::User,
            }]
        };
        let payload = eq_store::export_presets_json(&entries);
        let default_name = if export_all {
            "player-land-eq-presets.json".to_owned()
        } else {
            format!(
                "{}.json",
                entries[0]
                    .name
                    .replace(['\\', '/', ':', '*', '?', '"', '<', '>', '|'], "_")
            )
        };
        let options = FileDialogOptions {
            title: if export_all {
                "导出全部均衡器预设池".into()
            } else {
                "导出当前均衡器预设".into()
            },
            file_name: Some(default_name),
            ..Default::default()
        }
        .filter("Player Land 均衡器预设 (JSON)", &["json"]);
        tx.save_file(options, move |s: &mut Player, result, tx| match result {
            Ok(Some(path)) => match std::fs::write(&path, &payload) {
                Ok(()) => s.message("已导出均衡器预设", tx),
                Err(e) => s.message(format!("导出失败 · {e}"), tx),
            },
            Ok(None) => {}
            Err(e) => s.message(format!("无法打开保存窗口 · {e}"), tx),
        });
    }

    fn sync_sampling(&self) {
        if self.media.loaded() {
            self.send(Command::MusicMeter(
                self.settings.motion && (self.is_audio_media() || self.has_background_playback()),
            ));
        }
        if let Some(video) = &self.video {
            let enabled = self.media.loaded() && self.settings.accent == Accent::Video;
            video.sampling(if enabled { self.generation } else { 0 });
        }
    }

    fn load(&mut self, tx: &mut Tx) {
        let Some(path) = self.media.file.as_deref() else {
            return;
        };
        self.send(Command::Open(path.to_path_buf()));
        self.sync_equalizer();
        self.position_captions();
        tx.set_title(format!("{} · Player Land", self.name()));
        self.reveal(tx);
    }

    fn browse(&mut self, sub: bool, tx: &mut Tx) {
        self.panel = None;
        self.seek_hover = None;
        self.source_menu = false;
        let mut options = FileDialogOptions {
            title: if sub {
                "打开外挂字幕"
            } else {
                "打开视频"
            }
            .into(),
            ..Default::default()
        };
        if sub {
            options = options.filter(
                "字幕",
                &["srt", "ass", "ssa", "vtt", "sub", "sup", "idx", "lrc"],
            )
        } else {
            options = options.filter("视频与音频", library::MEDIA_EXTS)
        }
        tx.open_file(options, |s: &mut Player, result, tx| match result {
            Ok(Some(file)) => s.open(file, tx),
            Ok(None) => {}
            Err(e) => s.message(format!("无法打开选择窗口 · {e}"), tx),
        });
    }

    fn show(&mut self, panel: Panel) {
        self.seek_hover = None;
        self.hover.clear();
        if panel == Panel::Chapters {
            if self.panel == Some(Panel::Chapters) {
                self.panel = None;
                self.sidebar.close();
            } else {
                self.panel = Some(Panel::Chapters);
                self.sidebar.open_pinned();
            }
        } else {
            self.sidebar.close();
            self.panel = if self.panel == Some(panel) {
                None
            } else {
                Some(panel)
            };
        }
    }

    fn toggle(&mut self, _tx: &mut Tx) {
        self.voice_paused_playback = false;
        if self.panel != Some(Panel::Chapters) {
            self.panel = None;
        }
        if self.media.loaded() {
            self.send(Command::TogglePause);
        }
    }

    fn seek(&mut self, seconds: f64, exact: bool) {
        self.lyric_view.follow();
        self.send(Command::Seek { seconds, exact });
    }

    fn jump(&mut self, amount: f64, tx: &mut Tx) {
        self.send(Command::Jump(amount));
        let delta = match &self.toast {
            Some((Feedback::Jump(prev), _)) if prev.signum() == amount.signum() => prev + amount,
            _ => amount,
        };
        self.feedback(Feedback::Jump(delta), 1.10, tx);
        self.kick_jump_impulse(amount as f32, tx);
    }

    fn change_volume(&mut self, value: f64, tx: &mut Tx) {
        let value = value.round().clamp(0., 100.);
        self.send(Command::Volume(value));
        self.media.volume = value;
        self.media.muted = false;
        if self.island.expanded && self.controls.visible() {
            self.expand_volume_for(1.25, tx);
        }
        let was_vol = matches!(self.toast, Some((Feedback::Volume, _)));
        self.feedback(Feedback::Volume, 1.05, tx);
        if !was_vol {
            tx.animated();
        }
    }

    fn step_volume(&mut self, delta: f64, tx: &mut Tx) {
        let raw = self.media.volume + delta;
        if raw > 100. {
            self.kick_volume_stretch(1., tx);
        } else if raw < 0. {
            self.kick_volume_stretch(-1., tx);
        } else {
            self.set_volume_stretch(0., tx);
        }
        self.change_volume(raw, tx);
    }

    fn drag_volume(&mut self, raw_ratio: f64, dragging: bool, tx: &mut Tx) {
        if dragging {
            let excess = if raw_ratio > 1. {
                (raw_ratio - 1.) as f32
            } else if raw_ratio < 0. {
                raw_ratio as f32
            } else {
                0.
            };
            self.set_volume_stretch(island::rubber_band(excess), tx);
        } else {
            self.set_volume_stretch(0., tx);
        }
        self.change_volume(raw_ratio * 100., tx);
    }

    fn toggle_mute(&mut self, tx: &mut Tx) {
        if self.media.muted || self.media.volume <= 0.5 {
            self.media.muted = false;
            self.send(Command::Mute(false));
            if self.media.volume <= 0.5 {
                self.media.volume = 50.;
                self.send(Command::Volume(50.));
            }
        } else {
            self.media.muted = true;
            self.send(Command::Mute(true));
        }
        if self.island.expanded && self.controls.visible() {
            self.expand_volume_for(1.25, tx);
        }
        self.feedback(Feedback::Volume, 1.05, tx);
        tx.animated();
    }

    fn set_speed(&mut self, rate: f64, tx: &mut Tx) {
        self.media.speed = rate;
        self.send(Command::Speed(rate));
        self.feedback(Feedback::Speed(rate), 1.15, tx);
        tx.animated();
    }

    fn step_speed(&mut self, dir: i32, tx: &mut Tx) {
        const RATES: [f64; 6] = [0.5, 0.75, 1., 1.25, 1.5, 2.];
        let cur = RATES
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                (*a - self.media.speed)
                    .abs()
                    .total_cmp(&(*b - self.media.speed).abs())
            })
            .map(|(i, _)| i)
            .unwrap_or(2);
        let next = (cur as i32 + dir).clamp(0, (RATES.len() - 1) as i32) as usize;
        self.set_speed(RATES[next], tx);
    }

    fn position_captions(&self) {
        if let Some((w, h)) = self.viewport {
            let pos = if self.pip {
                ui::pip_subtitle_position(h, self.island.expanded)
            } else {
                ui::subtitle_position(w, h, self.island.expanded)
            };
            self.send(Command::SubtitlePosition(pos));
        }
    }

    fn reveal(&mut self, tx: &mut Tx) {
        let was_visible = self.controls.visible();
        let was_quiet = self.island.quiet_chrome;
        self.island.quiet_chrome = false;
        if !was_visible {
            tx.animated();
            self.position_captions();
        } else if was_quiet {
            tx.animated();
        }
        self.controls = Controls::shown(tx.clock(), self.settings.delay_ms);
    }

    fn peek(&mut self, tx: &mut Tx) {
        if !self.controls.visible() {
            self.island.quiet_chrome = true;
            tx.animated();
            self.position_captions();
        }
        self.controls = Controls::shown(tx.clock(), self.settings.delay_ms);
    }

    fn hide(&mut self, tx: &mut Tx) {
        // Keep subtitles above the exiting bar. A quick reversal cancels the
        // pending move to the bottom, including on a double-click.
        let restore_captions_at = tx.clock() + f64::from(FADE_OUT);
        self.clear_collapse_timer();
        self.island.expanded = false;
        self.island.quiet_chrome = false;
        self.reset_volume_bar();
        self.island.jump_impulse = 0.;
        self.hover.clear();
        self.controls = Controls::Leaving {
            restore_captions_at,
        };
        tx.wake_at(restore_captions_at);
        self.seek_hover = None;
        self.toast = None;
        tx.animated();
    }

    fn screen_press(&mut self, tx: &mut Tx) {
        if !self.media.loaded() {
            return;
        }
        let press = tx.press_point().map(|p| (p.window_x, p.window_y));
        if let Some(pt) = press {
            self.pointer = Some(pt);
        }
        if self.sidebar_open() {
            self.close_sidebar(tx);
            self.reveal(tx);
        } else if self.panel.take().is_some() || !self.controls.visible() {
            if !self.controls.visible()
                && let (Some((x, y)), Some((w, h))) = (press, self.viewport)
                && self.in_island_zone(x, y, w, h)
            {
                self.expand(tx);
            }
            tx.animated();
            self.reveal(tx);
        } else {
            self.hide(tx);
        }
    }

    fn update_playback(&mut self, next: Snapshot, tx: &mut Tx) -> bool {
        if let Phase::Failed(error) = next.phase {
            self.playback_failed(format!("无法播放 · {error}"), tx);
            return true;
        }
        let lyric_changed = self.lyrics.current.as_ref().is_some_and(|lyrics| {
            lyrics.position_at(self.media.time) != lyrics.position_at(next.time)
        });
        let phase_changed = self.media.phase != next.phase;
        if phase_changed {
            match (&self.media.phase, &next.phase) {
                (Phase::Playing, Phase::Paused) => {
                    if !self.island.expanded || !self.controls.visible() {
                        self.feedback(Feedback::Paused, 0.56, tx);
                    }
                    if !self.controls.visible() {
                        if self.settings.quiet_keys {
                            self.peek(tx);
                        } else {
                            self.reveal(tx);
                        }
                    } else {
                        self.controls = Controls::shown(tx.clock(), self.settings.delay_ms);
                    }
                }
                (Phase::Paused, Phase::Playing) => {
                    if !self.island.expanded || !self.controls.visible() {
                        self.feedback(Feedback::Playing, 0.56, tx);
                    }
                    if !self.controls.visible() {
                        if self.settings.quiet_keys {
                            self.peek(tx);
                        } else {
                            self.reveal(tx);
                        }
                    } else {
                        self.controls = Controls::shown(tx.clock(), self.settings.delay_ms);
                    }
                }
                _ => self.reveal(tx),
            }
            tx.animated();
        } else if lyric_changed {
            tx.animated();
        } else if (self.controls.visible() || self.is_audio_media())
            && self.scrub.is_none()
            && next.playing()
        {
            // Interpolate only ordinary playback ticks. A seek or a discontinuity
            // must land immediately, with no sweep across the rest of the movie.
            let step = (next.time - self.media.time) / next.speed;
            if step > 0. && step <= 0.125 {
                tx.motion_curve(Curve::linear(step as f32));
                tx.animated();
            }
        }
        let prev_time = self.media.time;
        let prev_phase = self.media.phase.clone();
        let prev_video = self.media.video.clone();
        let changed = self.media.loaded() != next.loaded() || self.media.is_audio_only() != next.is_audio_only();
        self.media = next;
        if self.media.loaded() {
            self.switching_media = false;
        }
        if phase_changed && matches!(self.media.phase, Phase::Paused | Phase::Ended) {
            self.remember_position();
        }
        if changed {
            self.sync_sampling()
        }
        if self.media.loaded() && self.last_eq_target.as_ref() != Some(&self.active_eq_target()) {
            self.sync_equalizer();
        }
        if self.is_audio_media() {
            self.sync_audio_assets();
        }
        if self.is_mini() && self.media.loaded() {
            let desired = if self.is_audio_media() {
                MiniMode::AudioIsland
            } else {
                MiniMode::VideoPip
            };
            if desired != self.mini_mode {
                self.switch_mini_mode(desired, tx);
            } else if self.pip && self.media.video != prev_video && self.media.video.is_some() {
                self.sync_pip_aspect(tx);
            }
        }
        // A-B loop playback bounce.
        if let AbLoop::Range { a, b } = self.ab_loop
            && ((self.media.playing() && prev_time < b && self.media.time >= b)
                || (self.media.phase == Phase::Ended
                    && self.media.duration > 0.
                    && b >= self.media.duration - 0.25))
        {
            self.seek(a, true);
            if self.media.phase == Phase::Ended {
                self.send(Command::TogglePause);
            }
            return true;
        }
        // Auto-advance / loop on natural end of playback.
        if prev_phase == Phase::Playing && self.media.phase == Phase::Ended {
            let order = self.settings.play_order;
            if order == PlayOrder::LoopOne {
                self.seek(0., true);
                self.send(Command::TogglePause);
            } else {
                let seed =
                    (tx.clock().to_bits()) ^ self.generation.wrapping_mul(0x517cc1b727220a95);
                if let Some(next_idx) = self.queue.pick_next(order, false, seed) {
                    if next_idx == self.queue.index && self.queue.items.len() == 1 {
                        self.seek(0., true);
                        self.send(Command::TogglePause);
                    } else {
                        self.open_queue_index(next_idx, Some(true), tx);
                    }
                }
            }
        }
        // The music page keeps following the track even after the dock auto-hides.
        lyric_changed || phase_changed
    }

    fn check_for_updates(&mut self, manual: bool, tx: &mut Tx) {
        if self.updater.available().is_some() && manual {
            self.updater.open_expanded();
            tx.animated();
            return;
        }
        self.updater.start_check(
            manual,
            self.settings.experimental_mode,
            self.wake.clone(),
        );
        tx.animated();
    }

    fn start_update_install(&mut self, tx: &mut Tx) {
        self.updater.start_download_and_install(self.wake.clone());
        tx.animated();
    }

    fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let dt = (now - self.now) as f32;
        self.now = now;
        if !self.updater.startup_checked && self.wake.is_some() {
            self.updater.startup_checked = true;
            self.updater.start_check(
                false,
                self.settings.experimental_mode,
                self.wake.clone(),
            );
        }
        let prev_exp_rem = self.settings_ui.exp_unlock_remaining_secs(now - f64::from(dt));
        let cur_exp_rem = self.settings_ui.exp_unlock_remaining_secs(now);
        let exp_countdown_changed = self.settings_ui.exp_unlock_modal && prev_exp_rem != cur_exp_rem;
        let decode_covers =
            self.showing_home() || self.playlist_picker || self.sidebar_open() || self.is_audio_media();
        let mut dirty = exp_countdown_changed
            || self
                .wake
                .as_ref()
                .is_some_and(|wake| self.covers.poll(wake, decode_covers));
        if self.settings_ui.exp_unlock_modal && cur_exp_rem > 0 {
            tx.wake_after(std::time::Duration::from_millis(200));
        }
        if let Some(ev) = self.updater.poll() {
            match ev {
                updater::UpdateEvent::Available(_) | updater::UpdateEvent::Progress => {
                    tx.animated();
                }
                updater::UpdateEvent::ReadyToRestart => {
                    self.remember_position();
                    let _ = self.library.save();
                    let _ = self.eq_store.save();
                    tx.close_window();
                }
                updater::UpdateEvent::ManualUpToDate => {
                    self.message(format!("当前已是最新版本 (v{})", updater::CURRENT_VERSION), tx);
                }
                updater::UpdateEvent::ManualFailed(err)
                | updater::UpdateEvent::DownloadFailed(err) => {
                    self.message(err, tx);
                }
            }
            dirty = true;
        }
        if self.lyrics.poll() {
            tx.animated();
            dirty = true;
        }
        let voice_events = self.voice.poll();
        if !voice_events.is_empty() {
            for ev in voice_events {
                match ev {
                    voice::VoiceEvent::DownloadProgress
                    | voice::VoiceEvent::SessionChanged
                    | voice::VoiceEvent::TestFinished => {
                        tx.animated();
                    }
                    voice::VoiceEvent::Installed {
                        version,
                        from_local,
                    } => {
                        self.settings_ui.sync_voice_inputs(&self.voice.config);
                        if !self.settings.voice_input_enabled {
                            let next = Settings {
                                voice_input_enabled: true,
                                ..self.settings
                            };
                            self.apply_settings(next, tx);
                        }
                        let msg = if from_local {
                            format!("已从本地 experimental 目录安装语音输入模块 v{version}")
                        } else {
                            format!("已安装语音输入模块 v{version}，填入 API 配置即可使用")
                        };
                        self.message(msg, tx);
                        tx.animated();
                    }
                    voice::VoiceEvent::DictationFailed(err) => {
                        self.resume_voice_paused_playback();
                        self.restore_voice_search(tx);
                        if !err.is_empty() {
                            self.message(err, tx);
                        }
                    }
                    voice::VoiceEvent::InstallFailed(err) => {
                        self.message(err, tx);
                        tx.animated();
                    }
                    voice::VoiceEvent::Partial { target, text } => match target {
                        voice::VoiceTarget::HomeSearch => {
                            self.home_search = TextEdit::new(&text);
                            self.home_search_idx = 0;
                            if self.home_drawer == Some(HomeDrawer::NewPlaylist) {
                                self.playlist_modal = None;
                                self.home_drawer = None;
                            }
                            self.hover.clear();
                            tx.animated();
                        }
                        voice::VoiceTarget::AudioIslandSearch => {
                            self.island.audio_island_search = TextEdit::new(&text);
                            self.island.audio_island_search_idx = 0;
                            if let Some(ov) = audio_overlay() {
                                let text_clone = text.clone();
                                ov.update(move |st, otx| {
                                    st.search_open = true;
                                    st.hovered = true;
                                    st.search = TextEdit::new(&text_clone);
                                    st.search_idx = 0;
                                    otx.animated();
                                });
                            }
                            tx.animated();
                        }
                    },
                    voice::VoiceEvent::Transcribed { target, text } => {
                        self.voice_pre_text = None;
                        self.resume_voice_paused_playback();
                        match target {
                            voice::VoiceTarget::HomeSearch => {
                                self.home_search = TextEdit::new(&text);
                                self.home_search_idx = 0;
                                if self.home_drawer == Some(HomeDrawer::NewPlaylist) {
                                    self.playlist_modal = None;
                                    self.home_drawer = None;
                                }
                                self.hover.clear();
                                tx.focus_when_shown("home-search", false);
                                tx.animated();
                            }
                            voice::VoiceTarget::AudioIslandSearch => {
                                self.island.audio_island_search = TextEdit::new(&text);
                                self.island.audio_island_search_idx = 0;
                                if let Some(ov) = audio_overlay() {
                                    let text_clone = text.clone();
                                    ov.update(move |st, otx| {
                                        st.search_open = true;
                                        st.hovered = true;
                                        st.search = TextEdit::new(&text_clone);
                                        st.search_idx = 0;
                                        otx.focus_when_shown("audio-island-search", false);
                                        otx.animated();
                                    });
                                }
                                tx.animated();
                            }
                        }
                    }
                }
            }
            dirty = true;
        }
        if self.voice_wave.update(
            self.voice.session,
            self.voice.live_level(),
            dt,
            self.settings.motion,
        ) {
            dirty = true;
            if self.settings.motion {
                tx.wake_after(std::time::Duration::from_millis(8));
            }
        }
        if let Some(import_res) = self.eq_store.take_import_result() {
            let target = self
                .eq_import_target
                .take()
                .unwrap_or_else(|| self.active_eq_target());
            match import_res {
                Ok(batch) => self.apply_imported_batch(&target, batch.entries, &batch.origin, tx),
                Err(err) => {
                    self.eq_panel_error = Some(err);
                    tx.animated();
                }
            }
            dirty = true;
        }
        dirty |= self.lyric_view.poll(now, tx);
        if let Some(frame) = &self.return_frame {
            if self.settings.motion && now - frame.start < RETURN_DURATION {
                tx.wake_after(std::time::Duration::from_millis(8));
            } else if !self.covers.pending(&frame.key) {
                // Long GOPs can take longer to decode than the fade. Until then
                // the row keeps the same picture, with no further animation ticks.
                self.return_frame = None;
            }
            dirty = true;
        }
        if let Some(status) = self.video.as_ref().and_then(|v| v.status.try_recv().ok()) {
            match status {
                video::Status::Ready => {
                    self.ready = true;
                    self.load(tx);
                }
                video::Status::NoColor(e) => self.message(e, tx),
                video::Status::Failed(e) => {
                    self.playback_failed(format!("视频渲染失败 · {e}"), tx);
                    self.ready = false;
                    self.video = None;
                    self.engine = None;
                }
            }
            dirty = true;
        }
        if self.ready
            && let Some(update) = self.engine.as_ref().and_then(Engine::take_update)
            // Drain updates left over from Stop without reopening the previous video.
            && self.media.file.is_some()
            && (update.state.file == self.media.file || matches!(update.state.phase, Phase::Failed(_)))
        {
            dirty |= self.update_playback(update.state, tx);
            if self.media.file.is_some() {
                if let Some(msg) = update.warning {
                    self.message(format!("操作失败 · {msg}"), tx);
                }
                dirty |= (!self.showing_home() && self.controls.visible())
                    || self.is_audio_media()
                    || self.has_background_playback()
                    || self.toast.is_some();
            }
        }
        if let Some(due) = self.window_size_save_at {
            if now >= due {
                self.window_size_save_at = None;
                let _ = self.settings.save();
            } else {
                tx.wake_at(due);
            }
        }
        if let Some((_, due)) = &self.toast {
            if now >= *due {
                self.toast = None;
                tx.animated();
                dirty = true;
            } else {
                tx.wake_at(*due);
            }
        }
        if let Some(sample) = self.video.as_ref().and_then(|v| v.samples.try_recv().ok())
            && sample.generation == self.generation
            && self.settings.accent == Accent::Video
            && self.media.loaded()
        {
            let palette = palette::extract(&sample.pixels[..]);
            self.last_music_hue = palette::hue_degrees(palette.accent).or(self.last_music_hue);
            if self.media.playing() {
                self.adaptive.sample(palette, now);
            } else {
                self.adaptive.set_target(palette, now);
            }
            dirty |= self.controls.visible() || self.has_background_playback();
        }
        dirty |= self.sync_audio_palette(now);
        if (self.is_audio_media() || self.has_background_playback()) && self.settings.motion {
            let mut signal = if self.media.playing() {
                self.media.music
            } else {
                Default::default()
            };
            // Keep video background aurora gently breathing with live frame colors even on
            // silent or dialogue-quiet scenes; settles cleanly to 0 when paused.
            if self.has_background_playback()
                && !self.is_audio_media()
                && self.media.playing()
                && signal.energy < 0.28
            {
                signal.energy = 0.34;
                signal.bands = [0.28, 0.34, 0.30, 0.26, 0.32, 0.36, 0.30, 0.28, 0.32, 0.26];
            }
            if self.music_light.advance(dt, signal) {
                dirty = true;
                tx.wake_after(std::time::Duration::from_millis(16));
            }
        } else {
            self.music_light = Default::default();
        }
        if ((!self.showing_home() && self.controls.visible())
            || self.is_audio_media()
            || (self.has_background_playback() && self.media.playing()))
            && self.settings.motion
            && self.settings.accent == Accent::Video
            && self.adaptive.animating(now)
        {
            dirty = true;
            tx.wake_after(std::time::Duration::from_millis(16));
        }
        let changed = dirty | self.poll_island(now, tx);
        if self.is_audio_island() {
            self.sync_audio_overlay();
        }
        changed
    }

    fn key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        let mut quiet = false;
        match &event.key {
            Key::Escape if self.voice.is_busy() => {
                self.cancel_voice_dictation(tx);
                return true;
            }
            Key::Escape if self.updater.expanded => {
                self.updater.expanded = false;
                tx.animated();
                return true;
            }
            Key::Escape if self.context_menu.is_some() => {
                self.close_context_menu(tx);
                return true;
            }
            Key::Escape if self.playlist_modal.is_some() => {
                self.close_playlist_modal(tx);
                return true;
            }
            _ if self.playlist_modal.is_some() => return false,
            Key::Function(1) => {
                self.open_settings(SettingsTab::Help, tx);
                return true;
            }
            Key::Function(2) => {
                self.appearance(!self.settings_ui.is_open(), tx);
                return true;
            }
            _ if self.settings_ui.is_open() => return self.settings_key(event, tx),
            Key::Command('o') if self.playlist_picker => {
                self.browse(false, tx);
                return true;
            }
            Key::Command('f') if self.playlist_picker => {
                self.source_menu = false;
                self.hover.clear();
                tx.focus_when_shown("home-search", true);
                return true;
            }
            Key::Escape if self.playlist_picker && self.source_menu => {
                self.source_menu = false;
                self.hover.clear();
                tx.animated();
                return true;
            }
            Key::Escape if self.playlist_picker && !self.home_search.text.is_empty() => {
                self.clear_home_search(tx);
                return true;
            }
            Key::Escape if self.playlist_picker => {
                self.close_playlist_picker(tx);
                return true;
            }
            _ if self.playlist_picker => return false,
            Key::Command('o') if self.omni_overlay => {
                self.browse(false, tx);
                return true;
            }
            Key::Command('f') if self.omni_overlay => {
                tx.focus_when_shown("home-search", true);
                return true;
            }
            Key::Escape if self.omni_overlay && !self.home_search.text.is_empty() => {
                self.clear_home_search(tx);
                return true;
            }
            Key::Escape if self.omni_overlay => {
                self.close_omni_overlay(tx);
                return true;
            }
            _ if self.omni_overlay => return false,
            Key::Command('o') => self.browse(false, tx),
            Key::Command('w') if !self.showing_home() && self.media.file.is_some() => self.home(tx),
            Key::Command('f') if !self.showing_home() && self.media.file.is_some() => {
                self.open_omni_overlay(tx);
                return true;
            }
            Key::Escape if self.source_menu => {
                self.source_menu = false;
                self.hover.clear();
                tx.animated();
            }
            Key::Command('f') if self.showing_home() => {
                self.source_menu = false;
                self.hover.clear();
                tx.focus_when_shown("home-search", true);
            }
            Key::Escape if self.showing_home() && !self.home_search.text.is_empty() => {
                self.clear_home_search(tx);
            }
            Key::Escape if self.showing_home() && self.home_drawer.is_some() => {
                self.close_home_drawer(tx);
            }
            Key::Escape if self.showing_home() && tx.focused() == Some("home-search") => {
                tx.blur();
            }
            Key::Media(MediaKey::PlayPause) if self.has_background_playback() => {
                self.toggle(tx);
                return true;
            }
            Key::Media(MediaKey::Previous) if self.has_background_playback() => {
                self.prev_video(tx);
                return true;
            }
            Key::Media(MediaKey::Next) if self.has_background_playback() => {
                self.next_video(tx);
                return true;
            }
            Key::Text(s)
                if s == " "
                    && self.has_background_playback()
                    && tx.focused() != Some("home-search") =>
            {
                self.toggle(tx);
                return true;
            }
            Key::Text(s)
                if s.eq_ignore_ascii_case("p")
                    && self.has_background_playback()
                    && tx.focused() != Some("home-search") =>
            {
                self.toggle_mini(tx);
                return true;
            }
            _ if self.showing_home() => return false,
            Key::Escape if self.media.file.is_some() && !self.media.loaded() => {
                self.stop_background(tx);
            }
            _ if !self.media.loaded() => return false,
            Key::Tab if !self.controls.visible() || !self.island.expanded => {
                self.expand(tx);
                tx.focus_when_shown("play", true)
            }
            Key::Text(s) if s == " " => {
                self.toggle(tx);
                quiet = true;
            }
            Key::Media(MediaKey::PlayPause) => {
                self.toggle(tx);
                quiet = true;
            }
            Key::Right if event.mods.shift => {
                self.next_video(tx);
                quiet = true;
            }
            Key::Left if event.mods.shift => {
                self.prev_video(tx);
                quiet = true;
            }
            Key::PageUp | Key::Media(MediaKey::Previous) => {
                self.prev_video(tx);
                quiet = true;
            }
            Key::PageDown | Key::Media(MediaKey::Next) => {
                self.next_video(tx);
                quiet = true;
            }
            Key::Right => {
                self.jump(self.settings.jump_secs as f64, tx);
                quiet = true;
            }
            Key::Left => {
                self.jump(-(self.settings.jump_secs as f64), tx);
                quiet = true;
            }
            Key::Up => {
                self.step_volume(self.settings.volume_step as f64, tx);
                quiet = true;
            }
            Key::Down => {
                self.step_volume(-(self.settings.volume_step as f64), tx);
                quiet = true;
            }
            Key::Text(s) if s.eq_ignore_ascii_case("f") => {
                if self.is_mini() {
                    self.restore_main_window(false, tx);
                    tx.set_full_screen(true);
                } else {
                    tx.toggle_full_screen();
                }
            }
            Key::Text(s) if s.eq_ignore_ascii_case("p") => {
                self.toggle_mini(tx);
            }
            Key::Text(s) if s.eq_ignore_ascii_case("l") => {
                self.cycle_play_order(tx);
                quiet = true;
            }
            Key::Text(s) if s.eq_ignore_ascii_case("r") => {
                self.rotate_video(tx);
                quiet = true;
            }
            Key::Text(s) if s.eq_ignore_ascii_case("a") => {
                self.cycle_ab_loop(tx);
                quiet = true;
            }
            Key::Text(s) if s == "," => {
                self.frame_step(false, tx);
                quiet = true;
            }
            Key::Text(s) if s == "." => {
                self.frame_step(true, tx);
                quiet = true;
            }
            Key::Text(s) if s.eq_ignore_ascii_case("m") => {
                self.toggle_mute(tx);
                quiet = true;
            }
            Key::Text(s) if s == "[" => {
                self.step_speed(-1, tx);
                quiet = true;
            }
            Key::Text(s) if s == "]" => {
                self.step_speed(1, tx);
                quiet = true;
            }
            Key::Text(s) if s == "\\" => {
                self.set_speed(1., tx);
                quiet = true;
            }
            Key::Text(s) if s.eq_ignore_ascii_case("c") => {
                if !self.is_mini() {
                    self.toggle_sidebar_pinned(tx);
                }
            }
            Key::Text(s) if s.eq_ignore_ascii_case("s") => {
                if !self.is_mini() {
                    self.expand(tx);
                    self.show(Panel::Tracks);
                }
            }
            Key::Text(s) if s.eq_ignore_ascii_case("e") => {
                if !self.is_mini() {
                    self.expand(tx);
                    self.show(Panel::Equalizer);
                    tx.animated();
                }
            }
            Key::Text(s) if s.eq_ignore_ascii_case("i") => {
                if !self.is_mini() {
                    self.expand(tx);
                    self.show(Panel::Info);
                    tx.animated();
                }
            }
            Key::Escape => {
                if self.sidebar.switcher_open {
                    self.sidebar.switcher_open = false;
                    tx.animated();
                } else if self.sidebar_open() && !self.sidebar.search.text.is_empty() {
                    self.sidebar.search = TextEdit::default();
                    tx.animated();
                } else if self.sidebar_open() {
                    self.close_sidebar(tx);
                } else if self.panel.take().is_some() {
                    tx.animated();
                } else if self.is_mini() {
                    self.exit_mini(tx);
                } else {
                    tx.set_full_screen(false)
                }
            }
            _ => return false,
        }
        if !self.showing_home() && self.media.loaded() {
            if quiet && self.settings.quiet_keys {
                self.peek(tx);
            } else {
                self.reveal(tx);
            }
        }
        true
    }
}

fn main() {
    rune::gpu::register_wgsl_compiler();
    rune::set_app_icon_resource(1);
    #[cfg(feature = "playback-test")]
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--test-playback")) {
        playback_test::native_player();
        return;
    }
    let initial_settings = Settings::initial();
    let mut app = player_window(
        AppSpec::new(
            "Player Land",
            initial_settings.startup_window_size(),
            || Player::new(std::env::args_os().nth(1).map(PathBuf::from)),
            ui::view,
        ),
        Player::poll,
    );
    store_main_app(app.handle());
    let overlay = app.overlay(
        OverlaySpec::new(
            "Player Land Music Island",
            (ui::AUDIO_OVERLAY_W, ui::AUDIO_OVERLAY_H),
            ui::audio_overlay_view,
        )
        .compositor(rune::compose::StatelessCompositor::new(
            ui::LiquidGlassCompositor::new_desktop(),
        ))
        .edge(ScreenEdge::Top)
        .margin(2.0)
        .align(Align::Center)
        .poll(ui::audio_overlay_poll)
        .options(OverlayOptions {
            input: OverlayInput::Regions,
            keys: KeyPolicy::OnDemand,
            ..Default::default()
        })
        .animate_reveal(),
        ui::AudioOverlayState::default(),
    );
    store_audio_overlay(overlay);
    ui::desktop_backdrop::set_on_frame(|| {
        if let Some(ov) = audio_overlay() {
            ov.update(|st, _| {
                st.backdrop_gen = st.backdrop_gen.wrapping_add(1);
            });
        }
    });
    app.run();
}

fn player_window(
    mut spec: AppSpec<Player>,
    poll: fn(&mut Player, f64, &mut Tx) -> bool,
) -> App<Player> {
    spec.min_size = Some((400., 280.));
    spec.setup = Some(Player::setup);
    spec.on_key = Some(Player::key);
    spec.poll = Some(poll);
    spec.fonts = system_font::FONTS;
    spec.families = system_font::families();
    App::new(spec)
        .effect_compositor(ui::LiquidGlassCompositor::new())
        .prewarm_effects(
            rune::PrewarmEffects::ISOLATION
                | rune::PrewarmEffects::LAYER_BLUR
                | rune::PrewarmEffects::BACKDROP_BLUR
                | rune::PrewarmEffects::AFFINE
                | rune::PrewarmEffects::MASK
                | rune::PrewarmEffects::SCROLL_FADE_BLUR,
        )
        .prewarm_shaders(ui::prewarm_shader_specs())
        .on_window(|handle| store_main_window(handle.clone()))
        .on_close(|s, _| {
            s.remember_position();
            s.flush_window_size();
        })
        .tab_visits_controls(true)
        .titlebar(Titlebar::new(48.).controls(false))
        .window_options(WindowOptions::default().transparent(true))
        .window_backdrop(Settings::initial().backdrop())
        .color_scheme(Settings::initial().scheme)
}
