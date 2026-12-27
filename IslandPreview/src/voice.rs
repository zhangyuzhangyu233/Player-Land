//! Offline speech stays in this process. Only custom API requests use the optional helper.
mod hotwords;
mod native;
pub(crate) use hotwords::MediaTags;
use player_land_voice::capture::{CMD_RUNNING, CMD_STOP, CMD_CANCEL};
use std::sync::atomic::AtomicU8;
#[path = "../../experimental/voice-input/src/endpoint.rs"]
mod endpoint;
use endpoint::ApiProtocol;
use rune::Waker;
use std::collections::VecDeque;
use std::fs;
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

pub const MODULE_ID: &str = "voice-input";
pub const MODULE_BINARY: &str = "player-land-voice.exe";
pub const MODULE_REPO_URL: &str =
    "https://github.com/zhangyuzhangyu233/Player-Land/tree/main/experimental/voice-input";
pub const DOWNLOAD_URLS: [&str; 2] = [
    "https://github.com/zhangyuzhangyu233/Player-Land/releases/latest/download/player-land-voice-windows-x64.exe",
    "https://raw.githubusercontent.com/zhangyuzhangyu233/Player-Land/main/experimental/voice-input/dist/player-land-voice.exe",
];

const MAX_BINARY_BYTES: u64 = 16 * 1024 * 1024; // 16 MB safety ceiling

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoiceTarget {
    HomeSearch,
    AudioIslandSearch,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VoiceConfig {
    pub use_api: bool,
    pub endpoint: String,
    pub api_key: String,
    pub model: String,
    /// Optional explicit WinMM microphone device name; empty means automatic (with silent virtual mic failover).
    pub mic_device: String,
}

impl VoiceConfig {
    pub fn is_deepseek(&self) -> bool {
        self.use_api
            && self
                .endpoint_info()
                .is_ok_and(|ep| ep.protocol == ApiProtocol::DeepSeekAsr)
    }

    fn endpoint_info(&self) -> Result<endpoint::Endpoint, &'static str> {
        if !self.use_api {
            return endpoint::resolve(endpoint::OFFLINE, "", "");
        }
        if self.endpoint.trim() == endpoint::OFFLINE {
            return Err("请选择 Windows 离线听写或输入 API 地址");
        }
        endpoint::resolve(&self.endpoint, &self.model, &self.api_key)
    }

    fn resolved_endpoint(&self) -> Result<String, &'static str> {
        let ep = self.endpoint_info()?;
        if !ep.local && self.api_key.trim().is_empty() {
            return Err("请填写 API Key");
        }
        if self.use_api && ep.protocol != ApiProtocol::DeepSeekAsr && self.model.trim().is_empty() {
            return Err("请填写语音听写模型名称");
        }
        Ok(ep.url)
    }

    pub fn is_ready(&self) -> bool {
        self.resolved_endpoint().is_ok()
    }

    pub fn status_hint(&self) -> &'static str {
        match self.resolved_endpoint() {
            Err(err) => err,
            Ok(_) if !self.use_api => "离线识别，录音不会上传",
            Ok(_) => "已配置，测试将提交一段静音，服务商可能收费",
        }
    }

    fn command(&self, bin: &Path) -> Result<Command, &'static str> {
        let mut cmd = Command::new(bin);
        cmd.args(["--endpoint", &self.resolved_endpoint()?]);
        if self.use_api {
            cmd.env("KTP_VOICE_API_KEY", self.api_key.trim());
            if !self.is_deepseek() {
                cmd.args(["--model", self.model.trim()]);
            }
        } else {
            cmd.env_remove("KTP_VOICE_API_KEY");
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        Ok(cmd)
    }

    pub fn format_ini(&self) -> String {
        format!(
            "use_api={}\nendpoint={}\napi_key={}\nmodel={}\nmic_device={}\n",
            self.use_api,
            self.endpoint.trim().replace(['\r', '\n'], ""),
            self.api_key.trim().replace(['\r', '\n'], ""),
            self.model.trim().replace(['\r', '\n'], ""),
            self.mic_device.trim().replace(['\r', '\n'], ""),
        )
    }

    pub fn parse_ini(raw: &str) -> Self {
        let mut cfg = Self::default();
        for line in raw.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                match k.trim() {
                    "use_api" => cfg.use_api = v.trim() == "true",
                    "endpoint" => cfg.endpoint = v.trim().to_owned(),
                    "api_key" => cfg.api_key = v.trim().to_owned(),
                    "model" => cfg.model = v.trim().to_owned(),
                    "mic_device" => cfg.mic_device = v.trim().to_owned(),
                    _ => {}
                }
            }
        }
        cfg
    }

    pub fn load_from(path: &Path) -> Self {
        match fs::read_to_string(path) {
            Ok(data) => Self::parse_ini(&data),
            Err(_) => Self::default(),
        }
    }

    pub fn save_to(&self, path: &Path) -> io::Result<()> {
        if cfg!(test) || cfg!(feature = "playback-test") {
            return Ok(());
        }
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }
        let temp = path.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&temp, self.format_ini())?;
        fs::rename(temp, path)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum VoiceInstallState {
    #[default]
    NotInstalled,
    Downloading {
        downloaded: u64,
        total: Option<u64>,
    },
    Installed {
        version: String,
    },
    Failed(String),
}

impl VoiceInstallState {
    pub fn is_installed(&self) -> bool {
        matches!(self, Self::Installed { .. })
    }

    pub fn is_downloading(&self) -> bool {
        matches!(self, Self::Downloading { .. })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum VoiceSessionState {
    #[default]
    Idle,
    Recording {
        target: VoiceTarget,
    },
    Transcribing {
        target: VoiceTarget,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum VoiceTestState {
    #[default]
    Idle,
    Testing,
    Ok {
        latency_ms: u64,
    },
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VoiceEvent {
    DownloadProgress,
    Installed { version: String, from_local: bool },
    InstallFailed(String),
    TestFinished,
    SessionChanged,
    Partial { target: VoiceTarget, text: String },
    Transcribed { target: VoiceTarget, text: String },
    DictationFailed(String),
}

/// Keep titles and filename extensions intact. Only strip explicit spoken search/play commands
/// when followed by non-empty target text.
pub(crate) fn spoken_query(text: &str) -> &str {
    let phrase = text
        .trim()
        .trim_end_matches(['。', '，', '！', '？', '!', '?'])
        .trim();
    let prefixes = [
        "请帮我搜索一下",
        "请帮我搜索",
        "帮我搜索一下",
        "帮我搜索",
        "请帮我找一下",
        "帮我找一下",
        "帮我查一下",
        "请帮我播放",
        "帮我播放",
        "请搜索",
        "搜索一下",
        "搜索",
        "请播放",
        "播放一下",
        "播放",
        "我想听",
        "听一下",
        "找一下",
        "打开",
    ];
    for prefix in prefixes {
        if let Some(title) = phrase.strip_prefix(prefix) {
            let title = title
                .trim_start_matches([' ', '，', ',', '：', ':'])
                .trim_matches(['《', '》', '“', '”']);
            if !title.is_empty() {
                return title;
            }
        }
    }
    if phrase.is_empty() {
        text.trim()
    } else {
        phrase
    }
}

enum WorkerMsg {
    MediaTags(Arc<MediaTags>),
    DownloadProgress { downloaded: u64, total: Option<u64> },
    Installed { version: String, from_local: bool },
    InstallFailed(String),
    TestFinished(u64, Result<u64, String>),
    Ready,
    Partial { target: VoiceTarget, text: String },
    Transcribing,
    Transcribed { target: VoiceTarget, text: String },
    DictationFailed(String),
}

struct ActiveWorker {
    child: Child,
    stdin: Option<ChildStdin>,
}

pub struct VoiceService {
    pub install: VoiceInstallState,
    pub session: VoiceSessionState,
    pub config: VoiceConfig,
    pub mic_devices: Vec<String>,
    pub test_state: VoiceTestState,
    test_generation: u64,
    dictation: Arc<Mutex<VecDeque<WorkerMsg>>>,
    pub last_error: Option<String>,
    level_bits: Arc<AtomicU32>,
    mailbox: Arc<Mutex<VecDeque<WorkerMsg>>>,
    worker: Option<ActiveWorker>,
    native_command: Option<Arc<AtomicU8>>,
    pub(crate) media_tags: Arc<MediaTags>,
}

impl Default for VoiceService {
    fn default() -> Self {
        Self::initial()
    }
}

impl Drop for VoiceService {
    fn drop(&mut self) {
        self.kill_worker();
        native::shutdown();
    }
}

impl VoiceService {
    pub fn module_dir() -> Option<PathBuf> {
        let base = if cfg!(windows) {
            std::env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)
                .or_else(|| std::env::var_os("APPDATA").map(PathBuf::from))
        } else {
            std::env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        }?;
        Some(base.join("KTP-Island").join("experimental").join(MODULE_ID))
    }

    pub fn binary_path() -> Option<PathBuf> {
        Some(Self::module_dir()?.join(MODULE_BINARY))
    }

    pub fn config_path() -> Option<PathBuf> {
        Some(Self::module_dir()?.join("config.ini"))
    }

    pub fn initial() -> Self {
        let (install, config, mic_devices) = if cfg!(test) || cfg!(feature = "playback-test") {
            (
                VoiceInstallState::NotInstalled,
                VoiceConfig::default(),
                Vec::new(),
            )
        } else {
            let bin_opt = Self::binary_path().filter(|p| p.is_file());
            // Avoid launching the API executable at startup. Probe its version only on installation.
            let install = if bin_opt.is_some() {
                VoiceInstallState::Installed { version: String::new() }
            } else {
                VoiceInstallState::NotInstalled
            };
            let config = Self::config_path()
                .map(|p| VoiceConfig::load_from(&p))
                .unwrap_or_default();
            // Defer WinMM microphone enumeration until the user opens the mic dropdown so cold
            // startup stays completely free of audio-driver queries.
            (install, config, Vec::new())
        };

        Self {
            install,
            session: VoiceSessionState::Idle,
            config,
            mic_devices,
            test_state: VoiceTestState::Idle,
            test_generation: 0,
            dictation: Arc::default(),
            last_error: None,
            level_bits: Arc::new(AtomicU32::new(0)),
            mailbox: Arc::new(Mutex::new(VecDeque::new())),
            worker: None,
            native_command: None,
            media_tags: Arc::default(),
        }
    }

    pub fn refresh_microphones(&mut self) {
        if cfg!(test) || cfg!(feature = "playback-test") {
            return;
        }
        self.mic_devices = probe_microphones();
    }

    /// Pre-warms the in-process SAPI recognizer asynchronously when offline dictation is active
    /// so the very first voice search starts without cold-load latency.
    pub fn warmup_offline(&self) {
        if cfg!(test) || cfg!(feature = "playback-test") || self.config.use_api {
            return;
        }
        native::warmup_async();
    }

    /// Releases any warm in-process SAPI COM resources immediately.
    pub fn shutdown_offline(&self) {
        native::shutdown();
    }

    pub fn is_installed(&self) -> bool {
        self.install.is_installed()
    }

    pub fn is_recording(&self) -> bool {
        matches!(self.session, VoiceSessionState::Recording { .. })
    }

    pub fn is_transcribing(&self) -> bool {
        matches!(self.session, VoiceSessionState::Transcribing { .. })
    }

    pub fn is_busy(&self) -> bool {
        !matches!(self.session, VoiceSessionState::Idle)
    }

    pub fn live_level(&self) -> f32 {
        f32::from_bits(self.level_bits.load(Ordering::Relaxed)).clamp(0.0, 1.0)
    }

    #[cfg(feature = "playback-test")]
    pub fn set_preview_level(&self, level: f32) {
        self.level_bits
            .store(level.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    pub fn save_config(&mut self) {
        self.last_error = match Self::config_path() {
            Some(path) => self
                .config
                .save_to(&path)
                .err()
                .map(|e| format!("无法保存听写配置 · {e}")),
            None => Some("无法定位本地听写配置目录".into()),
        };
    }

    pub fn clear_test_state(&mut self) {
        self.test_generation += 1;
        self.test_state = VoiceTestState::Idle;
    }

    pub fn start_connection_test(&mut self, wake: Option<Waker>) {
        if matches!(self.test_state, VoiceTestState::Testing) {
            return;
        }
        let cmd = if self.config.use_api {
            let Some(bin) = Self::binary_path().filter(|bin| self.is_installed() && bin.is_file()) else {
                self.test_state = VoiceTestState::Failed("请先安装云端听写模块".into());
                return;
            };
            match self.config.command(&bin) {
                Ok(cmd) => Some(cmd),
                Err(err) => {
                    self.test_state = VoiceTestState::Failed(err.to_owned());
                    return;
                }
            }
        } else { None };
        self.test_state = VoiceTestState::Testing;
        self.last_error = None;
        let generation = self.test_generation;
        let mailbox = Arc::clone(&self.mailbox);

        std::thread::spawn(move || {
            let result = match cmd {
                Some(cmd) => run_connection_test(cmd),
                None => native::test_engine(),
            };
            if let Ok(mut q) = mailbox.lock() {
                q.push_back(WorkerMsg::TestFinished(generation, result));
            }
            if let Some(w) = &wake {
                w();
            }
        });
    }

    pub fn start_download(&mut self, wake: Option<Waker>) {
        if self.install.is_downloading() {
            return;
        }
        self.last_error = None;
        self.install = VoiceInstallState::Downloading {
            downloaded: 0,
            total: None,
        };
        let Some(dest) = Self::binary_path() else {
            self.install = VoiceInstallState::Failed("无法定位本地模块安装目录".into());
            return;
        };
        let mailbox = Arc::clone(&self.mailbox);
        std::thread::spawn(move || {
            let push = |msg: WorkerMsg| {
                if let Ok(mut q) = mailbox.lock() {
                    q.push_back(msg);
                }
                if let Some(w) = &wake {
                    w();
                }
            };

            match install_module_binary(&dest, |downloaded, total| {
                push(WorkerMsg::DownloadProgress { downloaded, total });
            }) {
                Ok((version, from_local)) => push(WorkerMsg::Installed {
                    version,
                    from_local,
                }),
                Err(err) => push(WorkerMsg::InstallFailed(err)),
            }
        });
    }

    pub fn import_local_binary(&mut self, source: &Path) -> Result<String, String> {
        let version = probe_binary_version(source)?;
        let Some(dest) = Self::binary_path() else {
            return Err("无法定位本地模块安装目录".into());
        };
        if !(cfg!(test) || cfg!(feature = "playback-test")) {
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("无法创建模块目录 · {e}"))?;
            }
            fs::copy(source, &dest).map_err(|e| format!("无法复制模块程序 · {e}"))?;
        }
        self.last_error = None;
        self.install = VoiceInstallState::Installed {
            version: version.clone(),
        };
        self.save_config();
        Ok(version)
    }

    pub fn uninstall(&mut self) -> Result<(), String> {
        self.cancel();
        if !(cfg!(test) || cfg!(feature = "playback-test"))
            && let Some(dir) = Self::module_dir()
            && dir.exists()
        {
            fs::remove_dir_all(&dir).map_err(|e| format!("卸载模块失败 · {e}"))?;
        }
        self.install = VoiceInstallState::NotInstalled;
        self.session = VoiceSessionState::Idle;
        self.clear_test_state();
        self.last_error = None;
        self.level_bits.store(0, Ordering::Relaxed);
        Ok(())
    }

    pub fn start_recording(
        &mut self,
        target: VoiceTarget,
        wake: Option<Waker>,
        library: &crate::library::Library,
        media: &ktp_core::Snapshot,
    ) -> Result<(), String> {
        self.cancel();
        self.last_error = None;
        if !self.config.use_api {
            let sources = hotwords::Sources::snapshot(library, media, self.media_tags.clone());
            let command = Arc::new(AtomicU8::new(CMD_RUNNING));
            let native = native::Session {
                target, wake, command: command.clone(), device: self.config.mic_device.clone(),
                mailbox: self.dictation.clone(), level: self.level_bits.clone(),
            };
            std::thread::Builder::new().name("player-dictation".into())
                .spawn(move || native.run(sources)).map_err(|err| format!("无法启动本地听写 · {err}"))?;
            self.native_command = Some(command);
            self.session = VoiceSessionState::Recording { target };
            return Ok(());
        }
        #[cfg(feature = "playback-test")]
        if std::env::var_os("KTP_VOICE_TEST_PCM").is_some() {
            return Err("听写演示仅允许离线模式".into());
        }
        let Some(bin) = Self::binary_path() else {
            return Err("找不到语音输入模块路径".into());
        };
        if !(cfg!(test) || cfg!(feature = "playback-test")) && !bin.is_file() {
            self.install = VoiceInstallState::NotInstalled;
            return Err("语音输入模块文件已缺失，请重新下载安装".into());
        }

        let mut cmd = self.config.command(&bin)?;
        if !self.config.mic_device.trim().is_empty() {
            cmd.args(["--device", self.config.mic_device.trim()]);
        }
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("无法启动语音听写模块 · {e}"))?;
        let stdin = child.stdin.take();
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "无法建立语音模块通信管道".to_owned())?;

        self.worker = Some(ActiveWorker { child, stdin });
        self.session = VoiceSessionState::Recording { target };
        self.last_error = None;
        self.level_bits.store(0, Ordering::Relaxed);

        let mailbox = Arc::clone(&self.dictation);
        let level_bits = Arc::clone(&self.level_bits);
        std::thread::spawn(move || {
            let mut got_terminal = false;
            let reader = BufReader::new(stdout);
            for line in reader.lines() {
                let Ok(line) = line else { break };
                let trimmed = line.trim();
                if let Some(val) = trimmed.strip_prefix("LEVEL ") {
                    if let Ok(lvl) = val.parse::<f32>() {
                        level_bits.store(lvl.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
                        if let Some(w) = &wake {
                            w();
                        }
                    }
                    continue;
                }
                let msg = if trimmed == "READY" {
                    Some(WorkerMsg::Ready)
                } else if trimmed == "IDLE_TIMEOUT" {
                    got_terminal = true;
                    level_bits.store(0, Ordering::Relaxed);
                    Some(WorkerMsg::DictationFailed(String::new()))
                } else if let Some(partial) = trimmed.strip_prefix("PARTIAL ") {
                    let text = partial.trim().to_owned();
                    (!text.is_empty()).then_some(WorkerMsg::Partial { target, text })
                } else if trimmed == "TRANSCRIBING" {
                    level_bits.store(0, Ordering::Relaxed);
                    Some(WorkerMsg::Transcribing)
                } else if let Some(text) = trimmed.strip_prefix("RESULT ") {
                    got_terminal = true;
                    level_bits.store(0, Ordering::Relaxed);
                    Some(WorkerMsg::Transcribed {
                        target,
                        text: text.trim().to_owned(),
                    })
                } else if let Some(err) = trimmed.strip_prefix("ERROR ") {
                    got_terminal = true;
                    level_bits.store(0, Ordering::Relaxed);
                    Some(WorkerMsg::DictationFailed(err.trim().to_owned()))
                } else {
                    None
                };
                if let Some(msg) = msg {
                    if let Ok(mut q) = mailbox.lock() {
                        q.push_back(msg);
                    }
                    if let Some(w) = &wake {
                        w();
                    }
                }
            }
            level_bits.store(0, Ordering::Relaxed);
            if !got_terminal {
                if let Ok(mut q) = mailbox.lock() {
                    q.push_back(WorkerMsg::DictationFailed(
                        "听写模块意外退出，请重新尝试".into(),
                    ));
                }
                if let Some(w) = &wake {
                    w();
                }
            }
        });

        Ok(())
    }

    #[cfg(test)]
    pub fn simulate_result(&mut self, target: VoiceTarget, text: &str, partial: bool) {
        let text = text.to_owned();
        self.dictation.lock().unwrap().push_back(if partial {
            WorkerMsg::Partial { target, text }
        } else {
            WorkerMsg::Transcribed { target, text }
        });
    }

    pub fn stop_and_transcribe(&mut self) {
        let VoiceSessionState::Recording { target } = self.session else {
            return;
        };
        if let Some(command) = &self.native_command {
            let _ = command.compare_exchange(CMD_RUNNING, CMD_STOP, Ordering::SeqCst, Ordering::SeqCst);
        }
        if let Some(worker) = &mut self.worker
            && let Some(mut stdin) = worker.stdin.take()
        {
            let _ = writeln!(stdin, "STOP");
            let _ = stdin.flush();
        }
        self.level_bits.store(0, Ordering::Relaxed);
        self.session = VoiceSessionState::Transcribing { target };
    }

    pub fn cancel(&mut self) {
        self.kill_worker();
        self.session = VoiceSessionState::Idle;
        // Late PARTIAL/RESULT or EOF from a cancelled process must not finish a newer session.
        self.dictation = Arc::default();
        self.level_bits = Arc::default();
    }

    fn kill_worker(&mut self) {
        if let Some(command) = self.native_command.take() {
            command.store(CMD_CANCEL, Ordering::SeqCst);
        }
        if let Some(mut worker) = self.worker.take() {
            if let Some(mut stdin) = worker.stdin.take() {
                let _ = writeln!(stdin, "CANCEL");
                let _ = stdin.flush();
            }
            let _ = worker.child.kill();
            let _ = worker.child.wait();
        }
    }

    pub fn poll(&mut self) -> Vec<VoiceEvent> {
        let mut drained = Vec::new();
        if let Ok(mut q) = self.mailbox.lock() {
            while let Some(msg) = q.pop_front() {
                drained.push(msg);
            }
        }
        if let Ok(mut q) = self.dictation.lock() {
            drained.extend(q.drain(..));
        }
        let mut events = Vec::new();
        for msg in drained {
            match msg {
                WorkerMsg::DownloadProgress { downloaded, total } => {
                    if self.install.is_downloading() {
                        self.install = VoiceInstallState::Downloading { downloaded, total };
                        events.push(VoiceEvent::DownloadProgress);
                    }
                }
                WorkerMsg::Installed {
                    version,
                    from_local,
                } => {
                    self.last_error = None;
                    self.install = VoiceInstallState::Installed {
                        version: version.clone(),
                    };
                    self.save_config();
                    self.refresh_microphones();
                    events.push(VoiceEvent::Installed {
                        version,
                        from_local,
                    });
                }
                WorkerMsg::InstallFailed(err) => {
                    self.last_error = Some(err.clone());
                    self.install = VoiceInstallState::Failed(err.clone());
                    events.push(VoiceEvent::InstallFailed(err));
                }
                WorkerMsg::TestFinished(generation, res) => {
                    if generation != self.test_generation {
                        continue;
                    }
                    match res {
                        Ok(latency_ms) => {
                            self.test_state = VoiceTestState::Ok { latency_ms };
                            self.last_error = None;
                        }
                        Err(err) => {
                            self.test_state = VoiceTestState::Failed(err);
                        }
                    }
                    events.push(VoiceEvent::TestFinished);
                }
                WorkerMsg::MediaTags(tags) => self.media_tags = tags,
                WorkerMsg::Ready => {
                    events.push(VoiceEvent::SessionChanged);
                }
                WorkerMsg::Partial { target, text } => {
                    if self.is_recording() && !text.is_empty() {
                        events.push(VoiceEvent::Partial { target, text });
                    }
                }
                WorkerMsg::Transcribing => {
                    if let VoiceSessionState::Recording { target } = self.session {
                        self.session = VoiceSessionState::Transcribing { target };
                    }
                    events.push(VoiceEvent::SessionChanged);
                }
                WorkerMsg::Transcribed { target, text } => {
                    let local = self.native_command.is_some();
                    self.finish_worker();
                    self.session = VoiceSessionState::Idle;
                    self.last_error = None;
                    events.push(VoiceEvent::Transcribed {
                        target,
                        text: if local { text } else { spoken_query(&text).to_owned() },
                    });
                }
                WorkerMsg::DictationFailed(err) => {
                    let was_busy = self.is_busy();
                    self.finish_worker();
                    self.session = VoiceSessionState::Idle;
                    if was_busy && !err.is_empty() {
                        self.last_error = Some(err.clone());
                        events.push(VoiceEvent::DictationFailed(err));
                    } else if was_busy {
                        events.push(VoiceEvent::DictationFailed(err));
                    }
                }
            }
        }
        events
    }

    fn finish_worker(&mut self) {
        self.native_command = None;
        if let Some(mut worker) = self.worker.take() {
            let _ = worker.child.wait();
        }
    }
}

/// Searches well-known local repo locations for a prebuilt `experimental/voice-input/dist/player-land-voice.exe`
/// so developers and local-checkout users can install immediately even before publishing a GitHub release.
fn find_local_repo_binary() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        let mut cur = exe.parent();
        for _ in 0..4 {
            let Some(dir) = cur else { break };
            candidates.push(
                dir.join("experimental")
                    .join(MODULE_ID)
                    .join("dist")
                    .join(MODULE_BINARY),
            );
            cur = dir.parent();
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(
            cwd.join("experimental")
                .join(MODULE_ID)
                .join("dist")
                .join(MODULE_BINARY),
        );
    }
    candidates.into_iter().find(|p| p.is_file())
}

fn run_connection_test(mut cmd: Command) -> Result<u64, String> {
    cmd.arg("--test")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let out = cmd
        .output()
        .map_err(|e| format!("无法启动语音模块进行测试 · {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    for line in stdout.lines() {
        let trimmed = line.trim();
        if out.status.success()
            && let Some(ms_str) = trimmed.strip_prefix("OK ")
            && let Ok(ms) = ms_str.trim().parse::<u64>()
        {
            return Ok(ms);
        }
        if let Some(err) = trimmed.strip_prefix("ERROR ") {
            return Err(err.trim().to_owned());
        }
    }
    Err("听写模块未返回测试结果，请检查模块版本".into())
}

fn probe_microphones() -> Vec<String> {
    player_land_voice::capture::list_microphones().into_iter().map(|(_, name)| name).collect()
}

fn probe_binary_version(path: &Path) -> Result<String, String> {
    if !path.is_file() {
        return Err("所选文件不存在".into());
    }
    let mut cmd = Command::new(path);
    cmd.arg("--version");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("无法校验语音模块程序 · {e}"))?;
    if !out.status.success() {
        return Err("所选程序不是有效的 Player Land 语音输入模块".into());
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let trimmed = stdout.trim();
    let version = trimmed
        .strip_prefix("player-land-voice ")
        .or_else(|| trimmed.strip_prefix("ktp-exp-voice "))
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| "所选程序未通过语音模块版本校验".to_owned())?;
    Ok(version.to_owned())
}

fn install_module_binary(
    dest: &Path,
    mut on_progress: impl FnMut(u64, Option<u64>),
) -> Result<(String, bool), String> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("无法创建模块目录 · {e}"))?;
    }
    let temp = dest.with_extension(format!("{}.download", std::process::id()));

    let mut last_err = String::new();
    for url in DOWNLOAD_URLS {
        match download_https_to_file(url, &temp, &mut on_progress) {
            Ok(()) => match probe_binary_version(&temp) {
                Ok(version) => {
                    let _ = fs::remove_file(dest);
                    fs::rename(&temp, dest)
                        .or_else(|_| fs::copy(&temp, dest).map(|_| ()))
                        .map_err(|e| format!("安装语音模块失败 · {e}"))?;
                    let _ = fs::remove_file(&temp);
                    return Ok((version, false));
                }
                Err(e) => {
                    let _ = fs::remove_file(&temp);
                    last_err = e;
                }
            },
            Err(e) => {
                let _ = fs::remove_file(&temp);
                last_err = e;
            }
        }
    }

    // Local repo checkout fallback (e.g. testing from source before GitHub release upload).
    if let Some(local_src) = find_local_repo_binary() {
        let version = probe_binary_version(&local_src)?;
        let size = fs::metadata(&local_src).map(|m| m.len()).unwrap_or(0);
        on_progress(size, Some(size));
        fs::copy(&local_src, dest).map_err(|e| format!("安装本地语音模块失败 · {e}"))?;
        return Ok((version, true));
    }

    Err(if last_err.is_empty() {
        "无法下载语音输入模块，请检查网络连接或使用「本地导入」".into()
    } else {
        format!("{last_err}（也可点击「本地导入」加载仓库 experimental/voice-input 模块）")
    })
}

#[cfg(windows)]
fn download_https_to_file(
    url: &str,
    dest: &Path,
    on_progress: &mut impl FnMut(u64, Option<u64>),
) -> Result<(), String> {
    use std::ffi::c_void;
    type HInternet = *mut c_void;

    #[link(name = "winhttp")]
    unsafe extern "system" {
        fn WinHttpOpen(
            agent: *const u16,
            access_type: u32,
            proxy: *const u16,
            proxy_bypass: *const u16,
            flags: u32,
        ) -> HInternet;
        fn WinHttpSetTimeouts(
            handle: HInternet,
            resolve: i32,
            connect: i32,
            send: i32,
            receive: i32,
        ) -> i32;
        fn WinHttpConnect(
            session: HInternet,
            server: *const u16,
            port: u16,
            reserved: u32,
        ) -> HInternet;
        fn WinHttpOpenRequest(
            connect: HInternet,
            verb: *const u16,
            object: *const u16,
            version: *const u16,
            referrer: *const u16,
            accept_types: *const *const u16,
            flags: u32,
        ) -> HInternet;
        fn WinHttpSendRequest(
            request: HInternet,
            headers: *const u16,
            headers_len: u32,
            optional: *const c_void,
            optional_len: u32,
            total_len: u32,
            context: usize,
        ) -> i32;
        fn WinHttpReceiveResponse(request: HInternet, reserved: *mut c_void) -> i32;
        fn WinHttpQueryHeaders(
            request: HInternet,
            info_level: u32,
            name: *const u16,
            buffer: *mut c_void,
            buffer_len: *mut u32,
            index: *mut u32,
        ) -> i32;
        fn WinHttpQueryDataAvailable(request: HInternet, size: *mut u32) -> i32;
        fn WinHttpReadData(
            request: HInternet,
            buffer: *mut u8,
            to_read: u32,
            read: *mut u32,
        ) -> i32;
        fn WinHttpCloseHandle(handle: HInternet) -> i32;
    }

    struct HandleGuard(HInternet);
    impl Drop for HandleGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    WinHttpCloseHandle(self.0);
                }
            }
        }
    }

    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| "仅支持 HTTPS 下载实验性模块".to_owned())?;
    let (host_str, path_part) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };

    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let agent = wide("PlayerLand/0.1 (experimental-installer)");
    let host = wide(host_str);
    let verb = wide("GET");
    let object = wide(path_part);
    let headers = wide("Accept: application/octet-stream\r\n");

    const WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY: u32 = 4;
    const WINHTTP_FLAG_SECURE: u32 = 0x0080_0000;
    const WINHTTP_QUERY_STATUS_CODE: u32 = 19;
    const WINHTTP_QUERY_CONTENT_LENGTH: u32 = 5;
    const WINHTTP_QUERY_FLAG_NUMBER: u32 = 0x2000_0000;

    unsafe {
        let session = WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        );
        if session.is_null() {
            return Err("无法初始化下载会话".into());
        }
        let _s = HandleGuard(session);
        WinHttpSetTimeouts(session, 5_000, 8_000, 10_000, 20_000);

        let connect = WinHttpConnect(session, host.as_ptr(), 443, 0);
        if connect.is_null() {
            return Err("无法连接到 GitHub 下载服务器".into());
        }
        let _c = HandleGuard(connect);

        let request = WinHttpOpenRequest(
            connect,
            verb.as_ptr(),
            object.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if request.is_null() {
            return Err("无法发起模块下载请求".into());
        }
        let _r = HandleGuard(request);

        if WinHttpSendRequest(
            request,
            headers.as_ptr(),
            u32::MAX,
            std::ptr::null(),
            0,
            0,
            0,
        ) == 0
            || WinHttpReceiveResponse(request, std::ptr::null_mut()) == 0
        {
            return Err("连接 GitHub 超时或失败".into());
        }

        let mut status: u32 = 0;
        let mut status_len = std::mem::size_of::<u32>() as u32;
        let _ = WinHttpQueryHeaders(
            request,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            (&mut status as *mut u32).cast(),
            &mut status_len,
            std::ptr::null_mut(),
        );
        if status != 200 {
            return Err(format!("模块资源暂不可用（HTTP {status}）"));
        }

        let mut content_len: u32 = 0;
        let mut len_sz = std::mem::size_of::<u32>() as u32;
        let total = if WinHttpQueryHeaders(
            request,
            WINHTTP_QUERY_CONTENT_LENGTH | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            (&mut content_len as *mut u32).cast(),
            &mut len_sz,
            std::ptr::null_mut(),
        ) != 0
            && content_len > 0
        {
            Some(u64::from(content_len))
        } else {
            None
        };

        let mut file = fs::File::create(dest).map_err(|e| format!("无法写入模块下载文件 · {e}"))?;
        let mut downloaded: u64 = 0;
        let mut buf = vec![0u8; 32 * 1024];
        loop {
            let mut avail: u32 = 0;
            if WinHttpQueryDataAvailable(request, &mut avail) == 0 || avail == 0 {
                break;
            }
            let want = (avail as usize).min(buf.len()) as u32;
            let mut read: u32 = 0;
            if WinHttpReadData(request, buf.as_mut_ptr(), want, &mut read) == 0 || read == 0 {
                break;
            }
            downloaded += u64::from(read);
            if downloaded > MAX_BINARY_BYTES {
                return Err("下载文件超出安全大小限制".into());
            }
            file.write_all(&buf[..read as usize])
                .map_err(|e| format!("写入模块文件失败 · {e}"))?;
            on_progress(downloaded, total);
        }
        file.flush()
            .map_err(|e| format!("刷新模块文件失败 · {e}"))?;
        if downloaded == 0 {
            return Err("下载到的模块文件为空".into());
        }
        Ok(())
    }
}

#[cfg(not(windows))]
fn download_https_to_file(
    _url: &str,
    _dest: &Path,
    _on_progress: &mut impl FnMut(u64, Option<u64>),
) -> Result<(), String> {
    Err("当前平台暂不支持自动下载实验性模块".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voice_config_resolves_base_urls_and_validates_readiness() {
        let mut cfg = VoiceConfig::default();
        assert!(cfg.is_ready(), "offline is the default");
        cfg.use_api = true;
        assert!(!cfg.is_ready(), "cloud needs an endpoint");
        cfg.endpoint = "https://api.deepseek.com".into();
        cfg.api_key = "test".into();
        assert!(cfg.is_ready() && cfg.is_deepseek());
        assert_eq!(
            cfg.resolved_endpoint().unwrap(),
            "https://api.deepseek.com/v1/tools/asr"
        );
        cfg.api_key.clear();

        cfg.endpoint = "https://api.openai.com/v1/audio/transcriptions".into();
        cfg.model = "whisper-1".into();
        assert!(!cfg.is_ready(), "cloud endpoint requires API key");
        cfg.api_key = "sk-test-123".into();
        assert!(cfg.is_ready());

        cfg.endpoint = "https://api.groq.com/openai/v1".into();
        assert_eq!(
            cfg.resolved_endpoint().unwrap(),
            "https://api.groq.com/openai/v1/audio/transcriptions"
        );
        cfg.endpoint = "https://my-proxy.example.com/".into();
        assert_eq!(
            cfg.resolved_endpoint().unwrap(),
            "https://my-proxy.example.com/v1/audio/transcriptions"
        );
        cfg.endpoint = "https://openrouter.ai/api/v1/chat/completions".into();
        assert_eq!(
            cfg.resolved_endpoint().unwrap(),
            "https://openrouter.ai/api/v1/chat/completions"
        );

        // Gemini & Vertex AI Express Mode auto-routing.
        cfg.endpoint = "https://generativelanguage.googleapis.com/v1beta/models".into();
        cfg.model = "gemini-2.5-flash".into();
        cfg.api_key = "AIzaSy-test-key".into();
        assert_eq!(
            cfg.resolved_endpoint().unwrap(),
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent"
        );
        cfg.api_key = "AQ.Ab8RN-vertex-key".into();
        assert_eq!(
            cfg.resolved_endpoint().unwrap(),
            "https://aiplatform.googleapis.com/v1/publishers/google/models/gemini-2.5-flash:generateContent"
        );

        // Local whisper service does not require an API key.
        cfg.endpoint = "http://127.0.0.1:8000/v1/audio/transcriptions".into();
        cfg.model = "whisper-1".into();
        cfg.api_key.clear();
        assert!(cfg.is_ready());
    }

    #[test]
    fn legacy_cloud_config_is_preserved_but_not_sent_to_the_local_process() {
        let cfg = VoiceConfig::parse_ini(
            "endpoint=https://api.deepseek.com\napi_key=test-only\nmodel=deepseek-flash\n",
        );
        let cmd = cfg.command(Path::new("test-worker")).unwrap();
        assert_eq!(
            cmd.get_args().collect::<Vec<_>>(),
            ["--endpoint", "windows-offline"]
        );
        assert!(
            cmd.get_envs()
                .any(|(k, v)| k == "KTP_VOICE_API_KEY" && v.is_none())
        );
        let saved = VoiceConfig::parse_ini(&cfg.format_ini());
        assert_eq!(saved.api_key, "test-only");
        assert_eq!(saved.model, "deepseek-flash");
        assert!(!saved.use_api);
    }

    #[test]
    fn neither_cancelled_dictation_nor_previous_connection_test_can_overwrite_new_input() {
        let mut service = VoiceService::initial();
        let old = service.dictation.clone();
        service.cancel();
        let target = VoiceTarget::HomeSearch;
        service.session = VoiceSessionState::Recording { target };
        old.lock().unwrap().push_back(WorkerMsg::Transcribed {
            target,
            text: "旧结果".into(),
        });
        service
            .mailbox
            .lock()
            .unwrap()
            .push_back(WorkerMsg::TestFinished(0, Ok(1)));
        service.clear_test_state();
        assert!(service.poll().is_empty());
        assert!(service.is_recording());
        assert_eq!(service.test_state, VoiceTestState::Idle);
    }

    #[test]
    fn voice_config_ini_roundtrips_cleanly() {
        let cfg = VoiceConfig {
            use_api: true,
            endpoint: "https://api.siliconflow.cn/v1/audio/transcriptions".into(),
            api_key: "sk-live-secret".into(),
            model: "FunAudioLLM/SenseVoiceSmall".into(),
            mic_device: "麦克风阵列 (2- Realtek(R) Audio)".into(),
        };
        let parsed = VoiceConfig::parse_ini(&cfg.format_ini());
        assert_eq!(parsed, cfg);
    }
}
