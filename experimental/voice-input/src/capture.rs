//! WinMM capture shared by in-process dictation and the optional API client.
use std::sync::{Arc, Mutex, atomic::{AtomicU8, Ordering}};
use std::time::Instant;

pub const SAMPLE_RATE: u32 = 16_000;
pub const CHANNELS: u16 = 1;
pub const BITS_PER_SAMPLE: u16 = 16;
pub const BYTES_PER_SEC: usize = SAMPLE_RATE as usize * 2;
const MAX_RECORD_SECS: usize = 60;
pub const MAX_PCM_BYTES: usize = BYTES_PER_SEC * MAX_RECORD_SECS;
pub const MIN_PCM_BYTES: usize = BYTES_PER_SEC * 15 / 100; // 0.15s minimum

/// Voice activity detection threshold on the noise-floor-adapted speech level (`0.0..=1.0`).
const SPEECH_GATE: f32 = 0.065;
/// Auto-stop after speaking when trailing silence lasts this long (milliseconds).
const TRAILING_SILENCE_STOP_MS: u64 = 1_650;
/// Faster auto-stop once local SAPI has already finalized a complete recognition phrase.
const TRAILING_SILENCE_CONFIRMED_MS: u64 = 1_150;
/// Auto-exit cleanly when user starts dictation but never speaks for this long (milliseconds).
const INITIAL_NO_SPEECH_TIMEOUT_MS: u64 = 5_000;
/// Minimum voiced audio required before trailing silence counts as a finished utterance (~0.20s).
pub const MIN_VOICED_BYTES: usize = BYTES_PER_SEC * 20 / 100;

pub const CMD_RUNNING: u8 = 0;
pub const CMD_STOP: u8 = 1;
pub const CMD_CANCEL: u8 = 2;
pub const CMD_IDLE_TIMEOUT: u8 = 3;

/// Adaptive ambient noise-floor vocal meter (40Hz) so constant fan/AC noise stays calm while
/// even soft laptop-array human speech triggers crisp visual response and reliable VAD.
pub struct SpeechMeter {
    noise_floor: f32,
    primed: bool,
}

impl Default for SpeechMeter {
    fn default() -> Self {
        Self {
            noise_floor: 0.003,
            primed: false,
        }
    }
}

impl SpeechMeter {
    pub fn analyze(&mut self, chunk: &[u8]) -> (f32, bool, f32) {
        let (rms, peak) = pcm_rms_and_peak(chunk);
        if !self.primed {
            self.noise_floor = rms.clamp(0.0005, 0.020);
            self.primed = true;
        } else if rms < self.noise_floor * 1.45 {
            self.noise_floor = (self.noise_floor * 0.92 + rms * 0.08).clamp(0.0005, 0.030);
        } else {
            self.noise_floor = (self.noise_floor * 0.997 + rms * 0.003).clamp(0.0005, 0.030);
        }

        let net_rms = (rms - self.noise_floor * 1.12).max(0.0);
        let net_peak = (peak - self.noise_floor * 2.2).max(0.0);
        let raw_energy = net_rms * 16.0 + net_peak * 3.0;
        let level = raw_energy.powf(0.56).clamp(0.0, 1.0);
        let is_speech = level >= SPEECH_GATE && net_rms >= 0.0018;
        (level, is_speech, peak)
    }
}

pub fn check_vad_auto_end(speech_bytes: usize, elapsed_ms: u64, last_speech_ms: u64) -> Option<u8> {
    check_vad_auto_end_with_confirmed(speech_bytes, elapsed_ms, last_speech_ms, 0)
}

pub fn check_vad_auto_end_with_confirmed(
    speech_bytes: usize,
    elapsed_ms: u64,
    last_speech_ms: u64,
    confirmed_ms: u64,
) -> Option<u8> {
    if speech_bytes >= MIN_VOICED_BYTES {
        let silence_ms = elapsed_ms.saturating_sub(last_speech_ms);
        let threshold = if confirmed_ms > 0 && confirmed_ms + 400 >= last_speech_ms {
            TRAILING_SILENCE_CONFIRMED_MS
        } else {
            TRAILING_SILENCE_STOP_MS
        };
        if silence_ms >= threshold {
            return Some(CMD_STOP);
        }
    } else if elapsed_ms >= INITIAL_NO_SPEECH_TIMEOUT_MS {
        return Some(CMD_IDLE_TIMEOUT);
    }
    None
}

#[derive(Default)]
pub struct SharedAudio {
    pub offline: Option<std::sync::mpsc::Sender<Vec<u8>>>,
    pub pcm: Vec<u8>,
    pub speech_bytes: usize,
    pub last_speech_offset: usize,
    pub last_speech_ms: u64,
}

impl SharedAudio {
    pub fn push_pcm(&mut self, chunk: &[u8]) {
        if let Some(tx) = &self.offline {
            // A disconnected receiver reports the engine error through the join handle.
            let _ = tx.send(chunk.to_vec());
        } else {
            self.pcm.extend_from_slice(chunk);
        }
    }
}

pub fn pcm_rms_and_peak(chunk: &[u8]) -> (f32, f32) {
    if chunk.len() < 2 {
        return (0.0, 0.0);
    }
    let mut sum_sq = 0.0_f64;
    let mut peak = 0.0_f32;
    let mut count = 0usize;
    for pair in chunk.chunks_exact(2) {
        let s = i16::from_le_bytes([pair[0], pair[1]]) as f32 / 32768.0;
        let a = s.abs();
        if a > peak {
            peak = a;
        }
        sum_sq += f64::from(s) * f64::from(s);
        count += 1;
    }
    if count == 0 {
        return (0.0, 0.0);
    }
    ((sum_sq / count as f64).sqrt() as f32, peak)
}

pub fn is_likely_virtual_mic(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("pico")
        || lower.contains("virtual")
        || lower.contains("vb-audio")
        || lower.contains("cable output")
        || lower.contains("voicemeeter")
        || lower.contains("steam streaming")
        || lower.contains("oculus")
        || lower.contains("stereo mix")
        || name.contains("立体声混音")
}

#[cfg(windows)]
pub fn list_microphones() -> Vec<(u32, String)> {
    #[repr(C)]
    struct WaveInCapsW {
        mid: u16,
        pid: u16,
        driver_version: u32,
        pname: [u16; 32],
        formats: u32,
        channels: u16,
        reserved1: u16,
    }

    #[link(name = "winmm")]
    unsafe extern "system" {
        fn waveInGetNumDevs() -> u32;
        fn waveInGetDevCapsW(device_id: usize, pwic: *mut WaveInCapsW, cbwic: u32) -> u32;
    }

    let mut out = Vec::new();
    unsafe {
        let count = waveInGetNumDevs();
        let sz = std::mem::size_of::<WaveInCapsW>() as u32;
        for i in 0..count {
            let mut caps: WaveInCapsW = std::mem::zeroed();
            if waveInGetDevCapsW(i as usize, &mut caps, sz) == 0 {
                let end = caps.pname.iter().position(|&c| c == 0).unwrap_or(32);
                let name = String::from_utf16_lossy(&caps.pname[..end])
                    .trim()
                    .to_owned();
                if !name.is_empty() {
                    out.push((i, name));
                }
            }
        }
    }
    out
}

#[cfg(not(windows))]
pub fn list_microphones() -> Vec<(u32, String)> {
    Vec::new()
}

pub fn resolve_device_id(requested: Option<&str>, devices: &[(u32, String)]) -> u32 {
    const WAVE_MAPPER: u32 = u32::MAX;
    let Some(req) = requested.map(str::trim).filter(|s| !s.is_empty()) else {
        // On Windows WinMM, device 0 is the system default recording endpoint (WAVE_MAPPER).
        // If a VR streaming driver or virtual audio cable hijacked device 0 (e.g. Pico Streaming),
        // prefer the first real physical microphone immediately to avoid dead-silence capture.
        if let Some((_, first_name)) = devices.first()
            && is_likely_virtual_mic(first_name)
            && let Some((phys_id, _)) = devices.iter().find(|(_, n)| !is_likely_virtual_mic(n))
        {
            return *phys_id;
        }
        return WAVE_MAPPER;
    };
    if let Ok(idx) = req.parse::<u32>()
        && devices.iter().any(|(id, _)| *id == idx)
    {
        return idx;
    }
    if let Some((id, _)) = devices
        .iter()
        .find(|(_, name)| name.eq_ignore_ascii_case(req))
    {
        return *id;
    }
    let lower = req.to_ascii_lowercase();
    if let Some((id, _)) = devices
        .iter()
        .find(|(_, name)| name.to_ascii_lowercase().contains(&lower))
    {
        return *id;
    }
    WAVE_MAPPER
}

#[cfg(windows)]
pub fn record_microphone(
    cmd: &Arc<AtomicU8>,
    shared: &Arc<Mutex<SharedAudio>>,
    started: Instant,
    requested_device: Option<&str>,
    on_level: impl Fn(f32),
) -> Result<(), String> {
    record_microphone_with_confirmed(cmd, shared, started, requested_device, None, on_level)
}

#[cfg(windows)]
pub fn record_microphone_with_confirmed(
    cmd: &Arc<AtomicU8>,
    shared: &Arc<Mutex<SharedAudio>>,
    started: Instant,
    requested_device: Option<&str>,
    confirmed_ms: Option<&std::sync::atomic::AtomicU64>,
    on_level: impl Fn(f32),
) -> Result<(), String> {
    use std::ffi::c_void;

    type HWaveIn = *mut c_void;
    type Handle = *mut c_void;

    #[repr(C)]
    struct WaveFormatEx {
        format_tag: u16,
        channels: u16,
        samples_per_sec: u32,
        avg_bytes_per_sec: u32,
        block_align: u16,
        bits_per_sample: u16,
        cb_size: u16,
    }

    #[repr(C)]
    struct WaveHdr {
        data: *mut u8,
        buffer_length: u32,
        bytes_recorded: u32,
        user: usize,
        flags: u32,
        loops: u32,
        next: *mut WaveHdr,
        reserved: usize,
    }

    #[link(name = "winmm")]
    unsafe extern "system" {
        fn waveInGetNumDevs() -> u32;
        fn waveInOpen(
            phwi: *mut HWaveIn,
            device_id: u32,
            pwfx: *const WaveFormatEx,
            callback: usize,
            instance: usize,
            fdw_open: u32,
        ) -> u32;
        fn waveInPrepareHeader(hwi: HWaveIn, pwh: *mut WaveHdr, cbwh: u32) -> u32;
        fn waveInUnprepareHeader(hwi: HWaveIn, pwh: *mut WaveHdr, cbwh: u32) -> u32;
        fn waveInAddBuffer(hwi: HWaveIn, pwh: *mut WaveHdr, cbwh: u32) -> u32;
        fn waveInStart(hwi: HWaveIn) -> u32;
        fn waveInReset(hwi: HWaveIn) -> u32;
        fn waveInClose(hwi: HWaveIn) -> u32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateEventW(
            attrs: *mut c_void,
            manual_reset: i32,
            initial_state: i32,
            name: *const u16,
        ) -> Handle;
        fn WaitForSingleObject(handle: Handle, millis: u32) -> u32;
        fn CloseHandle(handle: Handle) -> i32;
    }

    const WAVE_FORMAT_PCM: u16 = 1;
    const CALLBACK_EVENT: u32 = 0x0005_0000;
    const WHDR_DONE: u32 = 0x0000_0001;
    const MMSYSERR_NOERROR: u32 = 0;

    const BUF_COUNT: usize = 8;
    const CHUNK_BYTES: usize = (SAMPLE_RATE as usize * 2) / 40; // 25ms per buffer (40Hz live meter)

    let devices = list_microphones();
    let initial_id = resolve_device_id(requested_device, &devices);
    // Only fail over to other real physical microphones (never back into a known-virtual
    // VR/cable driver like Pico Streaming when a physical mic is waking up from D3 sleep).
    let fallback_ids: Vec<u32> = if requested_device.is_none() {
        devices
            .iter()
            .filter(|(id, name)| *id != initial_id && !is_likely_virtual_mic(name))
            .map(|(id, _)| *id)
            .collect()
    } else {
        Vec::new()
    };

    unsafe {
        if waveInGetNumDevs() == 0 {
            return Err("未检测到可用麦克风设备".into());
        }

        let event = CreateEventW(std::ptr::null_mut(), 0, 0, std::ptr::null());
        if event.is_null() {
            return Err("无法初始化音频事件句柄".into());
        }

        let fmt = WaveFormatEx {
            format_tag: WAVE_FORMAT_PCM,
            channels: CHANNELS,
            samples_per_sec: SAMPLE_RATE,
            avg_bytes_per_sec: SAMPLE_RATE * u32::from(CHANNELS) * u32::from(BITS_PER_SAMPLE / 8),
            block_align: CHANNELS * (BITS_PER_SAMPLE / 8),
            bits_per_sample: BITS_PER_SAMPLE,
            cb_size: 0,
        };

        let open_capture =
            |dev_id: u32| -> Result<(HWaveIn, Vec<Box<[u8]>>, Vec<Box<WaveHdr>>), String> {
                let mut hwi: HWaveIn = std::ptr::null_mut();
                let rc = waveInOpen(&mut hwi, dev_id, &fmt, event as usize, 0, CALLBACK_EVENT);
                if rc != MMSYSERR_NOERROR || hwi.is_null() {
                    return Err(format!("无法打开麦克风设备（错误码 {rc}）"));
                }
                let mut buffers: Vec<Box<[u8]>> = (0..BUF_COUNT)
                    .map(|_| vec![0u8; CHUNK_BYTES].into_boxed_slice())
                    .collect();
                let mut headers: Vec<Box<WaveHdr>> = buffers
                    .iter_mut()
                    .map(|buf| {
                        Box::new(WaveHdr {
                            data: buf.as_mut_ptr(),
                            buffer_length: CHUNK_BYTES as u32,
                            bytes_recorded: 0,
                            user: 0,
                            flags: 0,
                            loops: 0,
                            next: std::ptr::null_mut(),
                            reserved: 0,
                        })
                    })
                    .collect();
                let hdr_size = std::mem::size_of::<WaveHdr>() as u32;
                for hdr in &mut headers {
                    if waveInPrepareHeader(hwi, hdr.as_mut(), hdr_size) != MMSYSERR_NOERROR
                        || waveInAddBuffer(hwi, hdr.as_mut(), hdr_size) != MMSYSERR_NOERROR
                    {
                        waveInReset(hwi);
                        for h in &mut headers {
                            let _ = waveInUnprepareHeader(hwi, h.as_mut(), hdr_size);
                        }
                        waveInClose(hwi);
                        return Err("麦克风录音缓冲区初始化失败".into());
                    }
                }
                if waveInStart(hwi) != MMSYSERR_NOERROR {
                    waveInReset(hwi);
                    for h in &mut headers {
                        let _ = waveInUnprepareHeader(hwi, h.as_mut(), hdr_size);
                    }
                    waveInClose(hwi);
                    return Err("无法启动麦克风录音".into());
                }
                Ok((hwi, buffers, headers))
            };

        let close_capture = |hwi: HWaveIn, headers: &mut [Box<WaveHdr>]| {
            let hdr_size = std::mem::size_of::<WaveHdr>() as u32;
            let _ = waveInReset(hwi);
            for h in headers.iter_mut() {
                let _ = waveInUnprepareHeader(hwi, h.as_mut(), hdr_size);
            }
            let _ = waveInClose(hwi);
        };

        let (mut hwi, mut buffers, mut headers) = match open_capture(initial_id) {
            Ok(v) => v,
            Err(first_err) => {
                if let Some(&fb) = fallback_ids.first()
                    && let Ok(v) = open_capture(fb)
                {
                    v
                } else {
                    CloseHandle(event);
                    return Err(first_err);
                }
            }
        };

        on_level(0.0);

        let hdr_size = std::mem::size_of::<WaveHdr>() as u32;
        let mut meter = SpeechMeter::default();
        let mut total_bytes = 0usize;
        let mut speech_bytes_local = 0usize;
        let mut last_speech_ms_local = 0u64;
        let mut fallback_cursor = 0usize;
        let mut zero_chunks = 0usize;
        let mut saw_nonzero = false;

        while cmd.load(Ordering::SeqCst) == CMD_RUNNING && total_bytes < MAX_PCM_BYTES {
            WaitForSingleObject(event, 20);
            let elapsed_ms = started.elapsed().as_millis() as u64;
            for i in 0..BUF_COUNT {
                let done = (headers[i].flags & WHDR_DONE) != 0;
                if !done {
                    continue;
                }
                let n = (headers[i].bytes_recorded as usize).min(CHUNK_BYTES);
                if n > 0 {
                    let slice = &buffers[i][..n];
                    let (level, is_speech, raw_peak) = meter.analyze(slice);
                    if raw_peak > 0.0001 {
                        saw_nonzero = true;
                        zero_chunks = 0;
                    } else if !saw_nonzero {
                        zero_chunks += 1;
                    }
                    on_level(level);
                    let remain = MAX_PCM_BYTES.saturating_sub(total_bytes);
                    let take = n.min(remain);
                    if take > 0 {
                        total_bytes += take;
                        if is_speech {
                            speech_bytes_local += take;
                            last_speech_ms_local = elapsed_ms;
                        }
                        if let Ok(mut g) = shared.lock() {
                            g.push_pcm(&slice[..take]);
                            if is_speech {
                                g.speech_bytes += take;
                                g.last_speech_offset = g.pcm.len();
                                g.last_speech_ms = elapsed_ms;
                            }
                        }
                    }
                }
                if cmd.load(Ordering::SeqCst) == CMD_RUNNING && total_bytes < MAX_PCM_BYTES {
                    headers[i].bytes_recorded = 0;
                    headers[i].flags &= !WHDR_DONE;
                    let _ = waveInAddBuffer(hwi, headers[i].as_mut(), hdr_size);
                }
            }

            // Smart failover: if the auto-selected microphone outputs 48 consecutive all-zero
            // 25ms chunks (1.2s, well past Realtek/HDA D3 codec power-up warmup), seamlessly
            // switch to the next physical microphone if another one exists.
            if !saw_nonzero
                && zero_chunks >= 48
                && requested_device.is_none()
                && fallback_cursor < fallback_ids.len()
            {
                let next_dev = fallback_ids[fallback_cursor];
                fallback_cursor += 1;
                zero_chunks = 0;
                close_capture(hwi, &mut headers);
                if let Ok(mut g) = shared.lock() {
                    g.pcm.clear();
                    g.speech_bytes = 0;
                    g.last_speech_offset = 0;
                }
                total_bytes = 0;
                meter = SpeechMeter::default();
                match open_capture(next_dev) {
                    Ok(v) => {
                        hwi = v.0;
                        buffers = v.1;
                        headers = v.2;
                        continue;
                    }
                    Err(_) => {
                        CloseHandle(event);
                        return Err("默认麦克风无输入信号，且无法切换至备用物理麦克风".into());
                    }
                }
            }

            if cmd.load(Ordering::SeqCst) == CMD_RUNNING
                && let Some(auto_cmd) = check_vad_auto_end_with_confirmed(
                    speech_bytes_local,
                    elapsed_ms,
                    last_speech_ms_local,
                    confirmed_ms.map_or(0, |a| a.load(Ordering::Acquire)),
                )
            {
                let _ =
                    cmd.compare_exchange(CMD_RUNNING, auto_cmd, Ordering::SeqCst, Ordering::SeqCst);
                break;
            }
        }

        // Stop capture cleanly and drain any final partially-filled buffers.
        let _ = waveInReset(hwi);
        let cur_cmd = cmd.load(Ordering::SeqCst);
        for i in 0..BUF_COUNT {
            if (headers[i].flags & WHDR_DONE) != 0 {
                let n = (headers[i].bytes_recorded as usize).min(CHUNK_BYTES);
                if n > 0 && cur_cmd != CMD_CANCEL && cur_cmd != CMD_IDLE_TIMEOUT {
                    let remain = MAX_PCM_BYTES.saturating_sub(total_bytes);
                    let take = n.min(remain);
                    if take > 0 {
                        total_bytes += take;
                        let slice = &buffers[i][..take];
                        let (_, is_speech, _) = meter.analyze(slice);
                        if let Ok(mut g) = shared.lock() {
                            g.push_pcm(slice);
                            if is_speech {
                                g.speech_bytes += take;
                                g.last_speech_offset = g.pcm.len();
                                g.last_speech_ms = started.elapsed().as_millis() as u64;
                            }
                        }
                    }
                }
            }
            let _ = waveInUnprepareHeader(hwi, headers[i].as_mut(), hdr_size);
        }
        let _ = waveInClose(hwi);
        let _ = CloseHandle(event);

        Ok(())
    }
}

#[cfg(not(windows))]
pub fn record_microphone(
    _cmd: &Arc<AtomicU8>,
    _shared: &Arc<Mutex<SharedAudio>>,
    _started: Instant,
    _requested_device: Option<&str>,
    _on_level: impl Fn(f32),
) -> Result<(), String> {
    Err("当前系统暂不支持原生语音录音".into())
}

#[cfg(not(windows))]
pub fn record_microphone_with_confirmed(
    _cmd: &Arc<AtomicU8>,
    _shared: &Arc<Mutex<SharedAudio>>,
    _started: Instant,
    _requested_device: Option<&str>,
    _confirmed_ms: Option<&std::sync::atomic::AtomicU64>,
    _on_level: impl Fn(f32),
) -> Result<(), String> {
    Err("当前系统暂不支持原生语音录音".into())
}
