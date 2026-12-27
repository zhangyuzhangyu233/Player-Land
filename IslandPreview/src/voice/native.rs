//! Local dictation runs in the player. No helper, command line, API key or temporary audio.
use super::{hotwords::Sources, VoiceTarget, WorkerMsg};
use player_land_voice::{capture::*, offline};
use rune::Waker;
use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU8, AtomicU32, AtomicU64, Ordering},
        mpsc,
    },
    time::Instant,
};

pub(super) struct Session {
    pub target: VoiceTarget,
    pub wake: Option<Waker>,
    pub mailbox: Arc<Mutex<VecDeque<WorkerMsg>>>,
    pub level: Arc<AtomicU32>,
    pub command: Arc<AtomicU8>,
    pub device: String,
}

impl Session {
    fn notify(&self, msg: WorkerMsg) {
        self.mailbox.lock().unwrap().push_back(msg);
        if let Some(wake) = &self.wake {
            wake();
        }
    }

    fn meter(&self, level: f32) {
        let clamped = level.clamp(0.0, 1.0);
        let prev = f32::from_bits(self.level.swap(clamped.to_bits(), Ordering::Relaxed));
        // Throttle redundant UI wakes during steady silence (0.0 -> 0.0 at 40 Hz).
        if (prev - clamped).abs() > 0.002 || (prev > 0.0) != (clamped > 0.0) {
            if let Some(wake) = &self.wake {
                wake();
            }
        }
    }

    pub fn run(self, sources: Sources) {
        let target = self.target;
        let result = self.dictate(sources);
        self.meter(0.);
        match result {
            Ok(Some(text)) => self.notify(WorkerMsg::Transcribed { target, text }),
            Ok(None) => self.notify(WorkerMsg::DictationFailed(String::new())),
            Err(err) => self.notify(WorkerMsg::DictationFailed(err)),
        }
    }

    fn dictate(&self, sources: Sources) -> Result<Option<String>, String> {
        let started = Instant::now();
        let confirmed_ms = AtomicU64::new(0);
        let (tx, rx) = mpsc::channel();
        let audio = Arc::new(Mutex::new(SharedAudio {
            offline: Some(tx),
            ..Default::default()
        }));
        std::thread::scope(|threads| {
            // Start capture immediately. PCM queues while hotwords/grammar synchronize.
            let recognizer = threads.spawn(|| {
                let (hints, tags) = sources.prepare();
                if self.command.load(Ordering::Acquire) == CMD_CANCEL {
                    return Ok(None);
                }
                self.notify(WorkerMsg::MediaTags(tags));
                let mut last_partial = String::new();
                let result = offline::recognize_streaming(
                    rx,
                    &hints.phrases,
                    Some(self.command.clone()),
                    |phrase, is_final| {
                        if is_final {
                            confirmed_ms.store(started.elapsed().as_millis() as u64, Ordering::Release);
                        }
                        if !phrase.is_empty() && phrase != last_partial {
                            last_partial.clear();
                            last_partial.push_str(phrase);
                            self.notify(WorkerMsg::Partial {
                                target: self.target,
                                text: phrase.to_owned(),
                            });
                        }
                    },
                );
                match result {
                    Ok(text) => Ok(Some(hints.query(&text))),
                    Err(err) => {
                        self.command.store(CMD_CANCEL, Ordering::Release);
                        Err(err)
                    }
                }
            });
            let recording = self.capture(&audio, started, &confirmed_ms);
            let state = self.command.load(Ordering::Acquire);
            if recording.is_ok() && !matches!(state, CMD_CANCEL | CMD_IDLE_TIMEOUT) {
                self.notify(WorkerMsg::Transcribing);
            }
            // Closing the PCM channel is the native stream's EOF, including on cancel/error.
            audio.lock().unwrap().offline.take();
            let result = recognizer.join().map_err(|_| "离线听写线程异常退出")?;
            recording?;
            let text = result?;
            if matches!(state, CMD_CANCEL | CMD_IDLE_TIMEOUT) {
                return Ok(None);
            }
            text.filter(|s| !s.trim().is_empty())
                .map(Some)
                .ok_or_else(|| "未识别到有效语音内容".into())
        })
    }

    fn capture(
        &self,
        audio: &Arc<Mutex<SharedAudio>>,
        started: Instant,
        confirmed_ms: &AtomicU64,
    ) -> Result<(), String> {
        #[cfg(feature = "playback-test")]
        if let Some(path) = std::env::var_os("KTP_VOICE_TEST_PCM") {
            let pcm = std::fs::read(path).map_err(|e| format!("读取离线听写样本失败 · {e}"))?;
            let start = Instant::now();
            let mut meter = SpeechMeter::default();
            for (i, chunk) in pcm.chunks(800).enumerate() {
                if self.command.load(Ordering::Acquire) != CMD_RUNNING {
                    break;
                }
                audio.lock().unwrap().push_pcm(chunk);
                self.meter(meter.analyze(chunk).0);
                let due = std::time::Duration::from_millis(25 * (i as u64 + 1));
                std::thread::sleep(due.saturating_sub(start.elapsed()));
            }
            return Ok(());
        }
        let device = (!self.device.is_empty()).then_some(self.device.as_str());
        record_microphone_with_confirmed(
            &self.command,
            audio,
            started,
            device,
            Some(confirmed_ms),
            |level| self.meter(level),
        )
    }
}

pub(super) fn test_engine() -> Result<u64, String> {
    let start = Instant::now();
    let (tx, rx) = mpsc::channel();
    tx.send(vec![0; BYTES_PER_SEC / 2]).unwrap();
    drop(tx);
    offline::recognize(rx, &[], |_| {})?;
    Ok(start.elapsed().as_millis() as u64)
}

pub(super) fn warmup_async() {
    let _ = std::thread::Builder::new()
        .name("sapi-warmup".into())
        .spawn(|| {
            let _ = offline::warmup();
        });
}

pub(super) fn shutdown() {
    offline::shutdown();
}
