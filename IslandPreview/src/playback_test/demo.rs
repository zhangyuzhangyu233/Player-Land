//! Record only this application's own frames. Built only with playback-test.
use super::*;
use rune::FramePixels;
use std::{
    io::Write,
    os::windows::process::CommandExt,
    process::Stdio,
    sync::mpsc::{SyncSender, sync_channel},
};

const FPS: f64 = 30.;
const END: f64 = 18.;
const UPDATE_END: f64 = 14.2;
const VOICE_END: f64 = 12.2;

fn simulated_speech_level(local_t: f64) -> f32 {
    // Realistic multi-syllable Chinese speech envelope with crisp consonants & micro-pauses.
    let peaks: [(f64, f64, f64); 11] = [
        (0.18, 0.08, 0.72),
        (0.42, 0.09, 0.92),
        (0.68, 0.07, 0.64),
        (1.05, 0.09, 0.88),
        (1.30, 0.10, 0.96),
        (1.58, 0.08, 0.78),
        (1.88, 0.09, 0.90),
        (2.14, 0.07, 0.62),
        (2.42, 0.10, 0.94),
        (2.70, 0.08, 0.80),
        (2.94, 0.07, 0.52),
    ];
    let mut env = 0.0_f64;
    for (center, width, amp) in peaks {
        let d = (local_t - center) / width;
        env = env.max(amp * (-d * d).exp());
    }
    let flutter = 0.88 + 0.12 * (local_t * 38.0).sin();
    (env * flutter).clamp(0.0, 1.0) as f32
}

fn record_voice(s: &mut Player, now: f64, tx: &mut Tx) -> bool {
    let dirty = s.poll(now, tx);
    assert!(s.error.is_none() && now < 28., "voice demo failed: {:?}", s.error);
    tx.wake_after(Duration::from_millis(8));
    if CAPTURING.get() {
        return dirty;
    }
    let replay = std::env::var_os("KTP_VOICE_TEST_PCM").is_some();
    let zero = START.get().unwrap_or_else(|| {
        START.set(Some(now));
        s.settings.scheme = rune::ColorScheme::Light;
        s.settings.glass = true;
        s.settings.motion = true;
        s.settings.experimental_mode = true;
        s.settings.voice_input_enabled = true;
        if !replay {
            s.voice.install = crate::voice::VoiceInstallState::Installed {
                version: "0.1.4".into(),
            };
        }
        s.library.clear_recent();
        if replay {
            s.library.record_recent("海边清晨.mp4".as_ref(), 0., 156.);
            s.library.record_recent("海边日落.mp4".as_ref(), 23., 192.);
            if let Some(file) = std::env::var_os("KTP_VOICE_TEST_MEDIA") {
                s.library.record_recent(std::path::Path::new(&file), 0., 5.);
            }
            tx.set_color_scheme(s.settings.scheme);
            return now;
        }
        s.library.recent.push(crate::library::RecentItem {
            path: std::path::PathBuf::from(r"D:\Music\林俊杰 - 江南.flac"),
            time: 42.0,
            duration: 268.0,
        });
        s.library.recent.push(crate::library::RecentItem {
            path: std::path::PathBuf::from(r"D:\Music\周杰伦 - 晴天.flac"),
            time: 0.0,
            duration: 269.0,
        });
        tx.set_color_scheme(s.settings.scheme);
        now
    });
    let t = now - zero;
    if t >= VOICE_END {
        OUTPUT.replace(None);
        if let Some(worker) = WRITER.replace(None) {
            worker.join().unwrap();
        }
        tx.close_window();
        return true;
    }

    if replay {
        match STEP.get() {
            0 if t >= 0.8 => {
                s.toggle_voice_dictation(crate::voice::VoiceTarget::HomeSearch, tx);
                STEP.set(1);
            }
            1 if !s.voice.is_busy() => {
                eprintln!("offline query {:?} error {:?}", s.home_search.text, s.voice.last_error);
                STEP.set(2);
            }
            2 if t >= 5.6 => {
                s.home_search = rune::TextEdit::new("");
                s.open_settings(crate::SettingsTab::Experimental, tx);
                STEP.set(3);
            }
            3 if t >= 8.6 => {
                s.voice.config.use_api = true;
                s.voice.config.endpoint = "https://api.deepseek.com".into();
                s.settings_ui.sync_voice_inputs(&s.voice.config);
                tx.instant();
                STEP.set(10);
            }
            _ => {}
        }
        return capture_voice_frame(t, dirty, tx);
    }

    let step = STEP.get();
    match step {
        // Part 1: Light Liquid Glass — click voice button, quiet thread -> live speech + streaming -> VAD auto-stop.
        0 if t >= 0.70 => {
            s.voice.session = crate::voice::VoiceSessionState::Recording {
                target: crate::voice::VoiceTarget::HomeSearch,
            };
            s.voice.set_preview_level(0.0);
            tx.animated();
            STEP.set(1);
        }
        1 if t >= 2.05 => {
            s.home_search = rune::TextEdit::new("江南");
            s.home_search_idx = 0;
            tx.animated();
            STEP.set(2);
        }
        2 if t >= 3.30 => {
            s.home_search = rune::TextEdit::new("液态玻璃");
            s.home_search_idx = 0;
            tx.animated();
            STEP.set(3);
        }
        3 if t >= 6.00 => {
            // 1.8s trailing silence elapsed -> VAD auto-stops into brief Transcribing settle.
            s.voice.set_preview_level(0.0);
            s.voice.session = crate::voice::VoiceSessionState::Transcribing {
                target: crate::voice::VoiceTarget::HomeSearch,
            };
            tx.animated();
            STEP.set(4);
        }
        4 if t >= 6.65 => {
            s.voice.session = crate::voice::VoiceSessionState::Idle;
            tx.animated();
            STEP.set(5);
        }
        // Part 2: Switch to Dark Liquid Glass to showcase luminous borderless wave & live streaming on dark glass.
        5 if t >= 7.70 => {
            s.settings.scheme = rune::ColorScheme::Dark;
            s.home_search = rune::TextEdit::default();
            s.home_search_idx = 0;
            tx.set_color_scheme(s.settings.scheme);
            tx.animated();
            STEP.set(6);
        }
        6 if t >= 8.20 => {
            s.voice.session = crate::voice::VoiceSessionState::Recording {
                target: crate::voice::VoiceTarget::HomeSearch,
            };
            s.voice.set_preview_level(0.0);
            tx.animated();
            STEP.set(7);
        }
        7 if t >= 9.55 => {
            s.home_search = rune::TextEdit::new("林俊杰");
            s.home_search_idx = 0;
            tx.animated();
            STEP.set(8);
        }
        8 if t >= 10.95 => {
            s.voice.set_preview_level(0.0);
            s.voice.session = crate::voice::VoiceSessionState::Transcribing {
                target: crate::voice::VoiceTarget::HomeSearch,
            };
            tx.animated();
            STEP.set(9);
        }
        9 if t >= 11.45 => {
            s.voice.session = crate::voice::VoiceSessionState::Idle;
            tx.animated();
            STEP.set(10);
        }
        _ => {}
    }

    // Drive realistic 40Hz speech meter during vocal windows; calm zero in silence windows.
    if (1..=3).contains(&STEP.get()) {
        let lvl = if (1.35..4.25).contains(&t) {
            simulated_speech_level(t - 1.35)
        } else {
            0.0
        };
        s.voice.set_preview_level(lvl);
    } else if (7..=8).contains(&STEP.get()) {
        let lvl = if (8.55..10.45).contains(&t) {
            simulated_speech_level((t - 8.55) * 1.45)
        } else {
            0.0
        };
        s.voice.set_preview_level(lvl);
    }

    capture_voice_frame(t, dirty, tx)
}

fn capture_voice_frame(t: f64, dirty: bool, tx: &mut Tx) -> bool {
    if t < NEXT.get() {
        return dirty;
    }
    let index = (t * FPS).floor() as usize;
    NEXT.set((index + 1) as f64 / FPS);
    CAPTURING.set(true);
    tx.capture_frame(move |_: &mut Player, result, _| {
        CAPTURING.set(false);
        if let Ok(frame) = result {
            let _ = OUTPUT.with_borrow(|q| q.as_ref().map(|tx| tx.send((index, frame))));
        }
    });
    true
}

fn record_update(s: &mut Player, now: f64, tx: &mut Tx) -> bool {
    let dirty = s.poll(now, tx);
    assert!(s.error.is_none() && now < 28., "update demo failed: {:?}", s.error);
    tx.wake_after(Duration::from_millis(8));
    if CAPTURING.get() {
        return dirty;
    }
    let zero = START.get().unwrap_or_else(|| {
        START.set(Some(now));
        s.settings.scheme = rune::ColorScheme::Light;
        tx.set_color_scheme(s.settings.scheme);
        s.appearance(true, tx);
        s.settings_ui.select_tab(crate::SettingsTab::About);
        now
    });
    let t = now - zero;
    if t >= UPDATE_END {
        OUTPUT.replace(None);
        if let Some(worker) = WRITER.replace(None) {
            worker.join().unwrap();
        }
        tx.close_window();
        return true;
    }

    let step = STEP.get();
    let total_bytes: u64 = 66 * 1024 * 1024;
    match step {
        0 if t >= 0.8 => {
            s.updater.status = crate::updater::UpdateStatus::Checking;
            tx.animated();
            STEP.set(1);
        }
        1 if t >= 1.8 => {
            s.updater.set_preview_release(
                crate::updater::ReleaseInfo {
                    tag: "v0.2.0".into(),
                    title: "Player Land v0.2.0 · 灵动更新与均衡器".into(),
                    notes: "## 新功能\n- 顶部栏灵动更新岛：复用播放岛弹簧形变逻辑，点击丝滑展开与收起\n- 应用内流式下载更新包、校验并自动重启替换，无需跳转浏览器\n- 10 段实时均衡器：支持自定义预设池、GitHub / AI 预设导入与三级作用域\n## 稳定性与性能\n- 强化 JSON 递归深度与有界文件读取防护，杜绝异常文件导致卡顿\n- 大目录媒体扫描与去重升级为线性算法，并过滤伪装压缩包\n- 音频 8kHz~192kHz 采样率自动按 Nyquist 安全重装均衡器\n- 暂停状态下彻底停帧，零后台空转功耗".into(),
                    url: crate::updater::RELEASES_PAGE_URL.into(),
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
            STEP.set(2);
        }
        2 if t >= 3.2 => {
            // Morph pill -> expanded changelog card via Spring(0.36, 0.20)
            s.updater.expanded = true;
            tx.animated();
            STEP.set(3);
        }
        3 if t >= 5.2 => {
            // Collapse expanded card -> top-bar pill (reverse spring morph)
            s.updater.expanded = false;
            tx.animated();
            STEP.set(4);
        }
        4 if t >= 6.4 => {
            // Re-expand to click "下载并重启更新"
            s.updater.expanded = true;
            tx.animated();
            STEP.set(5);
        }
        5 if t >= 7.3 => {
            s.updater.set_preview_download(crate::updater::DownloadState::Downloading {
                downloaded: 0,
                total: Some(total_bytes),
            });
            tx.animated();
            STEP.set(6);
        }
        6 if t >= 9.4 => {
            // Collapse to top-bar pill to show live "更新下载中 XX%" in the background
            s.updater.expanded = false;
            tx.animated();
            STEP.set(7);
        }
        7 if t >= 11.4 => {
            // Re-expand as download finishes -> Extracting
            s.updater.expanded = true;
            s.updater.set_preview_download(crate::updater::DownloadState::Extracting);
            tx.animated();
            STEP.set(8);
        }
        8 if t >= 12.6 => {
            // Ready to restart automatically
            s.updater.set_preview_download(crate::updater::DownloadState::Restarting);
            tx.animated();
            STEP.set(9);
        }
        _ => {}
    }

    // Smoothly advance simulated download bytes between t=7.3s and t=11.3s
    if (6..=7).contains(&STEP.get()) && t >= 7.3 && t < 11.4 {
        let frac = ((t - 7.3) / 4.0).clamp(0.0, 1.0);
        // Smooth ease-in-out progress curve
        let eased = frac * frac * (3.0 - 2.0 * frac);
        let downloaded = (eased * total_bytes as f64) as u64;
        s.updater.set_preview_download(crate::updater::DownloadState::Downloading {
            downloaded,
            total: Some(total_bytes),
        });
        tx.animated();
    }

    if t < NEXT.get() {
        return dirty;
    }
    let index = (t * FPS).floor() as usize;
    NEXT.set((index + 1) as f64 / FPS);
    CAPTURING.set(true);
    tx.capture_frame(move |_: &mut Player, result, _| {
        CAPTURING.set(false);
        if let Ok(frame) = result {
            let _ = OUTPUT.with_borrow(|q| q.as_ref().map(|tx| tx.send((index, frame))));
        }
    });
    true
}

thread_local! {
    static START: Cell<Option<f64>>=const {Cell::new(None)};
    static WRITER:std::cell::RefCell<Option<std::thread::JoinHandle<()>>>=const{std::cell::RefCell::new(None)};
    static OUTPUT:std::cell::RefCell<Option<SyncSender<(usize,FramePixels)>>>=const{std::cell::RefCell::new(None)};
}

fn record(s: &mut Player, now: f64, tx: &mut Tx) -> bool {
    let dirty = s.poll(now, tx);
    assert!(s.error.is_none() && now < 32., "demo failed: {:?}", s.error);
    tx.wake_after(Duration::from_millis(4));
    if START.get().is_none() && s.media.file.is_none() {
        let file = std::env::var_os("KTP_TEST_SONG").or_else(|| std::env::var_os("KTP_TEST_CLIP")).unwrap();
        s.settings.online_lyrics = false;
        s.open(file.into(), tx);
        s.send(Command::Mute(true));
        return true;
    }
    if (START.get().is_none() && (!s.media.loaded() || s.media.time < 0.15)) || CAPTURING.get() {
        return dirty;
    }
    if s.is_audio_media() && START.get().is_none() {
        if STEP.get() == 0 {
            s.seek(39., true);
            STEP.set(1);
        }
        if s.media.time < 38.9 {
            return dirty;
        }
        s.reveal(tx);
        s.expand(tx);
    }
    let zero = START.get().unwrap_or_else(|| {
        START.set(Some(now));
        now
    });
    let t = now - zero;
    if t >= END {
        OUTPUT.replace(None);
        if let Some(worker) = WRITER.replace(None) {
            worker.join().unwrap();
        }
        tx.close_window();
        return true;
    }
    if t < NEXT.get() {
        return dirty;
    }
    let i = STEP.get();
    let due = [
        0.65, 1.48, 2.05, 2.36, 2.65, 3.12, 4.42, 4.92, 5.12, 6.32, 7.00, 7.35, 8.61, 9.82, 10.78,
        11.72, 12.88, 14.04, 15.20, 16.78,
    ];
    if s.is_audio_media() {
        if i == 1 && t >= 4. {
            s.hide(tx);
            STEP.set(2);
        } else if i == 2 && t >= 13. {
            s.reveal(tx);
            s.expand(tx);
            STEP.set(3);
        }
    } else if i < due.len() && t >= due[i] {
        match i {
            0 | 1 => s.toggle(tx),
            2..=4 if s.media.tracks.iter().all(|tr| !tr.audio) => {
                s.change_volume([24., 56., 82.][i - 2], tx);
            }
            2..=4 => s.reveal(tx),
            5 | 13 => {
                s.panel = None;
                if s.media.duration > 30. {
                    s.seek(s.media.duration * if i == 5 { 0.34 } else { 0.74 }, true);
                }
                s.proximity(450., 200., 992., 558., tx);
            }
            6 => s.proximity(446., 505., 992., 558., tx),
            7 | 8 if s.media.duration > 30. => s.jump(10., tx),
            9 if s.media.duration > 30. => s.jump(-10., tx),
            7..=9 => s.reveal(tx),
            10 => s.set_speed(0.75, tx),
            11 => s.set_speed(1.25, tx),
            12 => {
                s.show(Panel::Info);
                tx.animated();
            }
            14 => s.proximity(446., 505., 992., 558., tx),
            15..=18 => s.cycle_play_order(tx),
            19 => s.show_playlist(tx),
            _ => unreachable!(),
        }
        if i < 19 {
            s.reveal(tx);
        }
        STEP.set(i + 1);
        eprintln!(
            "t={t:.2}, event {i}, accent {:?}",
            s.adaptive.at(now, true).accent
        );
    }
    let index = (t * FPS).floor() as usize;
    NEXT.set((index + 1) as f64 / FPS);
    CAPTURING.set(true);
    tx.capture_frame(move |_: &mut Player, result, _| {
        CAPTURING.set(false);
        OUTPUT.with_borrow(|q| q.as_ref().unwrap().send((index, result.unwrap())).unwrap());
    });
    true
}

pub(super) fn run() {
    let voice_demo = std::env::var_os("KTP_VOICE_DEMO").is_some();
    let update_demo = std::env::var_os("KTP_UPDATE_DEMO").is_some();
    let audio = std::env::var_os("KTP_TEST_SONG").is_some();
    let duration = if voice_demo {
        VOICE_END
    } else if update_demo {
        UPDATE_END
    } else {
        END
    };
    let out_path = std::env::var("KTP_DEMO_OUT").unwrap_or_else(|_| {
        if voice_demo {
            "IslandPreview/preview/voice-demo.mp4".into()
        } else if update_demo {
            "IslandPreview/preview/update-demo.mp4".into()
        } else if audio {
            "preview/music.mp4".into()
        } else {
            "preview/island.mp4".into()
        }
    });
    if let Some(parent) = std::path::Path::new(&out_path).parent()
        && !parent.as_os_str().is_empty()
    {
        let _ = std::fs::create_dir_all(parent);
    }
    let (send, recv) = sync_channel::<(usize, FramePixels)>(5);
    OUTPUT.replace(Some(send));
    let writer = std::thread::spawn(move || {
        let (_, first) = recv.recv().expect("first preview frame");
        let size = format!("{}x{}", first.width, first.height);
        let mut ffmpeg = std::process::Command::new("ffmpeg.exe")
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgba",
                "-s",
                &size,
                "-r",
                "30",
                "-i",
                "pipe:0",
                "-an",
                "-vf",
                "pad=ceil(iw/2)*2:ceil(ih/2)*2",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-crf",
                "16",
                "-pix_fmt",
                "yuv420p",
                "-movflags",
                "+faststart",
                &out_path,
            ])
            .creation_flags(0x08000000)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let mut pipe = ffmpeg.stdin.take().unwrap();
        let mut last = first;
        let mut n = 0;
        let mut unique = 1;
        for (i, frame) in recv {
            assert_eq!(last.rgba.len(), frame.rgba.len());
            while n < i {
                pipe.write_all(&last.rgba).unwrap();
                n += 1;
            }
            unique += 1;
            last = frame;
        }
        while n < (FPS * duration) as usize {
            pipe.write_all(&last.rgba).unwrap();
            n += 1;
        }
        drop(pipe);
        assert!(ffmpeg.wait().unwrap().success());
        eprintln!("encoded {unique} distinct captures on a {n} frame timeline -> {out_path}");
    });
    WRITER.replace(Some(writer));
    player_window(
        AppSpec::new("KTP preview", if std::env::var_os("KTP_VOICE_NARROW").is_some() { (560., 420.) } else { (992., 558.) }, || Player::new(None), ui::view),
        if voice_demo {
            record_voice
        } else if update_demo {
            record_update
        } else {
            record
        },
    )
    .window_options(
        WindowOptions::default()
            .transparent(true)
            .always_on_top(true)
            .click_through(true),
    )
    .windows_window(rune::WindowsWindowOptions::default().no_activate(true))
    .run();
    assert_eq!(
        STEP.get(),
        if voice_demo {
            10
        } else if update_demo {
            9
        } else if audio {
            3
        } else {
            20
        },
        "incomplete recording"
    );
}
