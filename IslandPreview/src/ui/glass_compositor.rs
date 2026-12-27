//! Unified pure-`wgpu` Apple Liquid Glass compositor for Player Land.
//!
//! Powers BOTH:
//! - In-window Liquid Glass surfaces (`LiquidGlassCompositor::new()`), reading Rune's live
//!   `site.backdrop` directly; and
//! - The floating desktop Music Island (`LiquidGlassCompositor::new_desktop()`), maintaining
//!   **dual mipmap pyramids**:
//!   - `desktop_pyramids` uploaded from live behind-window Windows desktop pixels
//!     (`desktop_backdrop`, excluding the Music Island via `MagSetWindowFilterList` while
//!     staying 100% visible in screenshots!) for the floating Music Island shell (`variant = 4`);
//!   - `pyramids` built from Rune's in-overlay `site.backdrop` for transient in-island lenses
//!     like the active seek scrubber `LensDroplet` (`variant = 5`), so dragging the desktop
//!     Music Island's progress bar physically magnifies & refracts the seek bar underneath it!
//!
//! Cold-start & runtime performance architecture:
//! - **Persistent DXBC bytecode cache (Windows DX12)**: compiles `glisse_glass.wgsl`'s 4 stages
//!   (`vs_mip`, `fs_mip`, `vs_glass`, `fs_glass`) to DXBC SM 5.1 at most once per shader revision
//!   and caches them atomically under `%LOCALAPPDATA%\KTP-Island\shader-cache\`. Subsequent launches
//!   load raw DXBC directly via `device.create_shader_dxbc(...)` without invoking Naga/FXC or
//!   loading `d3dcompiler_47.dll`, with automatic error-scope fallback to WGSL.
//! - **Shared `DeviceKey` pipeline bank + post-frame-1 background prewarming**: on the very first
//!   frame (even on the Home screen before any glass surface mounts), a low-priority worker thread
//!   builds the immutable pipelines for both the swapchain format and `Rgba16Float` layer format
//!   via `GpuHandle`, sharing them across both the main window and Desktop Music Island overlay.
//! - **Cached per-pyramid BindGroups**: mip-chain level `1..N` and draw bind groups are created
//!   once per pyramid resize instead of every frame.

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use rune::Color;
use rune::compose::{DeviceKey, EffectCompositor, GpuHandle, PaintFrame};
use rune::render::{EffectPhase, EffectSite};
use rune::wgpu;

use super::desktop_backdrop;
use crate::settings::LiquidGlassTuning;

/// Effect mark for unified Apple Liquid Glass surfaces (`El::effect(LIQUID_GLASS_MARK)`).
///
/// Payload in `El::effect_data([variant, radius_pt, music, appearance_flags])`:
/// - `music`: zero disables music lighting. Otherwise 1 plus the current attack (0..=1).
/// - `variant = 0.0`: Clear Video Glass (over live 4K video — crystal water droplet)
/// - `variant = 1.0`: Island / Dock Toolbar Glass (crisp bevel bend + adaptive dark crystal)
/// - `variant = 2.0`: Regular Frosted Card Glass (`file-info`, `equalizer`, `flyout`, `update`, `settings`)
/// - `variant = 3.0`: Audio Dock Glass (Void-and-Glass + iOS 27 Siri AI rim waveguide)
/// - `variant = 4.0`: Desktop Music Island Glass (live Windows desktop refraction + Siri AI)
/// - `variant = 5.0`: Transient Active Slider Droplet Lens (1.16x magnifying dome crystal)
/// - `variant = 6.0`: Apple macOS 26 Tahoe Modal Sheet Glass (luminous crystal sheet for Settings)
/// - `appearance_flags`: bit 0 (`1.0`) = Light Mode, bit 1 (`2.0`) = HIG Increase Contrast.
pub(crate) const LIQUID_GLASS_MARK: u32 = 0x4C47_0001;

const GLISSE_WGSL: &str = include_str!("glisse_glass.wgsl");
const MIP_LEVELS: u32 = 6;
const MAX_SLOTS: usize = 20;
const UNIFORM_STRIDE: u64 = 256;

#[derive(Clone, Copy, Default)]
pub(super) struct SiriGlassState {
    pub(super) accent_srgb: [f32; 3],
    pub(super) secondary_srgb: [f32; 3],
    pub(super) bands: [f32; 4], // bass, mid, treble, energy
    pub(super) drift: f32,
}

#[derive(Clone, Copy, Default)]
pub(super) struct InteractionState {
    pub(super) pointer_pt: Option<[f32; 2]>,
    pub(super) energize: f32,
}

thread_local! {
    static MAIN_SIRI: Cell<SiriGlassState> = Cell::new(SiriGlassState::default());
    static DESKTOP_SIRI: Cell<SiriGlassState> = Cell::new(SiriGlassState::default());
    static MAIN_INTERACTION: Cell<InteractionState> = Cell::new(InteractionState::default());
    static DESKTOP_INTERACTION: Cell<InteractionState> = Cell::new(InteractionState::default());
    static MAIN_TUNING: Cell<LiquidGlassTuning> = Cell::new(LiquidGlassTuning::STANDARD);
    static DESKTOP_TUNING: Cell<LiquidGlassTuning> = Cell::new(LiquidGlassTuning::STANDARD);
}

pub(super) fn publish_tuning(tuning: LiquidGlassTuning) {
    MAIN_TUNING.with(|cell| cell.set(tuning));
}

pub(super) fn publish_desktop_tuning(tuning: LiquidGlassTuning) {
    DESKTOP_TUNING.with(|cell| cell.set(tuning));
}

pub(super) fn current_flow_scale() -> f32 {
    MAIN_TUNING.with(|cell| (cell.get().flow as f32 / 100.0).clamp(0.0, 2.0))
}

fn color_to_srgb(c: Color) -> [f32; 3] {
    let enc = |v: f32| {
        let x = v.clamp(0.0, 1.0);
        if x <= 0.0031308 {
            x * 12.92
        } else {
            1.055 * x.powf(1.0 / 2.4) - 0.055
        }
    };
    [enc(c.r), enc(c.g), enc(c.b)]
}

pub(super) fn publish_siri_glass(accent: Color, secondary: Color, bands: [f32; 4], drift: f32) {
    MAIN_SIRI.with(|cell| {
        cell.set(SiriGlassState {
            accent_srgb: color_to_srgb(accent),
            secondary_srgb: color_to_srgb(secondary),
            bands,
            drift,
        });
    });
}

pub(super) fn publish_desktop_siri_glass(
    accent: Color,
    secondary: Color,
    bands: [f32; 4],
    drift: f32,
) {
    DESKTOP_SIRI.with(|cell| {
        cell.set(SiriGlassState {
            accent_srgb: color_to_srgb(accent),
            secondary_srgb: color_to_srgb(secondary),
            bands,
            drift,
        });
    });
}

pub(super) fn publish_interaction(pointer_pt: Option<[f32; 2]>, energize: f32) {
    MAIN_INTERACTION.with(|cell| {
        cell.set(InteractionState {
            pointer_pt,
            energize: energize.clamp(0.0, 1.0),
        });
    });
}

pub(super) fn publish_desktop_interaction(pointer_pt: Option<[f32; 2]>, energize: f32) {
    DESKTOP_INTERACTION.with(|cell| {
        cell.set(InteractionState {
            pointer_pt,
            energize: energize.clamp(0.0, 1.0),
        });
    });
}

// ---------------------------------------------------------------------------
// Persistent & Process-Shared DXBC Bytecode Cache (Windows DX12)
// ---------------------------------------------------------------------------

#[cfg(target_os = "windows")]
mod dxbc_cache {
    use super::GLISSE_WGSL;
    use rune::gpu::dx12::shader::{
        RootSignatureBindings, ShaderStageKind, validate_dxbc_container, wgsl_compiler,
    };
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::OnceLock;

    const CACHE_MAGIC: &[u8; 4] = b"PLGX";
    const CACHE_VERSION: u32 = 1;
    const ABI_TAG: &[u8] = b"glisse-dxbc-v1:mip(t0,s0,idx=t1,sc=b0):glass(t0,s0,b0dyn,idx=t1,sc=b1)";

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub(super) struct GlassDxbcPack {
        pub(super) vs_mip: Vec<u8>,
        pub(super) fs_mip: Vec<u8>,
        pub(super) vs_glass: Vec<u8>,
        pub(super) fs_glass: Vec<u8>,
    }

    /// Computes a deterministic 128-bit fingerprint of `wgsl` + DX12 root-signature ABI.
    /// Normalizes CRLF/LF identically so Windows/Unix line endings share the same cache key.
    pub(super) fn source_fingerprint(wgsl: &str) -> [u8; 16] {
        let mut h1: u64 = 0xcbf2_9ce4_8422_2325;
        let mut h2: u64 = 0x8422_2325_cbf2_9ce4;
        let mut feed = |bytes: &[u8]| {
            for &b in bytes {
                if b == b'\r' {
                    continue;
                }
                h1 ^= u64::from(b);
                h1 = h1.wrapping_mul(0x0100_0000_01b3);
                h2 = h2.wrapping_add(u64::from(b)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
                h2 ^= h2 >> 29;
            }
        };
        feed(ABI_TAG);
        feed(&[0xff]);
        feed(wgsl.as_bytes());
        let len_bytes = (wgsl.len() as u64).to_le_bytes();
        feed(&len_bytes);
        let mut out = [0u8; 16];
        out[..8].copy_from_slice(&h1.to_le_bytes());
        out[8..].copy_from_slice(&h2.to_le_bytes());
        out
    }

    fn hex16(bytes: &[u8; 16]) -> String {
        let mut s = String::with_capacity(32);
        for &b in bytes {
            use std::fmt::Write;
            let _ = write!(&mut s, "{b:02x}");
        }
        s
    }

    /// Exact D3D12 register layout matching `Dx12PipelineLayout::new` for `mip_bgl`
    /// (`binding 0: Texture2D`, `binding 1: Sampler`, `immediate_size = 0`).
    pub(super) fn mip_bindings() -> RootSignatureBindings {
        RootSignatureBindings {
            resource_map: vec![((0, 1), (0, 0)), ((0, 0), (0, 0))],
            sampler_index_buffers: vec![(0, (0, 1))],
            immediates: None,
            special_constants: Some((0, 0)),
        }
    }

    /// Exact D3D12 register layout matching `Dx12PipelineLayout::new` for `glass_bgl`
    /// (`binding 0: Texture2D`, `binding 1: Sampler`, `binding 2: Dynamic UBO`, `immediate_size = 0`).
    pub(super) fn glass_bindings() -> RootSignatureBindings {
        RootSignatureBindings {
            resource_map: vec![((0, 1), (0, 0)), ((0, 0), (0, 0)), ((0, 2), (0, 0))],
            sampler_index_buffers: vec![(0, (0, 1))],
            immediates: None,
            special_constants: Some((0, 1)),
        }
    }

    pub(super) fn compile_from_wgsl(wgsl: &str) -> Option<GlassDxbcPack> {
        rune::gpu::register_wgsl_compiler();
        let hook = wgsl_compiler()?;
        let mip_b = mip_bindings();
        let glass_b = glass_bindings();
        let vs_mip = (hook.compile)(wgsl, "vs_mip", ShaderStageKind::Vertex, &mip_b, &[]).ok()?;
        let fs_mip = (hook.compile)(wgsl, "fs_mip", ShaderStageKind::Fragment, &mip_b, &[]).ok()?;
        let vs_glass =
            (hook.compile)(wgsl, "vs_glass", ShaderStageKind::Vertex, &glass_b, &[]).ok()?;
        let fs_glass =
            (hook.compile)(wgsl, "fs_glass", ShaderStageKind::Fragment, &glass_b, &[]).ok()?;
        for blob in [&vs_mip, &fs_mip, &vs_glass, &fs_glass] {
            validate_dxbc_container(blob).ok()?;
        }
        Some(GlassDxbcPack {
            vs_mip,
            fs_mip,
            vs_glass,
            fs_glass,
        })
    }

    pub(super) fn encode_pack(pack: &GlassDxbcPack, fingerprint: &[u8; 16]) -> Vec<u8> {
        let total = 4
            + 4
            + 16
            + 16
            + pack.vs_mip.len()
            + pack.fs_mip.len()
            + pack.vs_glass.len()
            + pack.fs_glass.len();
        let mut out = Vec::with_capacity(total);
        out.extend_from_slice(CACHE_MAGIC);
        out.extend_from_slice(&CACHE_VERSION.to_le_bytes());
        out.extend_from_slice(fingerprint);
        for blob in [&pack.vs_mip, &pack.fs_mip, &pack.vs_glass, &pack.fs_glass] {
            out.extend_from_slice(&(blob.len() as u32).to_le_bytes());
            out.extend_from_slice(blob);
        }
        out
    }

    pub(super) fn decode_pack(bytes: &[u8], expected_fp: &[u8; 16]) -> Option<GlassDxbcPack> {
        if bytes.len() < 4 + 4 + 16 + 16 {
            return None;
        }
        if &bytes[0..4] != CACHE_MAGIC {
            return None;
        }
        let ver = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
        if ver != CACHE_VERSION {
            return None;
        }
        if &bytes[8..24] != expected_fp {
            return None;
        }
        let mut at = 24usize;
        let mut read_blob = || -> Option<Vec<u8>> {
            let len_bytes = bytes.get(at..at + 4)?;
            let len = u32::from_le_bytes([len_bytes[0], len_bytes[1], len_bytes[2], len_bytes[3]])
                as usize;
            at += 4;
            let slice = bytes.get(at..at.checked_add(len)?)?;
            at += len;
            validate_dxbc_container(slice).ok()?;
            Some(slice.to_vec())
        };
        let vs_mip = read_blob()?;
        let fs_mip = read_blob()?;
        let vs_glass = read_blob()?;
        let fs_glass = read_blob()?;
        if at != bytes.len() {
            return None;
        }
        Some(GlassDxbcPack {
            vs_mip,
            fs_mip,
            vs_glass,
            fs_glass,
        })
    }

    fn cache_dir() -> Option<PathBuf> {
        let base = std::env::var_os("LOCALAPPDATA")?;
        Some(PathBuf::from(base).join("KTP-Island").join("shader-cache"))
    }

    fn cache_file_path(fingerprint: &[u8; 16]) -> Option<PathBuf> {
        Some(cache_dir()?.join(format!("glisse_glass_{}.dxbc", hex16(fingerprint))))
    }

    pub(super) fn read_cache_file(path: &Path, expected_fp: &[u8; 16]) -> Option<GlassDxbcPack> {
        let bytes = fs::read(path).ok()?;
        decode_pack(&bytes, expected_fp)
    }

    pub(super) fn write_cache_file(path: &Path, pack: &GlassDxbcPack, fingerprint: &[u8; 16]) {
        if let Some(parent) = path.parent() {
            if fs::create_dir_all(parent).is_err() {
                return;
            }
            // Prune stale cache files from older shader revisions so disk usage stays bounded.
            if let Ok(entries) = fs::read_dir(parent) {
                let keep_name = path.file_name();
                for entry in entries.flatten() {
                    let name = entry.file_name();
                    if Some(name.as_os_str()) == keep_name {
                        continue;
                    }
                    if let Some(s) = name.to_str()
                        && s.starts_with("glisse_glass_")
                        && s.ends_with(".dxbc")
                    {
                        let _ = fs::remove_file(entry.path());
                    }
                }
            }
        }
        let encoded = encode_pack(pack, fingerprint);
        let tmp = path.with_extension(format!("dxbc.{}.tmp", std::process::id()));
        if fs::write(&tmp, &encoded).is_ok() {
            let _ = fs::rename(&tmp, path);
            let _ = fs::remove_file(&tmp);
        }
    }

    pub(super) fn invalidate_disk_cache() {
        if cfg!(test) || cfg!(feature = "playback-test") {
            return;
        }
        let fp = source_fingerprint(GLISSE_WGSL);
        if let Some(path) = cache_file_path(&fp) {
            let _ = fs::remove_file(path);
        }
    }

    /// Loads the cached DXBC pack from disk (or compiles once from `glisse_glass.wgsl` and saves
    /// it atomically for future launches). Shared across all windows, overlays, and formats.
    pub(super) fn get_or_build() -> Option<&'static GlassDxbcPack> {
        static PACK: OnceLock<Option<GlassDxbcPack>> = OnceLock::new();
        PACK.get_or_init(|| {
            let fp = source_fingerprint(GLISSE_WGSL);
            let allow_disk = !cfg!(test) && !cfg!(feature = "playback-test");
            if allow_disk
                && let Some(path) = cache_file_path(&fp)
                && let Some(cached) = read_cache_file(&path, &fp)
            {
                return Some(cached);
            }
            let compiled = compile_from_wgsl(GLISSE_WGSL)?;
            if allow_disk && let Some(path) = cache_file_path(&fp) {
                write_cache_file(&path, &compiled, &fp);
            }
            Some(compiled)
        })
        .as_ref()
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct GlassUniform {
    rect_px: [f32; 4],
    target_px: [f32; 4],
    optics: [f32; 4],
    finish: [f32; 4],
    tint: [f32; 4],
    meta: [f32; 4],
    siri_accent: [f32; 4],
    siri_secondary: [f32; 4],
    siri_bands: [f32; 4],
    pointer_px: [f32; 4],
    flags: [f32; 4],
    neighbor_px: [f32; 4],
}

fn uniform_bytes(u: &GlassUniform) -> [u8; std::mem::size_of::<GlassUniform>()] {
    let mut out = [0u8; std::mem::size_of::<GlassUniform>()];
    let words: [[f32; 4]; 12] = [
        u.rect_px,
        u.target_px,
        u.optics,
        u.finish,
        u.tint,
        u.meta,
        u.siri_accent,
        u.siri_secondary,
        u.siri_bands,
        u.pointer_px,
        u.flags,
        u.neighbor_px,
    ];
    let mut at = 0;
    for vec in words {
        for f in vec {
            out[at..at + 4].copy_from_slice(&f.to_ne_bytes());
            at += 4;
        }
    }
    out
}

/// Finds the closest non-overlapping sibling glass surface within `28pt` and returns
/// `[closest_edge_local_x_px, closest_edge_local_y_px, coupling_strength, 0.0]`.
fn compute_neighbor_coupling(
    self_index: u32,
    self_rect_abs: [f32; 4],
    siblings: &[(u32, [f32; 4])],
    scale: f32,
) -> [f32; 4] {
    let max_gap = 28.0 * scale;
    let mut best = [0.0f32; 4];
    let [ax0, ay0, aw, ah] = self_rect_abs;
    let ax1 = ax0 + aw;
    let ay1 = ay0 + ah;

    for &(idx, [bx0, by0, bw, bh]) in siblings {
        if idx == self_index || bw <= 1.0 || bh <= 1.0 {
            continue;
        }
        let bx1 = bx0 + bw;
        let by1 = by0 + bh;
        // Skip nested / heavily overlapping surfaces (e.g. seek droplet inside dock).
        let overlap_x = (ax1.min(bx1) - ax0.max(bx0)).max(0.0);
        let overlap_y = (ay1.min(by1) - ay0.max(by0)).max(0.0);
        if overlap_x > 4.0 * scale && overlap_y > 4.0 * scale {
            continue;
        }

        let gap_x = (bx0 - ax1).max(ax0 - bx1).max(0.0);
        let gap_y = (by0 - ay1).max(ay0 - by1).max(0.0);
        let gap = gap_x.hypot(gap_y);
        if gap >= max_gap {
            continue;
        }
        let strength = (1.0 - gap / max_gap).powf(1.4);
        if strength > best[2] {
            // Point on self's edge facing the sibling's center.
            let bcx = bx0 + bw * 0.5;
            let bcy = by0 + bh * 0.5;
            let local_x = (bcx - ax0).clamp(0.0, aw);
            let local_y = (bcy - ay0).clamp(0.0, ah);
            best = [local_x, local_y, strength, 0.0];
        }
    }
    best
}

struct MipPyramid {
    size: [u32; 2],
    levels: u32,
    _texture: wgpu::Texture,
    mip_views: Vec<wgpu::TextureView>,
    /// Pre-built bind groups for mip transitions `level = 1..levels` (`mip_views[level - 1]`).
    level_bgs: Vec<wgpu::BindGroup>,
    /// Pre-built glass draw bind group (`full_view + sampler + uniform_buf`) — zero per-frame allocs.
    draw_bg: wgpu::BindGroup,
}

impl MipPyramid {
    fn new(
        device: &wgpu::Device,
        size: [u32; 2],
        format: wgpu::TextureFormat,
        mip_bgl: &wgpu::BindGroupLayout,
        glass_bgl: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        uniform_buf: &wgpu::Buffer,
    ) -> Self {
        let w = size[0].max(1);
        let h = size[1].max(1);
        let max_possible = (w.min(h) as f32).log2().floor() as u32 + 1;
        let levels = max_possible.clamp(1, MIP_LEVELS);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("player-land-glisse-mip"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let full_view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mip_views: Vec<wgpu::TextureView> = (0..levels)
            .map(|mip| {
                texture.create_view(&wgpu::TextureViewDescriptor {
                    label: Some("player-land-glisse-mip-level"),
                    base_mip_level: mip,
                    mip_level_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        let level_bgs = (1..levels as usize)
            .map(|level| {
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("player-land-glisse-mip-level-bg"),
                    layout: mip_bgl,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(&mip_views[level - 1]),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::Sampler(sampler),
                        },
                    ],
                })
            })
            .collect();
        let draw_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("player-land-glisse-draw-bg"),
            layout: glass_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&full_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: uniform_buf,
                        offset: 0,
                        size: wgpu::BufferSize::new(std::mem::size_of::<GlassUniform>() as u64),
                    }),
                },
            ],
        });
        Self {
            size: [w, h],
            levels,
            _texture: texture,
            mip_views,
            level_bgs,
            draw_bg,
        }
    }
}

struct DesktopUploadTex {
    size: [u32; 2],
    format: wgpu::TextureFormat,
    generation: u64,
    pyramid_format: Option<wgpu::TextureFormat>,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
}

impl DesktopUploadTex {
    fn new(device: &wgpu::Device, size: [u32; 2], format: wgpu::TextureFormat) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("player-land-desktop-backdrop"),
            size: wgpu::Extent3d {
                width: size[0].max(1),
                height: size[1].max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Self {
            size,
            format,
            generation: 0,
            pyramid_format: None,
            texture,
            view,
        }
    }
}

#[derive(Clone)]
enum GlassShaders {
    #[cfg(target_os = "windows")]
    Dxbc {
        vs_mip: wgpu::ShaderModule,
        fs_mip: wgpu::ShaderModule,
        vs_glass: wgpu::ShaderModule,
        fs_glass: wgpu::ShaderModule,
    },
    Wgsl(wgpu::ShaderModule),
}

impl GlassShaders {
    fn create(device: &wgpu::Device) -> Self {
        #[cfg(target_os = "windows")]
        if let Some(pack) = dxbc_cache::get_or_build() {
            let (mods, errs) = rune::gpu::health::with_error_scopes(device, || {
                (
                    device.create_shader_dxbc(Some("player-land-glisse-vs-mip"), &pack.vs_mip),
                    device.create_shader_dxbc(Some("player-land-glisse-fs-mip"), &pack.fs_mip),
                    device.create_shader_dxbc(Some("player-land-glisse-vs-glass"), &pack.vs_glass),
                    device.create_shader_dxbc(Some("player-land-glisse-fs-glass"), &pack.fs_glass),
                )
            });
            if errs.internal.is_none() && errs.memory.is_none() && errs.validation.is_none() {
                return Self::Dxbc {
                    vs_mip: mods.0,
                    fs_mip: mods.1,
                    vs_glass: mods.2,
                    fs_glass: mods.3,
                };
            }
            dxbc_cache::invalidate_disk_cache();
        }
        Self::wgsl_fallback(device)
    }

    fn wgsl_fallback(device: &wgpu::Device) -> Self {
        Self::Wgsl(device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("player-land-glisse-glass"),
            source: wgpu::ShaderSource::Wgsl(GLISSE_WGSL.into()),
        }))
    }

    fn mip_modules(&self) -> (&wgpu::ShaderModule, &wgpu::ShaderModule) {
        match self {
            #[cfg(target_os = "windows")]
            Self::Dxbc { vs_mip, fs_mip, .. } => (vs_mip, fs_mip),
            Self::Wgsl(m) => (m, m),
        }
    }

    fn glass_modules(&self) -> (&wgpu::ShaderModule, &wgpu::ShaderModule) {
        match self {
            #[cfg(target_os = "windows")]
            Self::Dxbc {
                vs_glass,
                fs_glass,
                ..
            } => (vs_glass, fs_glass),
            Self::Wgsl(m) => (m, m),
        }
    }

    fn is_dxbc(&self) -> bool {
        #[cfg(target_os = "windows")]
        {
            matches!(self, Self::Dxbc { .. })
        }
        #[cfg(not(target_os = "windows"))]
        {
            false
        }
    }
}

/// Device-scoped immutable Liquid Glass pipelines shared across the main window, the Desktop
/// Music Island overlay, and the background prewarm worker so no pipeline is ever built twice
/// for the same `DeviceKey`.
#[derive(Clone)]
struct SharedGlassBank {
    shaders: GlassShaders,
    sampler: wgpu::Sampler,
    mip_bgl: wgpu::BindGroupLayout,
    glass_bgl: wgpu::BindGroupLayout,
    mip_pl: wgpu::PipelineLayout,
    glass_pl: wgpu::PipelineLayout,
    mip_pipelines: HashMap<wgpu::TextureFormat, wgpu::RenderPipeline>,
    glass_pipelines: HashMap<wgpu::TextureFormat, wgpu::RenderPipeline>,
}

impl SharedGlassBank {
    fn new(device: &wgpu::Device) -> Self {
        let shaders = GlassShaders::create(device);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("player-land-glisse-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let mip_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("player-land-glisse-mip-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let glass_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("player-land-glisse-glass-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: wgpu::BufferSize::new(
                            std::mem::size_of::<GlassUniform>() as u64,
                        ),
                    },
                    count: None,
                },
            ],
        });
        let mip_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("player-land-glisse-mip-pl"),
            bind_group_layouts: &[Some(&mip_bgl)],
            immediate_size: 0,
        });
        let glass_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("player-land-glisse-glass-pl"),
            bind_group_layouts: &[Some(&glass_bgl)],
            immediate_size: 0,
        });
        Self {
            shaders,
            sampler,
            mip_bgl,
            glass_bgl,
            mip_pl,
            glass_pl,
            mip_pipelines: HashMap::new(),
            glass_pipelines: HashMap::new(),
        }
    }

    fn build_mip_pipeline(
        device: &wgpu::Device,
        mip_pl: &wgpu::PipelineLayout,
        shaders: &GlassShaders,
        format: wgpu::TextureFormat,
    ) -> wgpu::RenderPipeline {
        let (vs_mod, fs_mod) = shaders.mip_modules();
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("player-land-glisse-mip-pipe"),
            layout: Some(mip_pl),
            vertex: wgpu::VertexState {
                module: vs_mod,
                entry_point: Some("vs_mip"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: fs_mod,
                entry_point: Some("fs_mip"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        })
    }

    fn build_glass_pipeline(
        device: &wgpu::Device,
        glass_pl: &wgpu::PipelineLayout,
        shaders: &GlassShaders,
        format: wgpu::TextureFormat,
    ) -> wgpu::RenderPipeline {
        let (vs_mod, fs_mod) = shaders.glass_modules();
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("player-land-glisse-glass-pipe"),
            layout: Some(glass_pl),
            vertex: wgpu::VertexState {
                module: vs_mod,
                entry_point: Some("vs_glass"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: fs_mod,
                entry_point: Some("fs_glass"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        })
    }

    fn ensure_format(&mut self, device: &wgpu::Device, format: wgpu::TextureFormat) {
        let need_mip = !self.mip_pipelines.contains_key(&format);
        let need_glass = !self.glass_pipelines.contains_key(&format);
        if !need_mip && !need_glass {
            return;
        }
        if self.shaders.is_dxbc() {
            let (built, errs) = rune::gpu::health::with_error_scopes(device, || {
                let mip = need_mip
                    .then(|| Self::build_mip_pipeline(device, &self.mip_pl, &self.shaders, format));
                let glass = need_glass.then(|| {
                    Self::build_glass_pipeline(device, &self.glass_pl, &self.shaders, format)
                });
                (mip, glass)
            });
            if errs.internal.is_none() && errs.memory.is_none() && errs.validation.is_none() {
                if let Some(p) = built.0 {
                    self.mip_pipelines.insert(format, p);
                }
                if let Some(p) = built.1 {
                    self.glass_pipelines.insert(format, p);
                }
                return;
            }
            // DXBC rejected by driver/validation — transparently drop stale cache and rebuild via WGSL.
            #[cfg(target_os = "windows")]
            dxbc_cache::invalidate_disk_cache();
            self.shaders = GlassShaders::wgsl_fallback(device);
        }
        if need_mip {
            let p = Self::build_mip_pipeline(device, &self.mip_pl, &self.shaders, format);
            self.mip_pipelines.insert(format, p);
        }
        if need_glass {
            let p = Self::build_glass_pipeline(device, &self.glass_pl, &self.shaders, format);
            self.glass_pipelines.insert(format, p);
        }
    }
}

static SHARED_BANK: Mutex<Option<(DeviceKey, SharedGlassBank)>> = Mutex::new(None);

fn take_shared_bank(dev_key: DeviceKey) -> Option<SharedGlassBank> {
    let guard = SHARED_BANK.lock().unwrap_or_else(|e| e.into_inner());
    guard
        .as_ref()
        .filter(|(k, _)| *k == dev_key)
        .map(|(_, bank)| bank.clone())
}

fn publish_shared_bank(dev_key: DeviceKey, bank: &SharedGlassBank) {
    let mut guard = SHARED_BANK.lock().unwrap_or_else(|e| e.into_inner());
    match guard.as_mut() {
        Some((k, existing)) if *k == dev_key => {
            for (fmt, pipe) in &bank.mip_pipelines {
                existing
                    .mip_pipelines
                    .entry(*fmt)
                    .or_insert_with(|| pipe.clone());
            }
            for (fmt, pipe) in &bank.glass_pipelines {
                existing
                    .glass_pipelines
                    .entry(*fmt)
                    .or_insert_with(|| pipe.clone());
            }
        }
        _ => *guard = Some((dev_key, bank.clone())),
    }
}

fn clear_shared_bank(dev_key: Option<DeviceKey>) {
    let mut guard = SHARED_BANK.lock().unwrap_or_else(|e| e.into_inner());
    if dev_key.is_none() || guard.as_ref().is_some_and(|(k, _)| Some(*k) == dev_key) {
        *guard = None;
    }
}

#[cfg(target_os = "windows")]
fn lower_current_thread_priority() {
    use rune_win32::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
    };
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
}

#[cfg(target_os = "windows")]
fn lift_worker_priority<T>(handle: &JoinHandle<T>) {
    use rune_win32::Win32::System::Threading::{SetThreadPriority, THREAD_PRIORITY_NORMAL};
    use std::os::windows::io::AsRawHandle;
    unsafe {
        let _ = SetThreadPriority(handle.as_raw_handle(), THREAD_PRIORITY_NORMAL);
    }
}

struct PrewarmJob {
    dev_key: DeviceKey,
    cancel: Arc<AtomicBool>,
    handle: Option<JoinHandle<Option<SharedGlassBank>>>,
}

impl PrewarmJob {
    fn start(
        gpu_handle: GpuHandle,
        formats: [wgpu::TextureFormat; 2],
    ) -> Option<Self> {
        let dev_key = gpu_handle.key();
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_worker = Arc::clone(&cancel);
        let thread = std::thread::Builder::new()
            .name("ktp-glass-warm".into())
            .spawn(move || {
                #[cfg(target_os = "windows")]
                lower_current_thread_priority();

                if cancel_worker.load(Ordering::Acquire) || gpu_handle.is_lost() {
                    return None;
                }
                // Warm DXBC disk/memory cache BEFORE grabbing the device lease so `GpuHandle::with`
                // stays minimal and never holds the device alive during cold FXC compilation.
                #[cfg(target_os = "windows")]
                let _ = dxbc_cache::get_or_build();

                if cancel_worker.load(Ordering::Acquire) || gpu_handle.is_lost() {
                    return None;
                }
                let built = gpu_handle.with(|device, _queue| {
                    let mut bank =
                        take_shared_bank(dev_key).unwrap_or_else(|| SharedGlassBank::new(device));
                    for fmt in formats {
                        if cancel_worker.load(Ordering::Acquire) {
                            return None;
                        }
                        bank.ensure_format(device, fmt);
                    }
                    Some(bank)
                })??;
                if cancel_worker.load(Ordering::Acquire) || gpu_handle.is_lost() {
                    return None;
                }
                publish_shared_bank(dev_key, &built);
                Some(built)
            })
            .ok()?;
        Some(Self {
            dev_key,
            cancel,
            handle: Some(thread),
        })
    }

    fn try_take(&mut self) -> Option<Option<SharedGlassBank>> {
        let h = self.handle.as_ref()?;
        if !h.is_finished() {
            return None;
        }
        let h = self.handle.take()?;
        Some(h.join().ok().flatten())
    }

    fn finish(mut self) -> Option<SharedGlassBank> {
        let h = self.handle.take()?;
        #[cfg(target_os = "windows")]
        lift_worker_priority(&h);
        h.join().ok().flatten()
    }

    fn cancel_detach(&mut self) {
        self.cancel.store(true, Ordering::Release);
        let _ = self.handle.take();
    }
}

impl Drop for PrewarmJob {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

struct GpuState {
    bank: SharedGlassBank,
    uniform_buf: wgpu::Buffer,
    pyramids: HashMap<wgpu::TextureFormat, MipPyramid>,
    desktop_pyramids: HashMap<wgpu::TextureFormat, MipPyramid>,
    desktop_tex: Option<DesktopUploadTex>,
}

impl GpuState {
    fn from_bank(device: &wgpu::Device, bank: SharedGlassBank) -> Self {
        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("player-land-glisse-uniforms"),
            size: UNIFORM_STRIDE * MAX_SLOTS as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            bank,
            uniform_buf,
            pyramids: HashMap::new(),
            desktop_pyramids: HashMap::new(),
            desktop_tex: None,
        }
    }

    #[cfg(test)]
    fn new(device: &wgpu::Device) -> Self {
        Self::from_bank(device, SharedGlassBank::new(device))
    }

    fn ensure_format(&mut self, device: &wgpu::Device, format: wgpu::TextureFormat) {
        self.bank.ensure_format(device, format);
    }

    fn upload_desktop_backdrop(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target_format: wgpu::TextureFormat,
        linear_io: bool,
    ) -> bool {
        let Some(frame) = desktop_backdrop::latest_frame() else {
            return false;
        };
        let size = [frame.width.max(1), frame.height.max(1)];
        let upload_fmt = if linear_io {
            wgpu::TextureFormat::Bgra8UnormSrgb
        } else {
            wgpu::TextureFormat::Bgra8Unorm
        };
        let needs_new = self
            .desktop_tex
            .as_ref()
            .is_none_or(|t| t.size != size || t.format != upload_fmt);
        if needs_new {
            self.desktop_tex = Some(DesktopUploadTex::new(device, size, upload_fmt));
        }
        let tex = self.desktop_tex.as_mut().unwrap();
        // The spring can produce many presentations between two desktop captures.
        if tex.generation == frame.generation && tex.pyramid_format == Some(target_format) {
            return true;
        }
        if tex.generation != frame.generation {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &tex.texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &frame.bgra,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(frame.width * 4),
                    rows_per_image: Some(frame.height),
                },
                wgpu::Extent3d {
                    width: frame.width,
                    height: frame.height,
                    depth_or_array_layers: 1,
                },
            );
            tex.generation = frame.generation;
        }
        tex.pyramid_format = Some(target_format);
        let src_view = tex.view.clone();
        self.build_mip_pyramid_into(device, encoder, &src_view, size, target_format, true);
        true
    }

    fn build_mip_pyramid_into(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        src_view: &wgpu::TextureView,
        size: [u32; 2],
        format: wgpu::TextureFormat,
        for_desktop: bool,
    ) -> u32 {
        self.bank.ensure_format(device, format);
        let map = if for_desktop {
            &mut self.desktop_pyramids
        } else {
            &mut self.pyramids
        };
        let needs_new = map
            .get(&format)
            .is_none_or(|p| p.size != [size[0].max(1), size[1].max(1)]);
        if needs_new {
            map.insert(
                format,
                MipPyramid::new(
                    device,
                    size,
                    format,
                    &self.bank.mip_bgl,
                    &self.bank.glass_bgl,
                    &self.bank.sampler,
                    &self.uniform_buf,
                ),
            );
        }
        let pipe = &self.bank.mip_pipelines[&format];
        let pyr = map.get(&format).unwrap();

        // Level 0 reads the external `src_view`; levels `1..levels` reuse pre-built `level_bgs`.
        let level0_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("player-land-glisse-mip0-bg"),
            layout: &self.bank.mip_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(src_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.bank.sampler),
                },
            ],
        });
        for level in 0..pyr.levels as usize {
            let bg = if level == 0 {
                &level0_bg
            } else {
                &pyr.level_bgs[level - 1]
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("player-land-glisse-mip-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &pyr.mip_views[level],
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, bg, &[]);
            pass.draw(0..3, 0..1);
        }
        pyr.levels.saturating_sub(1)
    }
}

pub(crate) struct LiquidGlassCompositor {
    desktop_overlay: bool,
    gpu: Option<GpuState>,
    device_key: Option<DeviceKey>,
    prewarm: Option<PrewarmJob>,
    prewarm_attempted_for: Option<DeviceKey>,
    slot_indices: Vec<u32>,
    slot_rects: Vec<(u32, [f32; 4])>,
    draw_cursor: usize,
}

impl LiquidGlassCompositor {
    pub(crate) fn new() -> Self {
        Self {
            desktop_overlay: false,
            gpu: None,
            device_key: None,
            prewarm: None,
            prewarm_attempted_for: None,
            slot_indices: Vec::new(),
            slot_rects: Vec::new(),
            draw_cursor: 0,
        }
    }

    pub(crate) fn new_desktop() -> Self {
        Self {
            desktop_overlay: true,
            gpu: None,
            device_key: None,
            prewarm: None,
            prewarm_attempted_for: None,
            slot_indices: Vec::new(),
            slot_rects: Vec::new(),
            draw_cursor: 0,
        }
    }

    /// Starts (or non-blockingly harvests) off-thread background compilation of the Liquid Glass
    /// DX12 pipelines right after frame 1 draws on the Home screen so opening Settings or media
    /// for the first time hits already-warm pipelines with 0ms UI-thread stall.
    fn drive_background_prewarm(&mut self, f: &PaintFrame<'_>) {
        let dev_key = f.device_key();
        if self.device_key != Some(dev_key) {
            self.gpu = None;
            if let Some(mut job) = self.prewarm.take() {
                job.cancel_detach();
            }
            self.device_key = Some(dev_key);
        }
        if self.gpu.is_some() {
            return;
        }
        if let Some(job) = self.prewarm.as_mut() {
            if job.dev_key == dev_key {
                if let Some(result) = job.try_take() {
                    self.prewarm = None;
                    if let Some(bank) = result {
                        self.gpu = Some(GpuState::from_bank(f.device, bank));
                    }
                }
                return;
            }
            if let Some(mut stale) = self.prewarm.take() {
                stale.cancel_detach();
            }
        }
        if let Some(bank) = take_shared_bank(dev_key) {
            self.gpu = Some(GpuState::from_bank(f.device, bank));
            return;
        }
        if self.prewarm_attempted_for == Some(dev_key) {
            return;
        }
        self.prewarm_attempted_for = Some(dev_key);
        if let Some(gpu_handle) = f.gpu_handle() {
            let formats = [f.format, f.ui.layer_format()];
            self.prewarm = PrewarmJob::start(gpu_handle, formats);
        }
    }

    fn ensure_gpu_ready(&mut self, device: &wgpu::Device, dev_key: DeviceKey) -> &mut GpuState {
        if self.device_key != Some(dev_key) {
            self.gpu = None;
            if let Some(mut job) = self.prewarm.take() {
                job.cancel_detach();
            }
            self.device_key = Some(dev_key);
        }
        if self.gpu.is_none() {
            let bank = if let Some(job) = self.prewarm.take() {
                if job.dev_key == dev_key {
                    job.finish()
                } else {
                    None
                }
            } else {
                None
            }
            .or_else(|| take_shared_bank(dev_key))
            .unwrap_or_else(|| SharedGlassBank::new(device));
            self.gpu = Some(GpuState::from_bank(device, bank));
        }
        self.gpu.as_mut().expect("gpu initialized above")
    }
}

impl Drop for LiquidGlassCompositor {
    fn drop(&mut self) {
        if let Some(mut job) = self.prewarm.take() {
            job.cancel_detach();
        }
        self.gpu = None;
    }
}

impl EffectCompositor for LiquidGlassCompositor {
    fn release_gpu(&mut self) {
        if let Some(mut job) = self.prewarm.take() {
            job.cancel_detach();
        }
        clear_shared_bank(self.device_key);
        self.gpu = None;
        self.device_key = None;
        self.prewarm_attempted_for = None;
    }

    fn animating(&self) -> bool {
        false
    }

    fn draws_own(&self) -> bool {
        !self.slot_indices.is_empty()
    }

    fn render(&mut self, f: &mut PaintFrame<'_>) {
        self.slot_indices.clear();
        self.slot_rects.clear();
        for slot in f.effect_slots() {
            if slot.mark == LIQUID_GLASS_MARK && self.slot_indices.len() < MAX_SLOTS {
                self.slot_indices.push(slot.index);
                self.slot_rects.push((slot.index, slot.rect));
            }
        }
        if self.slot_indices.is_empty() {
            f.draw_ui();
            self.drive_background_prewarm(f);
            return;
        }

        let dev_key = f.device_key();
        let is_desktop = self.desktop_overlay;
        let (device, queue) = (f.device, f.queue);
        let target_fmt = f.format;
        let layer_fmt = f.ui.layer_format();
        let gpu = self.ensure_gpu_ready(device, dev_key);
        let prev_mip_len = gpu.bank.mip_pipelines.len();
        let prev_glass_len = gpu.bank.glass_pipelines.len();
        gpu.ensure_format(device, target_fmt);
        gpu.ensure_format(device, layer_fmt);
        if gpu.bank.mip_pipelines.len() != prev_mip_len
            || gpu.bank.glass_pipelines.len() != prev_glass_len
        {
            publish_shared_bank(dev_key, &gpu.bank);
        }

        // A DesktopNotch can also be rendered in the main window (single-window mode).
        // Select its signal by material, independently of the backdrop source.
        let dock_light = MAIN_SIRI.with(Cell::get);
        let desktop_light = DESKTOP_SIRI.with(Cell::get);
        let interaction = if is_desktop {
            DESKTOP_INTERACTION.with(Cell::get)
        } else {
            MAIN_INTERACTION.with(Cell::get)
        };
        let tuning = if is_desktop {
            DESKTOP_TUNING.with(Cell::get)
        } else {
            MAIN_TUNING.with(Cell::get)
        };
        let blur_scale = f32::from(tuning.blur) / 100.0;
        let refract_scale = f32::from(tuning.refraction) / 100.0;
        let disp_scale = f32::from(tuning.dispersion) / 100.0;
        let rim_scale = f32::from(tuning.rim) / 100.0;
        let tint_scale = f32::from(tuning.tint) / 100.0;
        let flow_scale = f32::from(tuning.flow) / 100.0;

        let mut desktop_backdrop_ready = false;
        if is_desktop {
            let linear_io = f.format.is_srgb() || !f.srgb_blend();
            desktop_backdrop_ready =
                gpu.upload_desktop_backdrop(device, queue, f.encoder, f.format, linear_io);
        }

        self.draw_cursor = 0;

        let clear = f.clear_color();
        f.prepare_ui();
        let slot_indices = &self.slot_indices;
        let slot_rects = &self.slot_rects;
        let draw_cursor = &mut self.draw_cursor;
        let gpu = self.gpu.as_mut().expect("gpu initialized above");

        f.ui.draw_with_backdrop(
            f.encoder,
            f.target,
            clear,
            &mut |phase, site: &EffectSite<'_>| {
                if !slot_indices.contains(&site.index) {
                    return;
                }
                let variant = site.data[0].round() as i32;
                let use_desktop_bd = is_desktop && variant == 4;
                match phase {
                    EffectPhase::Backdrop(enc) => {
                        if !use_desktop_bd
                            && let Some(bd) = site.backdrop
                        {
                            gpu.build_mip_pyramid_into(
                                device,
                                enc,
                                bd,
                                site.size,
                                site.format,
                                false,
                            );
                        }
                    }
                    EffectPhase::Draw(pass) => {
                        gpu.ensure_format(device, site.format);
                        let slot_slot = (*draw_cursor).min(MAX_SLOTS - 1);
                        *draw_cursor = (*draw_cursor + 1).min(MAX_SLOTS);

                        let scale = site.scale.max(1.0);
                        let rect = site.instance.rect;
                        let local_rect = [
                            rect[0] - site.origin[0],
                            rect[1] - site.origin[1],
                            rect[2].max(1.0),
                            rect[3].max(1.0),
                        ];

                        let radius_pt = site.data[1];
                        let siri = if variant == 4 { desktop_light } else { dock_light };
                        let music = site.data[2];
                        let pulse = (music - 1.).clamp(0., 1.);
                        let app_flags = site.data[3].round() as u32;
                        let light_mode = if (app_flags & 1) != 0 { 1.0 } else { 0.0 };
                        let high_contrast = if (app_flags & 2) != 0 { 1.0 } else { 0.0 };

                        let shorter_px = local_rect[2].min(local_rect[3]);
                        let shorter_pt = shorter_px / scale;
                        let radius_px = if radius_pt > 0.0 {
                            (radius_pt * scale).min(shorter_px * 0.5)
                        } else {
                            shorter_px * 0.5
                        };

                        // macOS 26 Tahoe Liquid Glass optical thickness:
                        // Uniform optical micro-blur across the entire glass body (zero inner
                        // frosted plate seam) + smooth superellipse bevel refraction.
                        let thickness = ((shorter_pt - 36.0) / 140.0).clamp(0.0, 1.0);
                        let depth_px = if variant == 5 {
                            (shorter_px * 0.5).max(2.0)
                        } else if variant == 1 || variant == 2 || variant == 6 {
                            (0.26 * shorter_px)
                                .min((16.0 + 6.0 * thickness) * scale)
                                .max(2.0)
                        } else {
                            (0.30 * shorter_px)
                                .min((28.0 + 12.0 * thickness) * scale)
                                .max(2.0)
                        };

                        let (bend_px, split, soft_mip, sat, gain, rim_shine, tint, siri_amt) =
                            match variant {
                                0 => (
                                    depth_px * 1.04,
                                    0.15,
                                    0.65 + 0.18 * thickness,
                                    1.46,
                                    1.04,
                                    0.38,
                                    [0.036, 0.044, 0.062, 0.16],
                                    0.0,
                                ),
                                2 => (
                                    depth_px * 0.88,
                                    0.14,
                                    2.35 + 0.35 * thickness,
                                    1.20,
                                    1.02,
                                    0.40,
                                    [0.020, 0.026, 0.038, 0.44],
                                    0.0,
                                ),
                                3 => (
                                    depth_px * 1.12,
                                    0.17,
                                    1.35 + 0.15 * thickness,
                                    1.26,
                                    1.02,
                                    0.42,
                                    [0.018, 0.020, 0.028, 0.22],
                                    if music > 0.5 { 1.0 } else { 0.0 },
                                ),
                                4 => (
                                    depth_px * 1.18,
                                    0.18,
                                    1.60 + 0.15 * thickness,
                                    1.22,
                                    1.02,
                                    0.44,
                                    [0.014, 0.016, 0.022, 0.18],
                                    if music > 0.5 { 1.0 } else { 0.0 },
                                ),
                                5 => (
                                    depth_px * 1.12,
                                    0.18,
                                    0.18,
                                    1.34,
                                    1.10,
                                    0.48,
                                    [0.95, 0.97, 1.0, 0.11],
                                    0.0,
                                ),
                                6 => (
                                    depth_px * 0.88,
                                    0.14,
                                    1.65 + 0.65 * thickness,
                                    1.20,
                                    1.03,
                                    0.42,
                                    [0.020, 0.026, 0.038, 0.30],
                                    0.0,
                                ),
                                _ => (
                                    depth_px * 0.86,
                                    0.14,
                                    1.45 + 0.25 * thickness,
                                    1.24,
                                    1.03,
                                    0.38,
                                    [0.024, 0.030, 0.044, 0.24],
                                    0.0,
                                ),
                            };

                        let has_real_backdrop = if use_desktop_bd {
                            desktop_backdrop_ready && !site.in_layer && gpu.desktop_pyramids.contains_key(&site.format)
                        } else {
                            site.backdrop.is_some()
                        };

                        let ad_hoc_bg: Option<wgpu::BindGroup>;
                        let (draw_bg_ref, max_mip): (&wgpu::BindGroup, f32) = if use_desktop_bd
                            && has_real_backdrop
                            && let Some(pyr) = gpu.desktop_pyramids.get(&site.format)
                        {
                            (&pyr.draw_bg, pyr.levels.saturating_sub(1) as f32)
                        } else if !use_desktop_bd
                            && site.backdrop.is_some()
                            && let Some(pyr) = gpu.pyramids.get(&site.format)
                        {
                            (&pyr.draw_bg, pyr.levels.saturating_sub(1) as f32)
                        } else if !use_desktop_bd
                            && let Some(bd) = site.backdrop
                        {
                            ad_hoc_bg = Some(device.create_bind_group(
                                &wgpu::BindGroupDescriptor {
                                    label: Some("player-land-glisse-direct-bg"),
                                    layout: &gpu.bank.glass_bgl,
                                    entries: &[
                                        wgpu::BindGroupEntry {
                                            binding: 0,
                                            resource: wgpu::BindingResource::TextureView(bd),
                                        },
                                        wgpu::BindGroupEntry {
                                            binding: 1,
                                            resource: wgpu::BindingResource::Sampler(
                                                &gpu.bank.sampler,
                                            ),
                                        },
                                        wgpu::BindGroupEntry {
                                            binding: 2,
                                            resource: wgpu::BindingResource::Buffer(
                                                wgpu::BufferBinding {
                                                    buffer: &gpu.uniform_buf,
                                                    offset: 0,
                                                    size: wgpu::BufferSize::new(std::mem::size_of::<
                                                        GlassUniform,
                                                    >(
                                                    )
                                                        as u64),
                                                },
                                            ),
                                        },
                                    ],
                                },
                            ));
                            (ad_hoc_bg.as_ref().unwrap(), 0.0)
                        } else {
                            if !gpu.pyramids.contains_key(&site.format) {
                                gpu.pyramids.insert(
                                    site.format,
                                    MipPyramid::new(
                                        device,
                                        [1, 1],
                                        site.format,
                                        &gpu.bank.mip_bgl,
                                        &gpu.bank.glass_bgl,
                                        &gpu.bank.sampler,
                                        &gpu.uniform_buf,
                                    ),
                                );
                            }
                            (&gpu.pyramids[&site.format].draw_bg, 0.0)
                        };

                        let pointer_px = if let Some([px_pt, py_pt]) = interaction.pointer_pt {
                            let ptr_pass_x = px_pt * scale - site.origin[0];
                            let ptr_pass_y = py_pt * scale - site.origin[1];
                            let local_x = ptr_pass_x - local_rect[0];
                            let local_y = ptr_pass_y - local_rect[1];
                            let margin_px = 56.0 * scale;
                            let dx_out = (-local_x).max(local_x - local_rect[2]).max(0.0);
                            let dy_out = (-local_y).max(local_y - local_rect[3]).max(0.0);
                            let dist_out = dx_out.hypot(dy_out);
                            let proximity = (1.0 - dist_out / margin_px).clamp(0.0, 1.0);
                            [local_x, local_y, proximity, interaction.energize]
                        } else {
                            [0.0, 0.0, 0.0, interaction.energize]
                        };

                        let neighbor_px = if variant == 5 {
                            [0.0; 4]
                        } else {
                            compute_neighbor_coupling(site.index, rect, slot_rects, scale)
                        };

                        // Apply user Liquid Glass tuning multipliers (exact 1.0x identity at default 100%!).
                        // Keep LensDroplet (variant 5) crisp even when global frost is turned up.
                        let (eff_bend, eff_split, eff_soft, eff_rim, eff_siri) = if variant == 5 {
                            (
                                bend_px * refract_scale.clamp(0.4, 2.0),
                                split * disp_scale,
                                soft_mip,
                                rim_shine * rim_scale.clamp(0.3, 2.0),
                                0.0,
                            )
                        } else {
                            (
                                bend_px * refract_scale,
                                split * disp_scale,
                                (soft_mip * blur_scale).clamp(0.0, 5.0),
                                rim_shine * rim_scale,
                                siri_amt * flow_scale,
                            )
                        };

                        let linear_io = site.in_layer || site.format.is_srgb() || !site.srgb_blend;
                        let u = GlassUniform {
                            rect_px: local_rect,
                            target_px: [
                                site.size[0].max(1) as f32,
                                site.size[1].max(1) as f32,
                                max_mip,
                                if linear_io { 1.0 } else { 0.0 },
                            ],
                            optics: [radius_px, depth_px, eff_bend, eff_split],
                            finish: [eff_soft, sat, gain, eff_rim],
                            tint,
                            meta: [
                                scale,
                                site.opacity.clamp(0.0, 1.0),
                                eff_siri,
                                variant as f32,
                            ],
                            siri_accent: [
                                siri.accent_srgb[0],
                                siri.accent_srgb[1],
                                siri.accent_srgb[2],
                                siri.drift,
                            ],
                            siri_secondary: [
                                siri.secondary_srgb[0],
                                siri.secondary_srgb[1],
                                siri.secondary_srgb[2],
                                siri.bands[3],
                            ],
                            siri_bands: [
                                siri.bands[0],
                                siri.bands[1],
                                siri.bands[2],
                                if has_real_backdrop { 1.0 } else { 0.0 },
                            ],
                            pointer_px,
                            flags: [light_mode, high_contrast, tint_scale, pulse],
                            neighbor_px,
                        };
                        let dyn_offset = (slot_slot as u64) * UNIFORM_STRIDE;
                        queue.write_buffer(&gpu.uniform_buf, dyn_offset, &uniform_bytes(&u));

                        pass.set_pipeline(&gpu.bank.glass_pipelines[&site.format]);
                        pass.set_bind_group(0, draw_bg_ref, &[dyn_offset as u32]);
                        pass.draw(0..4, 0..1);
                    }
                }
            },
        );
    }
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::*;
    use std::time::Instant;

    fn block_on_ready<F: std::future::Future>(fut: F) -> F::Output {
        use std::pin::pin;
        use std::task::{Context, Poll, Waker};
        let mut fut = pin!(fut);
        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);
        match fut.as_mut().poll(&mut cx) {
            Poll::Ready(out) => out,
            Poll::Pending => panic!("WARP adapter/device future unexpectedly pended"),
        }
    }

    fn warp_device() -> (wgpu::Device, wgpu::Queue) {
        rune::gpu::register_wgsl_compiler();
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = block_on_ready(instance.request_adapter(&wgpu::RequestAdapterOptions {
            force_fallback_adapter: true,
            ..Default::default()
        }))
        .expect("Windows WARP adapter must be available");
        block_on_ready(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("glisse-glass-wgsl-check"),
            ..Default::default()
        }))
        .expect("Windows WARP DX12 device must create")
    }

    #[test]
    fn glisse_glass_wgsl_compiles_to_dx12_pipelines() {
        let (device, _queue) = warp_device();
        let t_cold = Instant::now();
        let mut gpu = GpuState::new(&device);
        assert!(
            gpu.bank.shaders.is_dxbc(),
            "Windows DX12 glass compositor should compile and reuse precompiled DXBC shaders"
        );
        gpu.ensure_format(&device, wgpu::TextureFormat::Bgra8Unorm);
        gpu.ensure_format(&device, wgpu::TextureFormat::Bgra8UnormSrgb);
        gpu.ensure_format(&device, wgpu::TextureFormat::Rgba16Float);
        gpu.ensure_format(&device, wgpu::TextureFormat::Rgba8Unorm);
        let cold_ms = t_cold.elapsed().as_secs_f64() * 1e3;

        // Second GpuState (simulating relaunch or Desktop Overlay with DXBC already cached) must
        // build both formats rapidly without invoking FXC again.
        let t_warm = Instant::now();
        let mut gpu2 = GpuState::new(&device);
        assert!(gpu2.bank.shaders.is_dxbc());
        gpu2.ensure_format(&device, wgpu::TextureFormat::Bgra8Unorm);
        gpu2.ensure_format(&device, wgpu::TextureFormat::Rgba16Float);
        let warm_ms = t_warm.elapsed().as_secs_f64() * 1e3;
        eprintln!("glisse_glass DX12 pipeline build: first={cold_ms:.1}ms, warm_dxbc_2fmt={warm_ms:.1}ms");

        assert!(gpu.bank.mip_pipelines.contains_key(&wgpu::TextureFormat::Bgra8UnormSrgb));
        assert!(gpu.bank.glass_pipelines.contains_key(&wgpu::TextureFormat::Bgra8UnormSrgb));
        assert!(gpu.bank.glass_pipelines.contains_key(&wgpu::TextureFormat::Rgba16Float));
        assert!(
            gpu.bank.shaders.is_dxbc(),
            "DXBC pipelines must pass DX12 validation without falling back to WGSL"
        );
        assert!(
            warm_ms < 250.0,
            "warm DXBC 2-format pipeline build should stay well under 250ms (was {warm_ms:.1}ms)"
        );
    }

    #[test]
    fn glisse_dxbc_disk_cache_roundtrip_and_invalidation() {
        let fp = dxbc_cache::source_fingerprint(GLISSE_WGSL);
        let pack = dxbc_cache::get_or_build().expect("glisse_glass DXBC compile");
        let dir = std::env::temp_dir().join(format!("ktp-dxbc-cache-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("glisse_glass_current.dxbc");
        let stale = dir.join("glisse_glass_old.dxbc");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&stale, b"stale").unwrap();

        dxbc_cache::write_cache_file(&path, pack, &fp);
        assert!(!stale.exists(), "stale shader cache files should be pruned");
        let loaded = dxbc_cache::read_cache_file(&path, &fp).expect("cache roundtrip");
        assert_eq!(&loaded, pack);

        // Changed WGSL source must invalidate cache cleanly.
        let other_fp = dxbc_cache::source_fingerprint("// modified shader");
        assert!(dxbc_cache::read_cache_file(&path, &other_fp).is_none());

        // Corrupted payload must fail safely.
        std::fs::write(&path, b"PLGX\x01\x00\x00\x00corrupt").unwrap();
        assert!(dxbc_cache::read_cache_file(&path, &fp).is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn glisse_dxbc_pipelines_render_nonempty_glass_on_warp() {
        let (device, queue) = warp_device();
        let format = wgpu::TextureFormat::Bgra8Unorm;
        let mut gpu = GpuState::new(&device);
        gpu.ensure_format(&device, format);
        assert!(gpu.bank.shaders.is_dxbc());

        let (w, h) = (64u32, 64u32);
        let src_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("test-src"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let bgra: Vec<u8> = [220u8, 160, 80, 255].repeat((w * h) as usize);
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &src_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &bgra,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * 4),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        let src_view = src_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let dst_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("test-dst"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let dst_view = dst_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let (_, errs) = rune::gpu::health::with_error_scopes(&device, || {
            let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("test-glass-enc"),
            });
            let max_mip = gpu.build_mip_pyramid_into(&device, &mut enc, &src_view, [w, h], format, false);
            let u = GlassUniform {
                rect_px: [4.0, 4.0, 56.0, 56.0],
                target_px: [w as f32, h as f32, max_mip as f32, 0.0],
                optics: [14.0, 14.0, 12.0, 0.16],
                finish: [2.0, 1.5, 1.04, 0.40],
                tint: [0.07, 0.08, 0.11, 0.44],
                meta: [1.0, 1.0, 0.0, 6.0],
                siri_accent: [0.2, 0.6, 1.0, 0.0],
                siri_secondary: [0.7, 0.4, 1.0, 0.0],
                siri_bands: [0.0, 0.0, 0.0, 1.0],
                pointer_px: [0.0; 4],
                flags: [0.0, 0.0, 1.0, 0.0],
                neighbor_px: [0.0; 4],
            };
            queue.write_buffer(&gpu.uniform_buf, 0, &uniform_bytes(&u));
            {
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("test-glass-pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &dst_view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_pipeline(&gpu.bank.glass_pipelines[&format]);
                pass.set_bind_group(0, &gpu.pyramids[&format].draw_bg, &[0]);
                pass.draw(0..4, 0..1);
            }
            queue.submit(Some(enc.finish()));
            let _ = device.poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: None,
            });
        });
        assert!(
            errs.internal.is_none() && errs.memory.is_none() && errs.validation.is_none(),
            "DXBC glass draw pass must succeed with zero DX12 errors: {errs:?}"
        );
    }

    #[test]
    fn shared_glass_bank_reuses_pipelines_per_device_key_and_releases_cleanly() {
        let (device, _queue) = warp_device();
        let dev_key = DeviceKey::next();
        clear_shared_bank(Some(dev_key));
        assert!(take_shared_bank(dev_key).is_none());

        let mut bank = SharedGlassBank::new(&device);
        bank.ensure_format(&device, wgpu::TextureFormat::Bgra8Unorm);
        bank.ensure_format(&device, wgpu::TextureFormat::Rgba16Float);
        publish_shared_bank(dev_key, &bank);

        let reused = take_shared_bank(dev_key).expect("shared bank should serve same DeviceKey");
        assert!(reused.glass_pipelines.contains_key(&wgpu::TextureFormat::Bgra8Unorm));
        assert!(reused.glass_pipelines.contains_key(&wgpu::TextureFormat::Rgba16Float));

        // Different DeviceKey must not receive stale pipelines.
        let other_key = DeviceKey::next();
        assert!(take_shared_bank(other_key).is_none());

        // `clear_shared_bank` releases the cached pipelines for the lost/closed device.
        clear_shared_bank(Some(dev_key));
        assert!(take_shared_bank(dev_key).is_none());
    }

    #[test]
    fn neighbor_coupling_detects_adjacent_glass_and_ignores_nested() {
        // File capsule 8pt above dock -> strong upward light coupling on dock's top center edge.
        let dock = [100.0, 400.0, 700.0, 90.0];
        let capsule = [300.0, 356.0, 300.0, 36.0];
        let droplet = [420.0, 406.0, 26.0, 16.0];
        let siblings = [(1, dock), (2, capsule), (3, droplet)];
        let coupled = compute_neighbor_coupling(1, dock, &siblings, 1.0);
        assert!(coupled[2] > 0.5, "adjacent capsule 8pt above dock must couple: {coupled:?}");
        assert!((coupled[1] - 0.0).abs() < 0.5, "coupling point must sit on dock top edge: {coupled:?}");

        // Droplet is nested inside dock -> must NOT self-couple with dock.
        let nested_only = [(1, dock), (3, droplet)];
        let none = compute_neighbor_coupling(1, dock, &nested_only, 1.0);
        assert_eq!(none[2], 0.0);
    }

}
