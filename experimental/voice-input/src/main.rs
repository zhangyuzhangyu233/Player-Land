//! Player Land Experimental Module: Voice Input (`player-land-voice`)
//!
//! Native microphone capture, offline dictation and WinHTTP speech APIs.

mod endpoint;
use player_land_voice::{capture::*, offline};
use endpoint::{ApiProtocol, Endpoint};

use std::io::{self, BufRead, Write};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const STREAM_WINDOW_BYTES: usize = BYTES_PER_SEC * 24; // cap live partial upload to latest 24s
#[derive(Default)]
struct StreamState {
    last_partial: String,
    last_partial_offset: usize,
    fatal_error: Option<String>,
}

fn normalize_transcript(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_fatal_api_error(err: &str) -> bool {
    err.contains("HTTP 4") || err.contains("响应格式")
}

fn should_trigger_stream_pass(
    speech_bytes: usize,
    last_speech_offset: usize,
    last_sent_speech_offset: usize,
    since_last_speech_ms: u64,
    since_last_req_ms: u64,
) -> bool {
    if speech_bytes < BYTES_PER_SEC * 30 / 100 {
        return false;
    }
    if last_speech_offset <= last_sent_speech_offset {
        return false;
    }
    let delta_bytes = last_speech_offset - last_sent_speech_offset;
    // Trigger quickly right after a brief pause in speech (~320ms), or periodically (~900ms) during continuous speech.
    (since_last_speech_ms >= 320 && delta_bytes >= BYTES_PER_SEC * 15 / 100)
        || (since_last_req_ms >= 900 && delta_bytes >= BYTES_PER_SEC * 40 / 100)
}

fn emit(line: &str) {
    let mut out = io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

fn emit_error(msg: &str) {
    let clean = msg.replace(['\r', '\n'], " ");
    emit(&format!("ERROR {}", clean.trim()));
}

struct CliArgs {
    version: bool,
    list_mics: bool,
    test: bool,
    test_pcm: bool,
    hotwords: Vec<String>,
    endpoint: String,
    model: String,
    language: Option<String>,
    device: Option<String>,
}

fn parse_args() -> Result<CliArgs, String> {
    let mut args = std::env::args().skip(1);
    let mut version = false;
    let mut list_mics = false;
    let mut test = false;
    let mut test_pcm = false;
    let mut hotwords = Vec::new();
    let mut endpoint = String::new();
    let mut model = String::from("whisper-1");
    let mut language = None;
    let mut device = None;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--version" | "-V" => version = true,
            "--list-mics" => list_mics = true,
            "--test" => test = true,
            "--test-pcm" => test_pcm = true,
            "--hotword" => hotwords.push(args.next().ok_or("缺少热词")?),
            "--endpoint" => {
                endpoint = args
                    .next()
                    .ok_or_else(|| "缺少 --endpoint 参数".to_owned())?;
            }
            "--model" => {
                model = args.next().ok_or_else(|| "缺少 --model 参数".to_owned())?;
            }
            "--lang" | "--language" => {
                let l = args.next().ok_or_else(|| "缺少 --lang 参数".to_owned())?;
                if !l.trim().is_empty() {
                    language = Some(l.trim().to_owned());
                }
            }
            "--device" => {
                let d = args.next().ok_or_else(|| "缺少 --device 参数".to_owned())?;
                if !d.trim().is_empty() {
                    device = Some(d.trim().to_owned());
                }
            }
            other => return Err(format!("未知参数: {other}")),
        }
    }

    Ok(CliArgs {
        version,
        list_mics,
        test,
        test_pcm,
        hotwords,
        endpoint,
        model,
        language,
        device,
    })
}

fn silent_test_pcm() -> Vec<u8> {
    vec![0; BYTES_PER_SEC * 35 / 100]
}

/// Diagnostic input replaces only the microphone. Use the normal worker, IPC and finalization.
fn record_pcm_stream(shared: &Mutex<SharedAudio>) -> Result<(), String> {
    use std::io::Read;
    let mut input = io::stdin().lock();
    let mut buffer = [0; 1600];
    let mut length = 0;
    let mut meter = SpeechMeter::default();
    emit("READY");
    loop {
        let n = input
            .read(&mut buffer)
            .map_err(|e| format!("无法读取测试录音 · {e}"))?;
        length += n;
        if length > MAX_PCM_BYTES || n == 0 && (length < MIN_PCM_BYTES || length % 2 != 0) {
            return Err("请输入 0.15 到 60 秒的 16 kHz 单声道有符号 16 位小端 PCM".into());
        }
        if n == 0 {
            return Ok(());
        }
        let chunk = &buffer[..n];
        shared.lock().unwrap().push_pcm(chunk);
        let (level, _, _) = meter.analyze(chunk);
        emit(&format!("LEVEL {level:.3}"));
    }
}

fn main() {
    let cli = match parse_args() {
        Ok(c) => c,
        Err(e) => {
            emit_error(&e);
            std::process::exit(2);
        }
    };

    if cli.version {
        emit(&format!("player-land-voice {VERSION}"));
        return;
    }

    if cli.list_mics {
        for (idx, name) in list_microphones() {
            emit(&format!("MIC {idx}\t{name}"));
        }
        return;
    }

    let api_key = std::env::var("KTP_VOICE_API_KEY").unwrap_or_default();
    let endpoint = endpoint::resolve(&cli.endpoint, &cli.model, &api_key).unwrap_or_else(|e| {
        emit_error(e);
        std::process::exit(2);
    });
    let local = endpoint.protocol == ApiProtocol::WindowsOffline;
    let started = Instant::now();
    if cli.test {
        // Never touch the microphone during a self-test.
        let silence = silent_test_pcm();
        let result = if local {
            let (tx, rx) = std::sync::mpsc::channel();
            tx.send(silence).unwrap();
            drop(tx);
            offline::recognize(rx, &[], |_| {})
        } else {
            transcribe_wav(
                &endpoint,
                &api_key,
                &cli.model,
                cli.language.as_deref(),
                &encode_wav(&silence),
            )
        };
        if let Err(err) = result {
            emit_error(&err);
            std::process::exit(1);
        }
        emit(&format!("OK {}", started.elapsed().as_millis()));
        return;
    }

    let cmd = Arc::new(AtomicU8::new(CMD_RUNNING));
    let mut audio = SharedAudio::default();
    let local_worker = local.then(|| {
        let (tx, rx) = std::sync::mpsc::channel();
        audio.offline = Some(tx);
        let cmd = Arc::clone(&cmd);
        std::thread::spawn(move || {
            let result = offline::recognize(rx, &cli.hotwords, |text| emit(&format!("PARTIAL {text}")));
            if result.is_err() {
                cmd.store(CMD_CANCEL, Ordering::SeqCst);
            }
            result
        })
    });
    let shared_audio = Arc::new(Mutex::new(audio));
    let stream_state = Arc::new(Mutex::new(StreamState::default()));

    if !cli.test_pcm {
        // Listen for STOP / CANCEL on stdin without blocking the capture loop.
        let stdin_cmd = Arc::clone(&cmd);
        std::thread::spawn(move || {
            let stdin = io::stdin();
            for line in stdin.lock().lines() {
                match line {
                    Ok(text) => {
                        let trimmed = text.trim();
                        if trimmed.eq_ignore_ascii_case("STOP") {
                            stdin_cmd.store(CMD_STOP, Ordering::SeqCst);
                            break;
                        }
                        if trimmed.eq_ignore_ascii_case("CANCEL") {
                            stdin_cmd.store(CMD_CANCEL, Ordering::SeqCst);
                            break;
                        }
                    }
                    Err(_) => {
                        stdin_cmd.store(CMD_CANCEL, Ordering::SeqCst);
                        break;
                    }
                }
            }
            if stdin_cmd.load(Ordering::SeqCst) == CMD_RUNNING {
                stdin_cmd.store(CMD_CANCEL, Ordering::SeqCst);
            }
        });
    }

    // Windows streams samples directly to SAPI. DeepSeek only accepts the final recording.
    let stream_worker = (!cli.test_pcm
        && !matches!(
            endpoint.protocol,
            ApiProtocol::DeepSeekAsr | ApiProtocol::WindowsOffline
        ))
    .then(|| {
        let cmd = Arc::clone(&cmd);
        let shared_audio = Arc::clone(&shared_audio);
        let stream_state = Arc::clone(&stream_state);
        let endpoint = endpoint.clone();
        let api_key = api_key.clone();
        let model = cli.model.clone();
        let language = cli.language.clone();
        std::thread::spawn(move || {
            let mut last_sent_speech_offset = 0usize;
            let mut last_req_at = Instant::now() - Duration::from_secs(2);
            while cmd.load(Ordering::SeqCst) == CMD_RUNNING {
                std::thread::sleep(Duration::from_millis(140));
                if cmd.load(Ordering::SeqCst) != CMD_RUNNING {
                    break;
                }
                let elapsed_ms = started.elapsed().as_millis() as u64;
                let snap = {
                    let guard = match shared_audio.lock() {
                        Ok(g) => g,
                        Err(_) => break,
                    };
                    let since_speech = elapsed_ms.saturating_sub(guard.last_speech_ms);
                    let since_req = last_req_at.elapsed().as_millis() as u64;
                    if should_trigger_stream_pass(
                        guard.speech_bytes,
                        guard.last_speech_offset,
                        last_sent_speech_offset,
                        since_speech,
                        since_req,
                    ) {
                        let total_len = guard.pcm.len();
                        let speech_off = guard.last_speech_offset;
                        let start = total_len.saturating_sub(STREAM_WINDOW_BYTES);
                        // Ensure 2-byte PCM sample alignment.
                        let aligned_start = start & !1;
                        Some((guard.pcm[aligned_start..].to_vec(), total_len, speech_off))
                    } else {
                        None
                    }
                };

                let Some((pcm_slice, total_len, speech_off)) = snap else {
                    continue;
                };
                last_sent_speech_offset = speech_off;
                last_req_at = Instant::now();
                let wav = encode_wav(&pcm_slice);
                match transcribe_wav(&endpoint, &api_key, &model, language.as_deref(), &wav) {
                    Ok(raw) => {
                        if cmd.load(Ordering::SeqCst) != CMD_RUNNING {
                            break;
                        }
                        let clean = normalize_transcript(&raw);
                        if !clean.is_empty()
                            && let Ok(mut st) = stream_state.lock()
                        {
                            st.last_partial_offset = total_len;
                            if st.last_partial != clean {
                                st.last_partial = clean.clone();
                                emit(&format!("PARTIAL {clean}"));
                            }
                        }
                    }
                    Err(e) => {
                        if is_fatal_api_error(&e) {
                            if let Ok(mut st) = stream_state.lock() {
                                st.fatal_error = Some(e);
                            }
                            cmd.store(CMD_CANCEL, Ordering::SeqCst);
                            break;
                        }
                    }
                }
            }
        })
    });

    let recorded = if cli.test_pcm {
        record_pcm_stream(&shared_audio)
    } else {
        emit("READY");
        record_microphone(&cmd, &shared_audio, started, cli.device.as_deref(), |level| emit(&format!("LEVEL {level:.3}")))
    };
    // Also stop the snapshot worker when the 60-second capture limit ends the loop.
    let _ = cmd.compare_exchange(CMD_RUNNING, CMD_STOP, Ordering::SeqCst, Ordering::SeqCst);
    if recorded.is_err() {
        cmd.store(CMD_CANCEL, Ordering::SeqCst);
    }
    if let Some(worker) = stream_worker {
        let _ = worker.join();
    }
    if let Err(e) = recorded {
        emit_error(&e);
        std::process::exit(1);
    }

    if let Ok(st) = stream_state.lock()
        && let Some(err) = st.fatal_error.as_deref()
    {
        emit_error(err);
        std::process::exit(1);
    }

    let final_cmd = cmd.load(Ordering::SeqCst);
    if let Some(worker) = local_worker {
        shared_audio.lock().unwrap().offline.take();
        if !matches!(final_cmd, CMD_CANCEL | CMD_IDLE_TIMEOUT) {
            emit("TRANSCRIBING");
        }
        let text = finish_local(worker);
        if !matches!(final_cmd, CMD_CANCEL | CMD_IDLE_TIMEOUT) {
            emit_transcript(&text, "");
            return;
        }
    }
    if final_cmd == CMD_IDLE_TIMEOUT {
        emit("IDLE_TIMEOUT");
        return;
    }
    if final_cmd == CMD_CANCEL {
        return;
    }

    let (pcm, last_speech_offset) = match shared_audio.lock() {
        Ok(g) => (g.pcm.clone(), g.last_speech_offset),
        Err(_) => (Vec::new(), 0),
    };

    if pcm.len() < MIN_PCM_BYTES {
        emit_error("录音时间太短，请清晰说话后再点击结束");
        std::process::exit(1);
    }

    let (cached_partial, cached_offset) = match stream_state.lock() {
        Ok(st) => (st.last_partial.clone(), st.last_partial_offset),
        Err(_) => (String::new(), 0),
    };

    // Zero-latency fast path: if streaming already transcribed past the final voiced frame,
    // lock in the clean result immediately without forcing an extra round-trip.
    if !cached_partial.is_empty() && cached_offset + BYTES_PER_SEC / 4 >= last_speech_offset {
        emit(&format!("RESULT {cached_partial}"));
        return;
    }

    emit("TRANSCRIBING");
    let wav = encode_wav(&pcm);
    match transcribe_wav(
        &endpoint,
        &api_key,
        &cli.model,
        cli.language.as_deref(),
        &wav,
    ) {
        Ok(text) => emit_transcript(&text, &cached_partial),
        Err(e) => {
            if !cached_partial.is_empty() && !is_fatal_api_error(&e) {
                emit(&format!("RESULT {cached_partial}"));
            } else {
                emit_error(&e);
                std::process::exit(1);
            }
        }
    }
}

fn finish_local(worker: std::thread::JoinHandle<Result<String, String>>) -> String {
    match worker.join() {
        Ok(Ok(text)) => return text,
        Ok(Err(err)) => emit_error(&err),
        Err(_) => emit_error("离线听写线程意外退出"),
    }
    std::process::exit(1);
}

fn emit_transcript(text: &str, cached_partial: &str) {
    let clean = normalize_transcript(text);
    let result = if clean.is_empty() {
        cached_partial
    } else {
        &clean
    };
    if result.is_empty() {
        emit_error("未识别到有效语音内容");
        std::process::exit(1);
    }
    emit(&format!("RESULT {result}"));
}

fn encode_wav(pcm_le_i16: &[u8]) -> Vec<u8> {
    let data_len = pcm_le_i16.len() as u32;
    let riff_len = 36u32.saturating_add(data_len);
    let byte_rate = SAMPLE_RATE * u32::from(CHANNELS) * u32::from(BITS_PER_SAMPLE / 8);
    let block_align = CHANNELS * (BITS_PER_SAMPLE / 8);

    let mut out = Vec::with_capacity(44 + pcm_le_i16.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_len.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // PCM fmt chunk size
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM format = 1
    out.extend_from_slice(&CHANNELS.to_le_bytes());
    out.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&BITS_PER_SAMPLE.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(pcm_le_i16);
    out
}

#[derive(Debug, PartialEq, Eq)]
struct ParsedUrl {
    https: bool,
    host: String,
    port: u16,
    path: String,
}

fn parse_endpoint_url(raw: &str) -> Result<ParsedUrl, String> {
    let trimmed = raw.trim();
    let (https, rest) = if let Some(r) = trimmed.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        (false, r)
    } else {
        return Err("API 地址必须以 https:// 或 http:// 开头".into());
    };

    let (authority, path_part) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/v1/audio/transcriptions"),
    };
    if authority.is_empty() {
        return Err("API 地址缺少主机名".into());
    }

    let default_port = if https { 443 } else { 80 };
    let (host, port) =
        if let Some(bracket_end) = authority.strip_prefix('[').and_then(|s| s.find(']')) {
            let host_inner = &authority[1..=bracket_end];
            let after = &authority[bracket_end + 2..];
            let port = if let Some(p) = after.strip_prefix(':') {
                p.parse::<u16>().map_err(|_| "API 端口号无效".to_owned())?
            } else {
                default_port
            };
            (host_inner.to_owned(), port)
        } else if let Some((h, p)) = authority.rsplit_once(':') {
            let port = p.parse::<u16>().map_err(|_| "API 端口号无效".to_owned())?;
            (h.to_owned(), port)
        } else {
            (authority.to_owned(), default_port)
        };

    if host.is_empty() {
        return Err("API 地址缺少主机名".into());
    }

    Ok(ParsedUrl {
        https,
        host,
        port,
        path: if path_part.is_empty() {
            "/v1/audio/transcriptions".to_owned()
        } else {
            path_part.to_owned()
        },
    })
}

fn build_chat_audio_request_body(model: &str, wav: &[u8]) -> Vec<u8> {
    let b64 = encode_base64(wav);
    let safe_model = model.trim().replace(['\\', '"', '\r', '\n'], "");
    let prompt = "请将这段语音准确转写为纯文本搜索关键词，保留中英文原词，不要输出解释、引号或多余内容。如果听不清或没有说话，返回空字符串。";
    format!(
        r#"{{"model":"{safe_model}","temperature":0.0,"messages":[{{"role":"user","content":[{{"type":"text","text":"{prompt}"}},{{"type":"input_audio","input_audio":{{"data":"{b64}","format":"wav"}}}}]}}]}}"#
    )
    .into_bytes()
}

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn build_gemini_request_body(wav: &[u8]) -> Vec<u8> {
    let b64 = encode_base64(wav);
    let prompt = "请将这段语音准确转写为纯文本搜索关键词，保留中英文原词，不要输出解释、引号或多余内容。如果听不清或没有说话，返回空字符串。";
    format!(
        r#"{{"contents":[{{"role":"user","parts":[{{"text":"{prompt}"}},{{"inlineData":{{"mimeType":"audio/wav","data":"{b64}"}}}}]}}],"generationConfig":{{"temperature":0.0}}}}"#
    )
    .into_bytes()
}

fn build_multipart_body(
    boundary: &str,
    proto: ApiProtocol,
    model: &str,
    language: Option<&str>,
    wav: &[u8],
) -> Vec<u8> {
    let mut body = Vec::with_capacity(wav.len() + 512);
    let mut push_field = |name: &str, value: &str| {
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        body.extend_from_slice(
            format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes(),
        );
        body.extend_from_slice(value.as_bytes());
        body.extend_from_slice(b"\r\n");
    };

    if proto == ApiProtocol::OpenAiMultipart {
        push_field("model", model);
        push_field("response_format", "json");
        if let Some(lang) = language.filter(|l| !l.trim().is_empty()) {
            push_field("language", lang.trim());
        }
    }

    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        b"Content-Disposition: form-data; name=\"file\"; filename=\"voice.wav\"\r\n",
    );
    body.extend_from_slice(b"Content-Type: audio/wav\r\n\r\n");
    body.extend_from_slice(wav);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    body
}

#[cfg(windows)]
fn transcribe_wav(
    endpoint: &Endpoint,
    api_key: &str,
    model: &str,
    language: Option<&str>,
    wav: &[u8],
) -> Result<String, String> {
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
        fn WinHttpWriteData(
            request: HInternet,
            buffer: *const u8,
            to_write: u32,
            written: *mut u32,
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

    let proto = endpoint.protocol;
    if api_key.contains(char::is_control) {
        return Err("API Key 含无效控制字符，请重新粘贴".into());
    }
    let parsed = parse_endpoint_url(&endpoint.url)?;
    let (body, header_str) = match proto {
        ApiProtocol::WindowsOffline => unreachable!(),
        ApiProtocol::Gemini => {
            let body = build_gemini_request_body(wav);
            let mut h = String::from(
                "Accept: application/json\r\nContent-Type: application/json; charset=utf-8\r\n",
            );
            if !api_key.trim().is_empty() {
                h.push_str(&format!("x-goog-api-key: {}\r\n", api_key.trim()));
            }
            (body, h)
        }
        ApiProtocol::ChatCompletionsAudio => {
            let body = build_chat_audio_request_body(model, wav);
            let mut h = String::from(
                "Accept: application/json\r\nContent-Type: application/json; charset=utf-8\r\n",
            );
            if !api_key.trim().is_empty() {
                h.push_str(&format!("Authorization: Bearer {}\r\n", api_key.trim()));
            }
            (body, h)
        }
        ApiProtocol::OpenAiMultipart | ApiProtocol::DeepSeekAsr => {
            let boundary = format!("----PlayerLandVoice{:08x}", std::process::id());
            let body = build_multipart_body(&boundary, proto, model, language, wav);
            let mut h = format!(
                "Accept: application/json\r\nContent-Type: multipart/form-data; boundary={boundary}\r\n"
            );
            if !api_key.trim().is_empty() {
                h.push_str(&format!("Authorization: Bearer {}\r\n", api_key.trim()));
            }
            (body, h)
        }
    };

    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let agent = wide("PlayerLand-Voice/0.1");
    let host = wide(&parsed.host);
    let verb = wide("POST");
    let object = wide(&parsed.path);
    let headers = wide(&header_str);

    const WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY: u32 = 4;
    const WINHTTP_FLAG_SECURE: u32 = 0x0080_0000;
    const WINHTTP_QUERY_STATUS_CODE: u32 = 19;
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
            return Err("无法初始化系统网络会话".into());
        }
        let _s = HandleGuard(session);
        WinHttpSetTimeouts(session, 5_000, 10_000, 20_000, 30_000);

        let connect = WinHttpConnect(session, host.as_ptr(), parsed.port, 0);
        if connect.is_null() {
            return Err("无法连接到语音听写 API 服务器".into());
        }
        let _c = HandleGuard(connect);

        let req_flags = if parsed.https { WINHTTP_FLAG_SECURE } else { 0 };
        let request = WinHttpOpenRequest(
            connect,
            verb.as_ptr(),
            object.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            req_flags,
        );
        if request.is_null() {
            return Err("无法创建听写请求".into());
        }
        let _r = HandleGuard(request);

        let total_len = u32::try_from(body.len()).map_err(|_| "录音体积超出限制".to_owned())?;
        if WinHttpSendRequest(
            request,
            headers.as_ptr(),
            u32::MAX,
            std::ptr::null(),
            0,
            total_len,
            0,
        ) == 0
        {
            return Err("发送语音请求失败，请检查网络或 API 地址".into());
        }

        let mut offset = 0usize;
        while offset < body.len() {
            let chunk_len = (body.len() - offset).min(64 * 1024) as u32;
            let mut written: u32 = 0;
            if WinHttpWriteData(request, body.as_ptr().add(offset), chunk_len, &mut written) == 0
                || written == 0
            {
                return Err("上传语音数据中断，请重试".into());
            }
            offset += written as usize;
        }

        if WinHttpReceiveResponse(request, std::ptr::null_mut()) == 0 {
            return Err("听写服务器未响应或超时".into());
        }

        let mut status: u32 = 0;
        let mut status_len = std::mem::size_of::<u32>() as u32;
        if WinHttpQueryHeaders(
            request,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            (&mut status as *mut u32).cast(),
            &mut status_len,
            std::ptr::null_mut(),
        ) == 0
        {
            return Err("无法读取听写响应状态".into());
        }

        let mut resp = Vec::new();
        loop {
            let mut avail: u32 = 0;
            if WinHttpQueryDataAvailable(request, &mut avail) == 0 {
                return Err("读取听写响应失败".into());
            }
            if avail == 0 {
                break;
            }
            if resp.len() + avail as usize > 512 * 1024 {
                return Err("听写响应过大，请检查接口地址".into());
            }
            let mut chunk = vec![0u8; avail as usize];
            let mut read: u32 = 0;
            if WinHttpReadData(request, chunk.as_mut_ptr(), avail, &mut read) == 0 || read == 0 {
                return Err("听写响应传输中断".into());
            }
            resp.extend_from_slice(&chunk[..read as usize]);
        }

        parse_response(proto, status, &String::from_utf8_lossy(&resp))
    }
}

fn parse_response(proto: ApiProtocol, status: u32, response: &str) -> Result<String, String> {
    if !(200..300).contains(&status) {
        let reason = match status {
            400 | 422 => "请检查听写模型、音频格式和接口参数",
            401 => "API Key 无效或未授权，请检查密钥",
            402 => "账户余额不足，请切换到 Windows 离线听写或补充余额",
            403 => "当前账户无权使用此听写接口",
            404 => "未找到听写接口或模型，请检查地址和模型名称",
            429 => "请求过于频繁或额度已用完，请稍后重试",
            500..=599 => "听写服务暂时不可用，请稍后重试",
            _ => "听写请求失败，请检查接口配置",
        };
        return Err(format!("{reason}（HTTP {status}）"));
    }
    let json = response.trim();
    let invalid = "响应格式错误，请确认填写的是听写 API 地址而非网页";
    if !json.starts_with('{')
        || !json.ends_with('}')
        || json
            .split_once("\"error\"")
            .and_then(|(_, rest)| rest.trim_start().strip_prefix(':'))
            .is_some_and(|value| !value.trim_start().starts_with("null"))
    {
        return Err(invalid.into());
    }
    let text = match proto {
        ApiProtocol::ChatCompletionsAudio if json.contains("\"choices\"") => {
            extract_json_string_field(json, "content")
                .or_else(|| extract_json_string_field(json, "text"))
        }
        ApiProtocol::Gemini if json.contains("\"candidates\"") => {
            extract_json_string_field(json, "text")
        }
        ApiProtocol::DeepSeekAsr | ApiProtocol::OpenAiMultipart => {
            extract_json_string_field(json, "text")
        }
        _ => None,
    };
    let text = text.ok_or(invalid)?;
    Ok(text
        .trim()
        .trim_matches(['"', '“', '”', '\''])
        .trim()
        .to_owned())
}

#[cfg(not(windows))]
fn transcribe_wav(
    _endpoint: &Endpoint,
    _api_key: &str,
    _model: &str,
    _language: Option<&str>,
    _wav: &[u8],
) -> Result<String, String> {
    Err("当前系统暂不支持内置听写网络请求".into())
}

/// Minimal, zero-dependency JSON string field extractor supporting full UTF-8,
/// standard escapes, and `\uXXXX` + UTF-16 surrogate pairs.
fn extract_json_string_field(json: &str, field: &str) -> Option<String> {
    let bytes = json.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            let (key, next) = parse_json_string(json, i)?;
            i = next;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < bytes.len() && bytes[i] == b':' {
                i += 1;
                while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                if key == field && i < bytes.len() && bytes[i] == b'"' {
                    let (val, _) = parse_json_string(json, i)?;
                    return Some(val);
                }
            }
        } else {
            i += 1;
        }
    }
    None
}

fn parse_json_string(src: &str, start: usize) -> Option<(String, usize)> {
    let bytes = src.as_bytes();
    if bytes.get(start).copied() != Some(b'"') {
        return None;
    }
    let mut out = String::new();
    let mut i = start + 1;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' {
            return Some((out, i + 1));
        }
        if b == b'\\' {
            i += 1;
            let esc = *bytes.get(i)?;
            match esc {
                b'"' => out.push('"'),
                b'\\' => out.push('\\'),
                b'/' => out.push('/'),
                b'b' => out.push('\u{0008}'),
                b'f' => out.push('\u{000C}'),
                b'n' => out.push('\n'),
                b'r' => out.push('\r'),
                b't' => out.push('\t'),
                b'u' => {
                    let hex = src.get(i + 1..i + 5)?;
                    let unit = u16::from_str_radix(hex, 16).ok()?;
                    i += 4;
                    if (0xD800..=0xDBFF).contains(&unit) {
                        // Surrogate pair
                        if src.get(i + 1..i + 3) == Some("\\u") {
                            let low_hex = src.get(i + 3..i + 7)?;
                            let low = u16::from_str_radix(low_hex, 16).ok()?;
                            if (0xDC00..=0xDFFF).contains(&low) {
                                let cp = 0x10000
                                    + (((unit as u32 - 0xD800) << 10) | (low as u32 - 0xDC00));
                                if let Some(ch) = char::from_u32(cp) {
                                    out.push(ch);
                                }
                                i += 6;
                            }
                        }
                    } else if let Some(ch) = char::from_u32(unit as u32) {
                        out.push(ch);
                    }
                }
                _ => out.push(esc as char),
            }
            i += 1;
        } else {
            let ch = src[i..].chars().next()?;
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deepseek_upload_contains_only_the_wav_and_accepts_empty_silence() {
        let wav = encode_wav(&[1, 2, 3, 4]);
        let proto = ApiProtocol::DeepSeekAsr;
        let body = build_multipart_body("BOUND", proto, "deepseek-flash", Some("zh"), &wav);
        let text = String::from_utf8_lossy(&body);
        assert_eq!(text.matches("Content-Disposition:").count(), 1);
        assert!(text.contains("name=\"file\"; filename=\"voice.wav\""));
        assert!(body.windows(wav.len()).any(|b| b == wav));
        assert_eq!(
            parse_response(proto, 200, r#"{"text":"","duration_ms":500}"#).unwrap(),
            ""
        );
        assert_eq!(
            parse_response(proto, 200, r#"{"text":"搜索海边日落"}"#).unwrap(),
            "搜索海边日落"
        );
    }

    #[test]
    fn wrong_route_and_billing_failures_are_not_reported_as_success() {
        let proto = ApiProtocol::DeepSeekAsr;
        for invalid in [
            "<html>200 OK</html>",
            "{}",
            r#"{"error": {"text":"bad token"}}"#,
        ] {
            assert!(parse_response(proto, 200, invalid).is_err());
        }
        for (status, reason) in [(401, "API Key"), (402, "余额不足"), (404, "接口")] {
            let err =
                parse_response(proto, status, r#"{"error":{"message":"sk-test"}}"#).unwrap_err();
            assert!(err.contains(reason) && !err.contains("sk-test"));
            assert!(is_fatal_api_error(&err));
        }
    }

    #[test]
    fn wav_header_is_valid_16khz_mono() {
        let pcm = [0u8; 320];
        let wav = encode_wav(&pcm);
        assert_eq!(wav.len(), 44 + 320);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(u16::from_le_bytes([wav[22], wav[23]]), 1);
        assert_eq!(
            u32::from_le_bytes([wav[24], wav[25], wav[26], wav[27]]),
            16_000
        );
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(
            u32::from_le_bytes([wav[40], wav[41], wav[42], wav[43]]),
            320
        );
    }

    #[test]
    fn url_parser_handles_https_http_and_ports() {
        assert_eq!(
            parse_endpoint_url("https://api.openai.com/v1/audio/transcriptions").unwrap(),
            ParsedUrl {
                https: true,
                host: "api.openai.com".into(),
                port: 443,
                path: "/v1/audio/transcriptions".into(),
            }
        );
        assert_eq!(
            parse_endpoint_url("http://127.0.0.1:8000/v1/audio/transcriptions").unwrap(),
            ParsedUrl {
                https: false,
                host: "127.0.0.1".into(),
                port: 8000,
                path: "/v1/audio/transcriptions".into(),
            }
        );
        assert!(parse_endpoint_url("ftp://example.com/test").is_err());
    }

    #[test]
    fn multipart_body_contains_fields_and_wav() {
        let wav = encode_wav(&[1, 2, 3, 4]);
        let body = build_multipart_body(
            "BOUND",
            ApiProtocol::OpenAiMultipart,
            "whisper-1",
            Some("zh"),
            &wav,
        );
        let text = String::from_utf8_lossy(&body);
        assert!(text.contains("name=\"model\"\r\n\r\nwhisper-1"));
        assert!(text.contains("name=\"response_format\"\r\n\r\njson"));
        assert!(text.contains("name=\"language\"\r\n\r\nzh"));
        assert!(text.contains("filename=\"voice.wav\""));
        assert!(text.ends_with("--BOUND--\r\n"));
    }

    #[test]
    fn json_extract_text_handles_utf8_and_unicode_escapes() {
        let raw = r#"{"text":"播放林俊杰的\u6c5f\u5357"}"#;
        assert_eq!(
            extract_json_string_field(raw, "text").as_deref(),
            Some("播放林俊杰的江南")
        );
        let err = r#"{"error":{"message":"Invalid API key","type":"auth"}}"#;
        assert_eq!(
            extract_json_string_field(err, "message").as_deref(),
            Some("Invalid API key")
        );
    }

    #[test]
    fn base64_and_gemini_request_and_response_work() {
        assert_eq!(encode_base64(b""), "");
        assert_eq!(encode_base64(b"f"), "Zg==");
        assert_eq!(encode_base64(b"fo"), "Zm8=");
        assert_eq!(encode_base64(b"foo"), "Zm9v");
        assert_eq!(encode_base64(b"foobar"), "Zm9vYmFy");

        let protocol = |url, key| endpoint::resolve(url, "test", key).unwrap().protocol;
        assert_eq!(
            protocol(
                "https://generativelanguage.googleapis.com/v1beta/models",
                "AIzaSy-test"
            ),
            ApiProtocol::Gemini
        );
        assert_eq!(
            protocol("https://openrouter.ai/api/v1/chat/completions", "sk-or-123"),
            ApiProtocol::ChatCompletionsAudio
        );
        assert_eq!(
            protocol(
                "https://open.bigmodel.cn/api/paas/v4/audio/transcriptions",
                "key"
            ),
            ApiProtocol::OpenAiMultipart
        );
        let chat_body = String::from_utf8(build_chat_audio_request_body(
            "gpt-4o-audio-preview",
            b"RIFF",
        ))
        .unwrap();
        assert!(chat_body.contains(r#""type":"input_audio""#));
        assert!(chat_body.contains(r#""data":"UklGRg==""#));
        let resolve_gemini_url = |url, model, key| endpoint::resolve(url, model, key).unwrap().url;
        assert_eq!(
            resolve_gemini_url(
                "https://generativelanguage.googleapis.com/v1beta/models",
                "gemini-2.5-flash",
                "AIzaSy-test"
            ),
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent"
        );
        assert_eq!(
            resolve_gemini_url(
                "https://generativelanguage.googleapis.com/v1beta/models",
                "gemini-2.5-flash",
                "AQ.Ab8RN-vertex-express"
            ),
            "https://aiplatform.googleapis.com/v1/publishers/google/models/gemini-2.5-flash:generateContent"
        );
        assert_eq!(
            resolve_gemini_url(
                "https://generativelanguage.googleapis.com",
                "models/gemini-2.5-flash",
                "AIzaSy-test"
            ),
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent"
        );

        let body = build_gemini_request_body(b"RIFF");
        let body_str = String::from_utf8(body).unwrap();
        assert!(body_str.contains(r#""role":"user""#));
        assert!(body_str.contains(r#""mimeType":"audio/wav""#));
        assert!(body_str.contains(r#""data":"UklGRg==""#));

        let gemini_resp =
            r#"{"candidates":[{"content":{"parts":[{"text":"林俊杰 江南\n"}],"role":"model"}}]}"#;
        assert_eq!(
            extract_json_string_field(gemini_resp, "text").as_deref(),
            Some("林俊杰 江南\n")
        );

        // Streaming trigger heuristics: ignore silence, trigger promptly on brief pause or continuous speech.
        assert!(!should_trigger_stream_pass(0, 0, 0, 500, 1500));
        assert!(should_trigger_stream_pass(16_000, 16_000, 0, 350, 400));
        assert!(should_trigger_stream_pass(32_000, 32_000, 16_000, 50, 950));
        assert!(!should_trigger_stream_pass(
            16_000, 16_000, 16_000, 500, 1500
        ));
        assert!(is_fatal_api_error("API Key 无效或未授权（HTTP 401）"));
        assert!(!is_fatal_api_error("听写服务器未响应或超时"));

        // Adaptive speech meter & VAD auto-end checks.
        let mut meter = SpeechMeter::default();
        let quiet = [0u8; 800];
        let (qlvl, qspeech, _) = meter.analyze(&quiet);
        assert!(qlvl < 0.01 && !qspeech);
        let mut spoken = Vec::with_capacity(800);
        for i in 0..400 {
            let sample = ((i as f32 * 0.28).sin() * 4800.0) as i16;
            spoken.extend_from_slice(&sample.to_le_bytes());
        }
        let (slvl, sspeech, _) = meter.analyze(&spoken);
        assert!(
            slvl > 0.5 && sspeech,
            "normal speech must trigger strong level & VAD"
        );

        assert_eq!(check_vad_auto_end(0, 3_000, 0), None);
        assert_eq!(check_vad_auto_end(0, 5_100, 0), Some(CMD_IDLE_TIMEOUT));
        assert_eq!(check_vad_auto_end(MIN_VOICED_BYTES, 3_000, 2_000), None);
        assert_eq!(
            check_vad_auto_end(MIN_VOICED_BYTES, 4_000, 2_000),
            Some(CMD_STOP)
        );

        let fake_devs: Vec<(u32, String)> = vec![
            (0, "麦克风 (PicoStreamingMicrophone)".to_string()),
            (1, "麦克风阵列 (2- Realtek(R) Audio)".to_string()),
        ];
        assert!(is_likely_virtual_mic(&fake_devs[0].1));
        assert!(!is_likely_virtual_mic(&fake_devs[1].1));
        assert_eq!(resolve_device_id(Some("Realtek"), &fake_devs), 1);
        assert_eq!(resolve_device_id(None, &fake_devs), 1);

        let test_wav = encode_wav(&silent_test_pcm());
        assert_eq!(&test_wav[0..4], b"RIFF");
        assert!(test_wav.len() > 10_000 && test_wav.len() < 16_000);
    }
}
