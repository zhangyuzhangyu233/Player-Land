//! Live behind-window Windows desktop backdrop capture for the floating Music Island.
//!
//! Uses Microsoft's Windows Magnification API (`Magnification.dll`, loaded dynamically at
//! runtime with zero extra crates) with `MagSetWindowFilterList(MW_FILTERMODE_EXCLUDE, ...)`
//! so the floating Music Island receives real, live desktop pixels directly behind it
//! (wallpaper, icons, browser windows, etc.) for true GPU Snell refraction + chromatic
//! dispersion + adaptive luminance WITHOUT setting `WDA_EXCLUDEFROMCAPTURE` (keeping the
//! Music Island 100% visible to user screenshots, Snipaste, Win+Shift+S, and OBS).
//!
//! Design invariants:
//! - Zero idle CPU/GPU usage: the capture thread parks completely on a `Condvar` when the
//!   Music Island is hidden or settled while paused.
//! - Zero hall-of-mirrors recursion: excludes the Music Island overlay HWND via
//!   `MagSetWindowFilterList` before every capture.
//! - Exact HiDPI physical pixel alignment via `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2`.
//! - Safe graceful degradation: on non-Windows platforms, headless unit tests, or if
//!   `Magnification.dll` is unavailable, `latest_frame()` cleanly returns `None` and the
//!   compositor falls back smoothly to its smoked Void-and-Glass crystal profile.

use std::sync::Arc;

#[derive(Clone)]
pub(crate) struct CapturedBackdrop {
    pub(crate) generation: u64,
    pub(crate) width: u32,
    pub(crate) height: u32,
    /// Tightly packed `width * height * 4` bytes in Windows sRGB BGRA8 order.
    pub(crate) bgra: Arc<Vec<u8>>,
}

#[cfg(target_os = "windows")]
mod win {
    use super::CapturedBackdrop;
    use std::cell::RefCell;
    use std::ffi::{OsStr, c_void};
    use std::os::windows::ffi::OsStrExt;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::{Arc, Condvar, Mutex, OnceLock};
    use std::time::{Duration, Instant};

    type BOOL = i32;
    type HWND = isize;
    type HMODULE = isize;
    type HANDLE = isize;
    type HRGN = isize;
    type LPARAM = isize;

    #[repr(C)]
    #[derive(Clone, Copy, Default, PartialEq, Eq)]
    struct RECT {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct GUID {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct MAGIMAGEHEADER {
        width: u32,
        height: u32,
        format: GUID,
        stride: u32,
        offset: u32,
        cb_size: usize,
    }

    type MagInitializeFn = unsafe extern "system" fn() -> BOOL;
    type MagUninitializeFn = unsafe extern "system" fn() -> BOOL;
    type MagSetWindowSourceFn = unsafe extern "system" fn(HWND, RECT) -> BOOL;
    type MagSetWindowFilterListFn =
        unsafe extern "system" fn(HWND, u32, i32, *mut HWND) -> BOOL;
    type MagImageScalingCallback = unsafe extern "system" fn(
        HWND,
        *mut c_void,
        MAGIMAGEHEADER,
        *mut c_void,
        MAGIMAGEHEADER,
        RECT,
        RECT,
        HRGN,
    ) -> BOOL;
    type MagSetImageScalingCallbackFn =
        unsafe extern "system" fn(HWND, Option<MagImageScalingCallback>) -> BOOL;

    type EnumWindowsProc = unsafe extern "system" fn(HWND, LPARAM) -> BOOL;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryW(lp_lib_file_name: *const u16) -> HMODULE;
        fn GetProcAddress(h_module: HMODULE, lp_proc_name: *const u8) -> *const c_void;
        fn GetCurrentProcessId() -> u32;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn CreateWindowExW(
            dw_ex_style: u32,
            lp_class_name: *const u16,
            lp_window_name: *const u16,
            dw_style: u32,
            x: i32,
            y: i32,
            n_width: i32,
            n_height: i32,
            h_wnd_parent: HWND,
            h_menu: HANDLE,
            h_instance: HMODULE,
            lp_param: *mut c_void,
        ) -> HWND;
        fn DestroyWindow(h_wnd: HWND) -> BOOL;
        fn SetLayeredWindowAttributes(
            hwnd: HWND,
            cr_key: u32,
            b_alpha: u8,
            dw_flags: u32,
        ) -> BOOL;
        fn ShowWindow(h_wnd: HWND, n_cmd_show: i32) -> BOOL;
        fn SetWindowPos(
            h_wnd: HWND,
            h_wnd_insert_after: HWND,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            u_flags: u32,
        ) -> BOOL;
        fn GetWindowRect(h_wnd: HWND, lp_rect: *mut RECT) -> BOOL;
        fn IsWindow(h_wnd: HWND) -> BOOL;
        fn IsWindowVisible(h_wnd: HWND) -> BOOL;
        fn EnumWindows(lp_enum_func: EnumWindowsProc, l_param: LPARAM) -> BOOL;
        fn GetWindowThreadProcessId(h_wnd: HWND, lpdw_process_id: *mut u32) -> u32;
        fn GetWindowTextW(h_wnd: HWND, lp_string: *mut u16, n_max_count: i32) -> i32;
        fn SetThreadDpiAwarenessContext(dpi_context: isize) -> isize;
    }

    const WS_POPUP: u32 = 0x8000_0000;
    const WS_CHILD: u32 = 0x4000_0000;
    const WS_VISIBLE: u32 = 0x1000_0000;
    const WS_EX_TOPMOST: u32 = 0x0000_0008;
    const WS_EX_TRANSPARENT: u32 = 0x0000_0020;
    const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
    const WS_EX_LAYERED: u32 = 0x0008_0000;
    const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
    const LWA_ALPHA: u32 = 0x0000_0002;
    const SW_SHOWNA: i32 = 8;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOZORDER: u32 = 0x0004;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const MW_FILTERMODE_EXCLUDE: u32 = 0;
    const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: isize = -4;

    const OVERLAY_TITLE: &str = "Player Land Music Island";

    fn wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    struct MagApi {
        initialize: MagInitializeFn,
        uninitialize: MagUninitializeFn,
        set_window_source: MagSetWindowSourceFn,
        set_window_filter_list: MagSetWindowFilterListFn,
        set_image_scaling_callback: MagSetImageScalingCallbackFn,
    }

    impl MagApi {
        fn load() -> Option<Self> {
            unsafe {
                let dll = LoadLibraryW(wide("Magnification.dll").as_ptr());
                if dll == 0 {
                    return None;
                }
                let sym = |name: &[u8]| -> Option<*const c_void> {
                    let p = GetProcAddress(dll, name.as_ptr());
                    (!p.is_null()).then_some(p)
                };
                Some(Self {
                    initialize: std::mem::transmute(sym(b"MagInitialize\0")?),
                    uninitialize: std::mem::transmute(sym(b"MagUninitialize\0")?),
                    set_window_source: std::mem::transmute(sym(b"MagSetWindowSource\0")?),
                    set_window_filter_list: std::mem::transmute(sym(b"MagSetWindowFilterList\0")?),
                    set_image_scaling_callback: std::mem::transmute(sym(
                        b"MagSetImageScalingCallback\0",
                    )?),
                })
            }
        }
    }

    struct CaptureScratch {
        width: u32,
        height: u32,
        bytes: Vec<u8>,
        captured: bool,
    }

    thread_local! {
        static SCRATCH: RefCell<CaptureScratch> = const {
            RefCell::new(CaptureScratch {
                width: 0,
                height: 0,
                bytes: Vec::new(),
                captured: false,
            })
        };
    }

    unsafe extern "system" fn on_mag_image(
        _hwnd: HWND,
        srcdata: *mut c_void,
        srcheader: MAGIMAGEHEADER,
        _destdata: *mut c_void,
        _destheader: MAGIMAGEHEADER,
        _unclipped: RECT,
        _clipped: RECT,
        _dirty: HRGN,
    ) -> BOOL {
        if srcdata.is_null() || srcheader.width == 0 || srcheader.height == 0 {
            return 1;
        }
        let w = srcheader.width as usize;
        let h = srcheader.height as usize;
        let row_bytes = match w.checked_mul(4) {
            Some(v) => v,
            None => return 1,
        };
        let stride = (srcheader.stride as usize).max(row_bytes);
        let needed = match stride.checked_mul(h) {
            Some(v) => v,
            None => return 1,
        };
        if srcheader.cb_size < needed {
            return 1;
        }
        let tight_len = match row_bytes.checked_mul(h) {
            Some(v) => v,
            None => return 1,
        };
        SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            scratch.bytes.resize(tight_len, 0);
            let src = srcdata as *const u8;
            if stride == row_bytes {
                unsafe {
                    std::ptr::copy_nonoverlapping(src, scratch.bytes.as_mut_ptr(), tight_len);
                }
            } else {
                for y in 0..h {
                    unsafe {
                        std::ptr::copy_nonoverlapping(
                            src.add(y * stride),
                            scratch.bytes.as_mut_ptr().add(y * row_bytes),
                            row_bytes,
                        );
                    }
                }
            }
            scratch.width = srcheader.width;
            scratch.height = srcheader.height;
            scratch.captured = true;
        });
        1
    }

    struct FindTarget {
        pid: u32,
        found: HWND,
    }

    unsafe extern "system" fn enum_overlay_proc(hwnd: HWND, l_param: LPARAM) -> BOOL {
        let target = unsafe { &mut *(l_param as *mut FindTarget) };
        let mut pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut pid);
        }
        if pid != target.pid {
            return 1;
        }
        let mut buf = [0u16; 128];
        let len = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        if len > 0 {
            let title = String::from_utf16_lossy(&buf[..len as usize]);
            if title == OVERLAY_TITLE {
                target.found = hwnd;
                return 0;
            }
        }
        1
    }

    fn find_overlay_hwnd() -> Option<HWND> {
        let mut target = FindTarget {
            pid: unsafe { GetCurrentProcessId() },
            found: 0,
        };
        unsafe {
            EnumWindows(enum_overlay_proc, (&mut target as *mut FindTarget) as LPARAM);
        }
        (target.found != 0).then_some(target.found)
    }

    struct WakeState {
        active: bool,
        dirty: bool,
        urgent: bool,
        first_frame_until: Option<Instant>,
    }

    struct SharedBackdrop {
        wake: Mutex<WakeState>,
        cv: Condvar,
        latest: Mutex<Option<CapturedBackdrop>>,
        on_frame: Mutex<Option<Box<dyn Fn() + Send + Sync>>>,
        generation: AtomicU64,
        started: AtomicBool,
    }

    fn shared() -> &'static Arc<SharedBackdrop> {
        static INSTANCE: OnceLock<Arc<SharedBackdrop>> = OnceLock::new();
        INSTANCE.get_or_init(|| {
            Arc::new(SharedBackdrop {
                wake: Mutex::new(WakeState {
                    active: false,
                    dirty: false,
                    urgent: false,
                    first_frame_until: None,
                }),
                cv: Condvar::new(),
                latest: Mutex::new(None),
                on_frame: Mutex::new(None),
                generation: AtomicU64::new(0),
                started: AtomicBool::new(false),
            })
        })
    }

    fn ensure_started() {
        let st = shared();
        if st.started.swap(true, Ordering::AcqRel) {
            return;
        }
        let worker_st = Arc::clone(st);
        let _ = std::thread::Builder::new()
            .name("ktp-desktop-backdrop".into())
            .spawn(move || capture_thread(worker_st));
    }

    fn capture_thread(st: Arc<SharedBackdrop>) {
        unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
        let Some(api) = MagApi::load() else {
            return;
        };
        if unsafe { (api.initialize)() } == 0 {
            return;
        }

        let ex_style = WS_EX_TOPMOST
            | WS_EX_LAYERED
            | WS_EX_TOOLWINDOW
            | WS_EX_NOACTIVATE
            | WS_EX_TRANSPARENT;
        let host = unsafe {
            CreateWindowExW(
                ex_style,
                wide("Static").as_ptr(),
                wide("PlayerLandMagHost").as_ptr(),
                WS_POPUP,
                0,
                0,
                680,
                192,
                0,
                0,
                0,
                std::ptr::null_mut(),
            )
        };
        if host == 0 {
            unsafe { (api.uninitialize)() };
            return;
        }
        unsafe {
            SetLayeredWindowAttributes(host, 0, 0, LWA_ALPHA);
        }
        let mag = unsafe {
            CreateWindowExW(
                0,
                wide("Magnifier").as_ptr(),
                wide("PlayerLandMag").as_ptr(),
                WS_CHILD | WS_VISIBLE,
                0,
                0,
                680,
                192,
                host,
                0,
                0,
                std::ptr::null_mut(),
            )
        };
        if mag == 0 {
            unsafe {
                DestroyWindow(host);
                (api.uninitialize)();
            }
            return;
        }

        unsafe {
            (api.set_image_scaling_callback)(mag, Some(on_mag_image));
            ShowWindow(host, SW_SHOWNA);
        }

        let mut host_size = (680i32, 192i32);
        let mut tracked_hwnd: HWND = 0;
        let mut filtered_hwnd: HWND = 0;
        let mut last_rect: Option<RECT> = None;
        let mut last_attempt = Instant::now() - Duration::from_secs(1);

        loop {
            let urgent = {
                let mut guard = st.wake.lock().unwrap_or_else(|e| e.into_inner());
                loop {
                    // Overlay.show() posts a window command. Its HWND may still be
                    // hidden on the first attempt, including when playback is paused.
                    let starting = guard.first_frame_until.is_some_and(|until| Instant::now() < until);
                    if !guard.active || !(guard.dirty || starting) {
                        guard = st.cv.wait(guard).unwrap_or_else(|e| e.into_inner());
                        continue;
                    }
                    let urgent = starting || guard.urgent;
                    let gap = Duration::from_millis(if urgent { 16 } else { 120 });
                    if let Some(remaining) = gap.checked_sub(last_attempt.elapsed()) {
                        // An interaction can interrupt a stationary playback wait.
                        (guard, _) = st.cv.wait_timeout(guard, remaining).unwrap_or_else(|e| e.into_inner());
                        continue;
                    }
                    guard.dirty = false;
                    guard.urgent = false;
                    break urgent;
                }
            };
            last_attempt = Instant::now();
            if tracked_hwnd == 0 || unsafe { IsWindow(tracked_hwnd) } == 0 {
                tracked_hwnd = find_overlay_hwnd().unwrap_or(0);
                filtered_hwnd = 0;
            }
            if tracked_hwnd == 0 || unsafe { IsWindowVisible(tracked_hwnd) } == 0 {
                continue;
            }

            let mut rect = RECT::default();
            if unsafe { GetWindowRect(tracked_hwnd, &mut rect) } == 0 {
                continue;
            }
            let rect_moved = last_rect.is_some_and(|prev| prev != rect);
            last_rect = Some(rect);
            let w = (rect.right - rect.left).clamp(1, 4096);
            let h = (rect.bottom - rect.top).clamp(1, 2048);

            if (w, h) != host_size {
                unsafe {
                    SetWindowPos(host, 0, 0, 0, w, h, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
                    SetWindowPos(mag, 0, 0, 0, w, h, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
                }
                host_size = (w, h);
            }

            if filtered_hwnd != tracked_hwnd {
                let mut list = [tracked_hwnd];
                let ok = unsafe {
                    (api.set_window_filter_list)(
                        mag,
                        MW_FILTERMODE_EXCLUDE,
                        1,
                        list.as_mut_ptr(),
                    )
                };
                if ok == 0 {
                    // Never capture without excluding our own overlay HWND (prevents recursion).
                    continue;
                }
                filtered_hwnd = tracked_hwnd;
            }

            SCRATCH.with(|cell| {
                cell.borrow_mut().captured = false;
            });
            let ok = unsafe { (api.set_window_source)(mag, rect) };
            if ok == 0 {
                continue;
            }

            let frame = SCRATCH.with(|cell| {
                let s = cell.borrow();
                if s.captured && s.width == w as u32 && s.height == h as u32 {
                    let generation = st.generation.fetch_add(1, Ordering::AcqRel) + 1;
                    Some(CapturedBackdrop {
                        generation,
                        width: s.width,
                        height: s.height,
                        bgra: Arc::new(s.bytes.clone()),
                    })
                } else {
                    None
                }
            });
            if let Some(frame) = frame {
                let mut guard = st.wake.lock().unwrap_or_else(|e| e.into_inner());
                if !guard.active {
                    continue;
                }
                guard.first_frame_until = None;
                let first = st.latest.lock().unwrap_or_else(|e| e.into_inner()).replace(frame).is_none();
                drop(guard);
                let first_or_urgent = urgent || rect_moved || first;
                if first_or_urgent
                    && let Ok(guard) = st.on_frame.lock()
                    && let Some(cb) = guard.as_ref()
                {
                    cb();
                }
            }
        }
    }

    pub(super) fn set_on_frame(cb: impl Fn() + Send + Sync + 'static) {
        *shared()
            .on_frame
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(Box::new(cb));
    }

    pub(super) fn prewarm() {
        if cfg!(test) || cfg!(feature = "playback-test") {
            return;
        }
        ensure_started();
    }

    pub(super) fn set_active(active: bool) {
        if active {
            ensure_started();
        }
        let st = shared();
        let mut guard = st.wake.lock().unwrap_or_else(|e| e.into_inner());
        let changed = guard.active != active;
        guard.active = active;
        guard.first_frame_until = active.then(|| Instant::now() + Duration::from_millis(550));
        if active {
            guard.dirty = true;
            guard.urgent = true;
        }
        drop(guard);
        if active || changed {
            st.cv.notify_one();
        }
        if !active {
            *st.latest.lock().unwrap_or_else(|e| e.into_inner()) = None;
        }
    }

    pub(super) fn request_refresh(urgent: bool) {
        let st = shared();
        if !st.started.load(Ordering::Acquire) {
            return;
        }
        let mut guard = st.wake.lock().unwrap_or_else(|e| e.into_inner());
        if !guard.active {
            return;
        }
        guard.dirty = true;
        guard.urgent |= urgent;
        drop(guard);
        st.cv.notify_one();
    }

    pub(super) fn latest_frame() -> Option<CapturedBackdrop> {
        shared()
            .latest
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

/// Lazily initializes `Magnification.dll` and the parked capture thread on audio playback so
/// entering the floating Music Island receives real desktop refraction on frame 1 at 0% idle CPU.
pub(crate) fn prewarm() {
    #[cfg(target_os = "windows")]
    win::prewarm();
}

pub(crate) fn set_active(active: bool) {
    #[cfg(target_os = "windows")]
    win::set_active(active);
    #[cfg(not(target_os = "windows"))]
    let _ = active;
}

pub(crate) fn request_refresh(urgent: bool) {
    #[cfg(target_os = "windows")]
    win::request_refresh(urgent);
    #[cfg(not(target_os = "windows"))]
    let _ = urgent;
}

pub(crate) fn set_on_frame(cb: impl Fn() + Send + Sync + 'static) {
    #[cfg(target_os = "windows")]
    win::set_on_frame(cb);
    #[cfg(not(target_os = "windows"))]
    let _ = cb;
}

pub(crate) fn latest_frame() -> Option<CapturedBackdrop> {
    #[cfg(target_os = "windows")]
    {
        win::latest_frame()
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}
