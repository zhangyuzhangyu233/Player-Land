//! Native in-process SAPI speech recognition with persistent warm worker reuse,
//! cached hotword grammars, instant cancel, and automatic idle memory release.
use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicU8, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{E_FAIL, ERROR_NOT_FOUND, ERROR_TIMEOUT},
        Media::Speech::*,
        System::Com::*,
    },
    core::*,
};

const IDLE_UNLOAD_TIMEOUT: Duration = Duration::from_secs(120);

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

/// Collapse spurious spaces inserted by Windows Chinese SAPI between adjacent non-ASCII/CJK
/// characters (e.g. `"周 杰 伦 的 Mojito"` -> `"周杰伦的 Mojito"`) while keeping normal spacing
/// around ASCII/Latin tokens (`"OpenAI 发布会"`, `"Always Online"`).
pub fn clean_sapi_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut pending_space = false;
    let mut prev_ascii: Option<bool> = None;
    for ch in raw.chars() {
        if ch.is_whitespace() {
            if !out.is_empty() {
                pending_space = true;
            }
            continue;
        }
        let cur_ascii = ch.is_ascii();
        if pending_space {
            if prev_ascii == Some(true) || cur_ascii {
                out.push(' ');
            }
            pending_space = false;
        }
        out.push(ch);
        prev_ascii = Some(cur_ascii);
    }
    out
}

fn hash_hints(hints: &[String]) -> u64 {
    let mut h = DefaultHasher::new();
    hints.len().hash(&mut h);
    for term in hints {
        term.hash(&mut h);
    }
    h.finish()
}

fn create_recognizer() -> Result<ISpRecognizer> {
    unsafe {
        let category: ISpObjectTokenCategory =
            CoCreateInstance(&SpObjectTokenCategory, None, CLSCTX_INPROC_SERVER)?;
        category.SetId(SPCAT_RECOGNIZERS, false)?;
        let tokens = category.EnumTokens(PCWSTR::null(), w!("Language=804"))?;
        let mut selected = None;
        tokens.Next(1, &mut selected, None)?;
        let engine = selected.ok_or_else(|| Error::from_hresult(ERROR_NOT_FOUND.to_hresult()))?;
        let reco: ISpRecognizer = CoCreateInstance(&SpInprocRecognizer, None, CLSCTX_INPROC_SERVER)?;
        reco.SetRecognizer(&engine)?;
        Ok(reco)
    }
}

fn build_media_grammar(
    ctx: &ISpRecoContext,
    language: u16,
    hints: &[String],
) -> Result<ISpRecoGrammar> {
    unsafe {
        let grammar = ctx.CreateGrammar(2)?;
        grammar.ResetGrammar(language)?;
        let mut root = SPSTATEHANDLE::default();
        let mut items = SPSTATEHANDLE::default();
        let end = SPSTATEHANDLE::default();
        grammar.GetRule(
            w!("Search"),
            1,
            (SPRAF_TopLevel.0 | SPRAF_Dynamic.0) as u32,
            true,
            &mut root,
        )?;
        grammar.GetRule(w!("Media"), 2, SPRAF_Dynamic.0 as u32, true, &mut items)?;
        let mut added = 0;
        for term in hints {
            let word = HSTRING::from(term);
            // Treat file names as literal words, never as SAPI pronunciation markup.
            if grammar
                .AddWordTransition(
                    items,
                    end,
                    &word,
                    w!(" "),
                    SPWT_LEXICAL_NO_SPECIAL_CHARS,
                    1.,
                    std::ptr::null(),
                )
                .is_ok()
            {
                added += 1;
            }
        }
        if added == 0 {
            return Err(E_FAIL.into());
        }
        let mut after_verb = SPSTATEHANDLE::default();
        grammar.CreateNewState(root, &mut after_verb)?;
        for prefix in [
            "搜索",
            "搜索一下",
            "帮我搜索",
            "帮我找一下",
            "播放",
            "帮我播放",
            "我想听",
            "找一下",
            "打开",
        ] {
            grammar.AddWordTransition(
                root,
                after_verb,
                &HSTRING::from(prefix),
                w!(" "),
                SPWT_LEXICAL,
                1.,
                std::ptr::null(),
            )?;
        }
        for state in [root, after_verb] {
            grammar.AddRuleTransition(state, end, items, 1., std::ptr::null())?;
        }
        grammar.Commit(0)?;
        grammar.SetRuleIdState(1, SPRS_ACTIVE)?;
        Ok(grammar)
    }
}

fn read_text(result: &ISpRecoResult) -> Result<String> {
    let mut raw = PWSTR::null();
    unsafe {
        result.GetText(0, u32::MAX, true, &mut raw, None)?;
        if raw.is_null() {
            return Ok(String::new());
        }
        let text = raw.to_string();
        CoTaskMemFree(Some(raw.0.cast()));
        Ok(clean_sapi_text(&text.map_err(|_| E_FAIL)?))
    }
}

/// Long-lived COM recognizer kept exclusively on the warm MTA thread.
struct WarmEngine {
    recognizer: ISpRecognizer,
    context: ISpRecoContext,
    _dictation: ISpRecoGrammar,
    language: u16,
    media: Option<(u64, ISpRecoGrammar)>,
}

impl WarmEngine {
    fn new() -> Result<Self> {
        unsafe {
            let recognizer = create_recognizer()?;
            let context = recognizer.CreateRecoContext()?;
            recognizer.SetRecoState(SPRST_INACTIVE)?;
            context.SetNotifyWin32Event()?;
            let mask = [
                SPEI_RESERVED1,
                SPEI_RESERVED2,
                SPEI_HYPOTHESIS,
                SPEI_RECOGNITION,
                SPEI_END_SR_STREAM,
            ]
            .into_iter()
            .fold(0u64, |mask, id| mask | (1u64 << id.0));
            context.SetInterest(mask, mask)?;
            let dictation = context.CreateGrammar(1)?;
            dictation.LoadDictation(PCWSTR::null(), SPLO_STATIC)?;
            dictation.SetDictationState(SPRS_ACTIVE)?;
            let mut status = SPRECOGNIZERSTATUS::default();
            recognizer.GetStatus(&mut status)?;
            Ok(Self {
                recognizer,
                context,
                _dictation: dictation,
                language: status.aLangID[0],
                media: None,
            })
        }
    }

    fn drain_stale_events(&self) {
        unsafe {
            loop {
                let mut event = SPEVENT::default();
                let mut count = 0;
                if self.context.GetEvents(1, &mut event, &mut count).is_err() || count == 0 {
                    break;
                }
                if event._bitfield >> 16 == SPET_LPARAM_IS_OBJECT.0 && event.lParam.0 != 0 {
                    let _ = IUnknown::from_raw(event.lParam.0 as *mut _);
                }
            }
        }
    }

    fn sync_hints(&mut self, hints: &[String]) {
        if hints.is_empty() {
            if let Some((_, old)) = self.media.take() {
                unsafe {
                    let _ = old.SetRuleIdState(1, SPRS_INACTIVE);
                }
            }
            return;
        }
        let h = hash_hints(hints);
        if self.media.as_ref().is_some_and(|(cached, _)| *cached == h) {
            return;
        }
        if let Some((_, old)) = self.media.take() {
            unsafe {
                let _ = old.SetRuleIdState(1, SPRS_INACTIVE);
            }
        }
        match build_media_grammar(&self.context, self.language, hints) {
            Ok(grammar) => self.media = Some((h, grammar)),
            Err(err) => eprintln!("SAPI media grammar unavailable: {err}"),
        }
    }

    fn recognize(
        &mut self,
        chunks: Receiver<Vec<u8>>,
        hints: &[String],
        cancel: Option<&AtomicU8>,
        on_partial: &mut dyn FnMut(&str, bool),
    ) -> Result<String> {
        let is_cancelled = || {
            cancel.is_some_and(|c| {
                let v = c.load(Ordering::Acquire);
                v == crate::capture::CMD_CANCEL || v == crate::capture::CMD_IDLE_TIMEOUT
            })
        };

        unsafe {
            let _ = self.recognizer.SetRecoState(SPRST_INACTIVE_WITH_PURGE);
            self.drain_stale_events();
            self.sync_hints(hints);

            if is_cancelled() {
                return Ok(String::new());
            }

            let audio = crate::pcm_stream::stream(chunks)?;
            self.recognizer.SetInput(&audio, false)?;
            self.recognizer.SetRecoState(SPRST_ACTIVE)?;

            let started = Instant::now();
            let mut confirmed = String::new();
            let mut previous = String::new();
            let outcome: Result<String> = loop {
                if is_cancelled() {
                    break Ok(String::new());
                }
                if started.elapsed() > Duration::from_secs(75) {
                    break Err(ERROR_TIMEOUT.to_hresult().into());
                }
                // Short wait slice so cancel returns in <30 ms without burning CPU.
                let _ = self.context.WaitForNotifyEvent(35);
                if is_cancelled() {
                    break Ok(String::new());
                }
                let mut stream_done: Option<Result<String>> = None;
                loop {
                    let mut event = SPEVENT::default();
                    let mut count = 0;
                    if let Err(e) = self.context.GetEvents(1, &mut event, &mut count) {
                        stream_done = Some(Err(e));
                        break;
                    }
                    if count == 0 {
                        break;
                    }
                    let kind = SPEVENTENUM(event._bitfield & 0xffff);
                    if kind == SPEI_END_SR_STREAM {
                        let hr = HRESULT(event.lParam.0 as i32);
                        stream_done = Some(hr.ok().map(|()| confirmed.clone()));
                        break;
                    }
                    if event._bitfield >> 16 != SPET_LPARAM_IS_OBJECT.0 || event.lParam.0 == 0 {
                        continue;
                    }
                    // GetEvents transfers the event's reference. Drop it even if text extraction fails.
                    let object = IUnknown::from_raw(event.lParam.0 as *mut _);
                    if !matches!(kind, SPEI_HYPOTHESIS | SPEI_RECOGNITION) {
                        continue;
                    }
                    let Ok(reco_res) = object.cast::<ISpRecoResult>() else {
                        continue;
                    };
                    let Ok(phrase) = read_text(&reco_res) else {
                        continue;
                    };
                    if phrase.is_empty() {
                        continue;
                    }
                    let full = if confirmed.is_empty() {
                        phrase
                    } else {
                        clean_sapi_text(&format!("{confirmed} {phrase}"))
                    };
                    let is_final = kind == SPEI_RECOGNITION;
                    if previous != full || is_final {
                        on_partial(&full, is_final);
                        previous.clone_from(&full);
                    }
                    if is_final {
                        confirmed = full;
                    }
                }
                if let Some(done) = stream_done {
                    break done;
                }
            };

            let stop_state = if is_cancelled() {
                SPRST_INACTIVE_WITH_PURGE
            } else {
                SPRST_INACTIVE
            };
            let _ = self.recognizer.SetRecoState(stop_state);
            let _ = self.recognizer.SetInput(Option::<&IUnknown>::None, false);
            self.drain_stale_events();
            outcome
        }
    }
}

enum WorkerJob {
    Recognize {
        chunks: Receiver<Vec<u8>>,
        hints: Vec<String>,
        cancel: Option<Arc<AtomicU8>>,
        events: Sender<(String, bool)>,
        reply: Sender<Result<String>>,
    },
    Warmup {
        reply: Sender<Result<()>>,
    },
    Shutdown,
}

fn worker_slot() -> &'static Mutex<Option<Sender<WorkerJob>>> {
    static SLOT: OnceLock<Mutex<Option<Sender<WorkerJob>>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

fn ensure_worker() -> Sender<WorkerJob> {
    let mut slot = worker_slot().lock().unwrap();
    if let Some(tx) = slot.as_ref() {
        return tx.clone();
    }
    let (tx, rx) = mpsc::channel::<WorkerJob>();
    *slot = Some(tx.clone());
    let _ = std::thread::Builder::new()
        .name("sapi-warm-worker".into())
        .spawn(move || {
            let init_hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            let _apt = init_hr.is_ok().then_some(Apartment);
            let mut engine: Option<WarmEngine> = None;

            loop {
                let job = match rx.recv_timeout(IDLE_UNLOAD_TIMEOUT) {
                    Ok(job) => job,
                    Err(RecvTimeoutError::Timeout) | Err(RecvTimeoutError::Disconnected) => break,
                };
                match job {
                    WorkerJob::Shutdown => break,
                    WorkerJob::Warmup { reply } => {
                        let res = if engine.is_some() {
                            Ok(())
                        } else {
                            match WarmEngine::new() {
                                Ok(e) => {
                                    engine = Some(e);
                                    Ok(())
                                }
                                Err(err) => Err(err),
                            }
                        };
                        let _ = reply.send(res);
                    }
                    WorkerJob::Recognize {
                        chunks,
                        hints,
                        cancel,
                        events,
                        reply,
                    } => {
                        let mut cb = |text: &str, is_final: bool| {
                            let _ = events.send((text.to_owned(), is_final));
                        };
                        let res = if let Some(eng) = engine.as_mut() {
                            eng.recognize(chunks, &hints, cancel.as_deref(), &mut cb)
                        } else {
                            match WarmEngine::new() {
                                Ok(mut fresh) => {
                                    let out = fresh.recognize(
                                        chunks,
                                        &hints,
                                        cancel.as_deref(),
                                        &mut cb,
                                    );
                                    engine = Some(fresh);
                                    out
                                }
                                Err(err) => Err(err),
                            }
                        };
                        if res.is_err() {
                            // Drop potentially unhealthy COM instance so next session starts clean.
                            engine = None;
                        }
                        let _ = reply.send(res);
                    }
                }
            }

            // Explicitly release COM objects before Apartment drops CoUninitialize.
            drop(engine);
            if let Ok(mut guard) = worker_slot().lock() {
                *guard = None;
            }
        });
    tx
}

fn map_sapi_err(err: Error) -> String {
    if err.code() == ERROR_NOT_FOUND.to_hresult() {
        "未检测到离线识别引擎，请在 Windows 语言设置中安装语音包".into()
    } else if err.code() == ERROR_TIMEOUT.to_hresult() {
        "Windows 离线听写超时，请重试".into()
    } else {
        format!("Windows SAPI 听写失败 · {err}")
    }
}

/// Pre-initializes the warm SAPI engine on the background MTA thread (idempotent).
pub fn warmup() -> std::result::Result<(), String> {
    let tx = ensure_worker();
    let (reply_tx, reply_rx) = mpsc::channel();
    if tx.send(WorkerJob::Warmup { reply: reply_tx }).is_err() {
        if let Ok(mut guard) = worker_slot().lock() {
            *guard = None;
        }
        let tx = ensure_worker();
        let (reply_tx, reply_rx) = mpsc::channel();
        tx.send(WorkerJob::Warmup { reply: reply_tx })
            .map_err(|_| "离线听写线程不可用".to_owned())?;
        return reply_rx
            .recv()
            .map_err(|_| "离线听写线程异常退出".to_owned())?
            .map_err(map_sapi_err);
    }
    reply_rx
        .recv()
        .map_err(|_| "离线听写线程异常退出".to_owned())?
        .map_err(map_sapi_err)
}

/// Releases the warm SAPI engine and all COM resources immediately (e.g. when disabling
/// voice input, switching to Cloud API, or shutting down Player Land).
pub fn shutdown() {
    if let Ok(mut guard) = worker_slot().lock()
        && let Some(tx) = guard.take()
    {
        let _ = tx.send(WorkerJob::Shutdown);
    }
}

/// Streaming recognition using the warm in-process SAPI worker with instant cancel support.
/// `on_event(text, is_final)` fires on both live hypotheses (`is_final == false`) and
/// SAPI-confirmed phrases (`is_final == true`).
pub fn recognize_streaming(
    chunks: Receiver<Vec<u8>>,
    hints: &[String],
    cancel: Option<Arc<AtomicU8>>,
    mut on_event: impl FnMut(&str, bool),
) -> std::result::Result<String, String> {
    let (events_tx, events_rx) = mpsc::channel::<(String, bool)>();
    let (reply_tx, reply_rx) = mpsc::channel::<Result<String>>();
    let job = WorkerJob::Recognize {
        chunks,
        hints: hints.to_vec(),
        cancel,
        events: events_tx,
        reply: reply_tx,
    };

    let mut tx = ensure_worker();
    if let Err(mpsc::SendError(retry_job)) = tx.send(job) {
        if let Ok(mut guard) = worker_slot().lock() {
            *guard = None;
        }
        tx = ensure_worker();
        tx.send(retry_job)
            .map_err(|_| "离线听写线程不可用".to_owned())?;
    }

    while let Ok((text, is_final)) = events_rx.recv() {
        on_event(&text, is_final);
    }

    reply_rx
        .recv()
        .map_err(|_| "离线听写线程异常退出".to_owned())?
        .map_err(map_sapi_err)
}

pub fn recognize(
    chunks: Receiver<Vec<u8>>,
    hints: &[String],
    mut partial: impl FnMut(&str),
) -> std::result::Result<String, String> {
    recognize_streaming(chunks, hints, None, |text, _| partial(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_sapi_text_collapses_cjk_gaps_and_preserves_latin_spaces() {
        assert_eq!(clean_sapi_text("周 杰 伦 的 Mojito"), "周杰伦的 Mojito");
        assert_eq!(clean_sapi_text("搜索 液 态 玻 璃"), "搜索液态玻璃");
        assert_eq!(clean_sapi_text("OpenAI  发 布 会"), "OpenAI 发布会");
        assert_eq!(clean_sapi_text("Always   Online"), "Always Online");
        assert_eq!(clean_sapi_text("  窗 外 的 雨 声  "), "窗外的雨声");
    }

    #[test]
    fn warm_engine_reuse_accelerates_subsequent_calls() {
        let _ = warmup();
        let make_silence = || {
            let (tx, rx) = mpsc::channel();
            tx.send(vec![0u8; crate::capture::BYTES_PER_SEC / 2]).unwrap();
            drop(tx);
            rx
        };
        let hints = vec!["周杰伦".to_owned(), "Mojito".to_owned()];
        let t1 = Instant::now();
        let r1 = recognize(make_silence(), &hints, |_| {});
        let d1 = t1.elapsed();
        assert!(r1.is_ok(), "first call failed: {r1:?}");

        let t2 = Instant::now();
        let r2 = recognize(make_silence(), &hints, |_| {});
        let d2 = t2.elapsed();
        assert!(r2.is_ok(), "warm call failed: {r2:?}");
        eprintln!("SAPI warm test: first={d1:?}, second(cached grammar)={d2:?}");
        shutdown();
    }
}
