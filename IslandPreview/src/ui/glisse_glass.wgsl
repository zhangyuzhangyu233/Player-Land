// Unified Apple Liquid Glass GPU Shader (WGSL) — v2 Precision Optical Engine
// Strictly aligned with:
//   - Apple WWDC25 Session 219 ("Meet Liquid Glass")
//   - Apple Developer Documentation ("Adopting Liquid Glass" & HIG "Materials" / "Accessibility")
//   - Kelvin Zhang's `0kzh/glisse` measurements of iOS 26.1 / macOS Tahoe `.glassEffect()`
//   - Player Land's iOS 27 Siri AI fiber-optic rim waveguide + Void-and-Glass obsidian profile
//
// Optical pipeline:
//   Pass 1 (`vs_mip` / `fs_mip`): 6-level hardware-filtered bilinear mipmap pyramid.
//   Pass 2 (`vs_glass` / `fs_glass`):
//     1. Continuous-curvature G2 bevel normals locked 1:1 to Rune's clip silhouette.
//     2. Convex-squircle Snell bevel refraction + 7-tap Gaussian chromatic dispersion
//        (and 1.15x dome magnification on transient `LensDroplet` active slider thumbs).
//     3. O(1) Adaptive Luminance + Environmental Color Spill + Light/Dark Mode + HIG Increase Contrast.
//     4. 3D Sculpted Lens Meniscus: outer Schlick-Fresnel diagonal specular rim + microscopic
//        2pt inner refractive depth trough + inner lensing caustic.
//     5. Interactive pointer-following rim glint & gel sheen + press energize + mutual optical
//        light-coupling between adjacent Liquid Glass surfaces (`< 28pt` proximity).
//     6. Optional 4-lobe iridescent iOS 27 Siri AI rim waveguide (`AudioDock` & `DesktopNotch`).

struct MipOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_mip(@builtin(vertex_index) vid: u32) -> MipOut {
    let x = select(-1.0, 3.0, vid == 1u);
    let y = select(-1.0, 3.0, vid == 2u);
    var out: MipOut;
    out.pos = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>((x + 1.0) * 0.5, (1.0 - y) * 0.5);
    return out;
}

@group(0) @binding(0) var mip_src: texture_2d<f32>;
@group(0) @binding(1) var mip_samp: sampler;

@fragment
fn fs_mip(in: MipOut) -> @location(0) vec4<f32> {
    let dims = max(vec2<f32>(textureDimensions(mip_src, 0)), vec2<f32>(1.0, 1.0));
    let h = vec2<f32>(0.5, 0.5) / dims;
    let a = textureSampleLevel(mip_src, mip_samp, in.uv + vec2<f32>(-h.x, -h.y), 0.0);
    let b = textureSampleLevel(mip_src, mip_samp, in.uv + vec2<f32>( h.x, -h.y), 0.0);
    let c = textureSampleLevel(mip_src, mip_samp, in.uv + vec2<f32>(-h.x,  h.y), 0.0);
    let d = textureSampleLevel(mip_src, mip_samp, in.uv + vec2<f32>( h.x,  h.y), 0.0);
    return (a + b + c + d) * 0.25;
}

// ---------------------------------------------------------------------------
// Pass 2: Apple Liquid Glass Optical Refraction + Adaptive Luminance + Specular
// ---------------------------------------------------------------------------

struct GlassUniform {
    // Physical pixels in current pass target: (x, y, w, h)
    rect_px: vec4<f32>,
    // Pass target size in physical pixels: (target_w, target_h, max_mip, linear_io)
    target_px: vec4<f32>,
    // (radius_px, depth_px, bend_px, split)
    optics: vec4<f32>,
    // (soft_mip, saturation, gain, rim_shine)
    finish: vec4<f32>,
    // Straight sRGB glass base tint (r, g, b, base_alpha)
    tint: vec4<f32>,
    // (scale_px_per_pt, opacity, siri_amount, variant_id)
    // variant_id: 0=Clear, 1=Island, 2=Regular, 3=AudioDock, 4=DesktopNotch, 5=LensDroplet
    meta: vec4<f32>,
    // Siri AI album accent sRGB (r, g, b, drift)
    siri_accent: vec4<f32>,
    // Siri AI album secondary sRGB (r, g, b, energy)
    siri_secondary: vec4<f32>,
    // (bass, mid, treble, has_backdrop)
    siri_bands: vec4<f32>,
    // Interactive pointer in element-local physical pixels: (ptr_x, ptr_y, ptr_active, energize)
    pointer_px: vec4<f32>,
    // (light_mode, high_contrast, tint_scale, music attack)
    flags: vec4<f32>,
    // Nearest adjacent Liquid Glass surface edge point in element-local px:
    // (nx_px, ny_px, couple_strength, 0.0)
    neighbor_px: vec4<f32>,
}

@group(0) @binding(0) var under_tex: texture_2d<f32>;
@group(0) @binding(1) var under_samp: sampler;
@group(0) @binding(2) var<uniform> u: GlassUniform;

struct GlassOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local_px: vec2<f32>,
}

@vertex
fn vs_glass(@builtin(vertex_index) vid: u32) -> GlassOut {
    // Triangle strip quad (4 vertices: 0=(0,0), 1=(1,0), 2=(0,1), 3=(1,1))
    let c = vec2<f32>(f32(vid & 1u), f32((vid >> 1u) & 1u));
    let margin = 2.0;
    let p_origin = u.rect_px.xy - vec2<f32>(margin, margin);
    let p_size = u.rect_px.zw + vec2<f32>(margin * 2.0, margin * 2.0);
    let pass_px = p_origin + c * p_size;

    let target_size = max(u.target_px.xy, vec2<f32>(1.0, 1.0));
    let ndc = vec2<f32>(
        (pass_px.x / target_size.x) * 2.0 - 1.0,
        1.0 - (pass_px.y / target_size.y) * 2.0,
    );
    var out: GlassOut;
    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.local_px = pass_px - u.rect_px.xy;
    return out;
}

fn lin_to_srgb1(x: f32) -> f32 {
    let v = max(x, 0.0);
    if v <= 0.0031308 {
        return v * 12.92;
    }
    return 1.055 * pow(v, 1.0 / 2.4) - 0.055;
}

fn srgb_to_lin1(x: f32) -> f32 {
    let v = max(x, 0.0);
    if v <= 0.04045 {
        return v / 12.92;
    }
    return pow((v + 0.055) / 1.055, 2.4);
}

fn lin_to_srgb(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(lin_to_srgb1(c.x), lin_to_srgb1(c.y), lin_to_srgb1(c.z));
}

fn srgb_to_lin(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(srgb_to_lin1(c.x), srgb_to_lin1(c.y), srgb_to_lin1(c.z));
}

fn luma709(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

fn decode_sample(raw: vec4<f32>, linear_io: bool) -> vec4<f32> {
    if !linear_io {
        return raw;
    }
    let a = clamp(raw.a, 0.0, 1.0);
    if a <= 1e-5 {
        return vec4<f32>(0.0);
    }
    let straight_lin = raw.rgb / a;
    return vec4<f32>(lin_to_srgb(straight_lin) * a, a);
}

fn encode_output(srgb_pm: vec4<f32>, linear_io: bool) -> vec4<f32> {
    if !linear_io {
        return srgb_pm;
    }
    let a = clamp(srgb_pm.a, 0.0, 1.0);
    if a <= 1e-5 {
        return vec4<f32>(0.0);
    }
    let straight_srgb = clamp(srgb_pm.rgb / a, vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(srgb_to_lin(straight_srgb) * a, a);
}

// 9-tap Gaussian read one mip finer so coarse frost levels never show blocky texels.
// Filters in the texture's native linear-light space and decodes to sRGB once at the end
// (9x fewer pow() instructions in both FXC compilation and runtime fragment shading).
fn sample_backdrop(local_point: vec2<f32>, level: f32) -> vec4<f32> {
    let span = max(u.target_px.xy, vec2<f32>(1.0, 1.0));
    let max_mip = u.target_px.z;
    let linear_io = u.target_px.w > 0.5;
    let uv = clamp((u.rect_px.xy + local_point) / span, vec2<f32>(0.001), vec2<f32>(0.999));
    let clamped_lvl = clamp(level, 0.0, max_mip);
    if clamped_lvl < 0.45 {
        return decode_sample(textureSampleLevel(under_tex, under_samp, uv, clamped_lvl), linear_io);
    }
    let finer = clamp(clamped_lvl - 1.0, 0.0, max_mip);
    let step_uv = exp2(finer) / span;
    var sum = textureSampleLevel(under_tex, under_samp, uv, finer) * 4.0;
    sum += (textureSampleLevel(under_tex, under_samp, uv + vec2<f32>(step_uv.x, 0.0), finer)
          + textureSampleLevel(under_tex, under_samp, uv - vec2<f32>(step_uv.x, 0.0), finer)
          + textureSampleLevel(under_tex, under_samp, uv + vec2<f32>(0.0, step_uv.y), finer)
          + textureSampleLevel(under_tex, under_samp, uv - vec2<f32>(0.0, step_uv.y), finer)) * 2.0;
    sum += textureSampleLevel(under_tex, under_samp, uv + step_uv, finer)
         + textureSampleLevel(under_tex, under_samp, uv - step_uv, finer)
         + textureSampleLevel(under_tex, under_samp, uv + vec2<f32>(step_uv.x, -step_uv.y), finer)
         + textureSampleLevel(under_tex, under_samp, uv + vec2<f32>(-step_uv.x, step_uv.y), finer);
    return decode_sample(sum * 0.0625, linear_io);
}

// Fast single-tap ambient sample from the coarsest mip for O(1) adaptive luminance & color spill.
fn sample_ambient(local_point: vec2<f32>) -> vec4<f32> {
    let span = max(u.target_px.xy, vec2<f32>(1.0, 1.0));
    let max_mip = u.target_px.z;
    let linear_io = u.target_px.w > 0.5;
    let uv = clamp((u.rect_px.xy + local_point) / span, vec2<f32>(0.002), vec2<f32>(0.998));
    return decode_sample(textureSampleLevel(under_tex, under_samp, uv, max_mip), linear_io);
}

fn sd_rbox(from: vec2<f32>, half_sz: vec2<f32>, r: f32) -> f32 {
    let q = abs(from) - half_sz + vec2<f32>(r, r);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

// Smooth G2-like continuous-curvature outward normal that eliminates tangent kinks where
// straight edges meet rounded corners, while staying geometrically exact on semicircular pills.
fn rbox_smooth_normal(from: vec2<f32>, half_sz: vec2<f32>, r: f32, squircle_k: f32) -> vec2<f32> {
    let q = abs(from) - half_sz + vec2<f32>(r, r);
    let sx = select(-1.0, 1.0, from.x >= 0.0);
    let sy = select(-1.0, 1.0, from.y >= 0.0);
    if q.x > 0.0 && q.y > 0.0 {
        let p = 1.0 + 0.16 * squircle_k;
        let qp = vec2<f32>(pow(max(q.x, 1e-5), p), pow(max(q.y, 1e-5), p));
        return vec2<f32>(sx, sy) * normalize(max(qp, vec2<f32>(1e-5)));
    }
    let diff = q.x - q.y;
    let blend = smoothstep(-2.0, 2.0, diff);
    let n_edge = normalize(vec2<f32>(sx * blend, sy * (1.0 - blend)) + vec2<f32>(1e-5));
    if max(q.x, q.y) > -2.0 && min(q.x, q.y) > -2.0 {
        return n_edge;
    }
    if q.x > q.y {
        return vec2<f32>(sx, 0.0);
    }
    return vec2<f32>(0.0, sy);
}

fn pool(uv: vec2<f32>, x: f32, y: f32, rx: f32, ry: f32) -> f32 {
    let q = (uv - vec2<f32>(x, y)) / vec2<f32>(rx, ry);
    return exp2(-dot(q, q));
}

@fragment
fn fs_glass(in: GlassOut) -> @location(0) vec4<f32> {
    let size = max(u.rect_px.zw, vec2<f32>(2.0, 2.0));
    let half_sz = size * 0.5;
    let point = in.local_px;
    let from = point - half_sz;
    let uv = clamp(point / size, vec2<f32>(0.0), vec2<f32>(1.0));

    let max_r = min(half_sz.x, half_sz.y);
    let radius = clamp(u.optics.x, 0.0, max_r);
    let edge = sd_rbox(from, half_sz, radius);

    // Sub-pixel edge coverage (1px antialiased boundary).
    let shape_cov = clamp(0.5 - edge, 0.0, 1.0);
    if shape_cov <= 0.0 {
        return vec4<f32>(0.0);
    }

    let depth = max(u.optics.y, 0.5);
    let bend = u.optics.z;
    let split = u.optics.w;
    let soft = u.finish.x;
    let saturation = u.finish.y;
    let gain = u.finish.z;
    let base_rim_shine = u.finish.w;
    let scale = max(u.meta.x, 1.0);
    let slot_opacity = clamp(u.meta.y, 0.0, 1.0);
    let siri_amount = u.meta.z;
    let variant = i32(round(u.meta.w));
    let has_backdrop = u.siri_bands.w > 0.5;
    let linear_io = u.target_px.w > 0.5;
    let light_mode = u.flags.x > 0.5;
    let high_contrast = clamp(u.flags.y, 0.0, 1.0);

    let inside_pt = max(0.0, -edge) / scale;
    let height_pt = size.y / scale;
    let is_pill = smoothstep(0.84, 0.99, radius / max(max_r, 1.0));
    let squircle_k = 1.0 - is_pill;

    // Smooth corner turning radius (`turn = max(radius, depth)`) eliminates diagonal miter creases.
    let turn = clamp(max(radius * (1.0 + 0.14 * squircle_k), depth), radius, max_r);
    let out_dir = rbox_smooth_normal(from, half_sz, turn, squircle_k);
    let n = rbox_smooth_normal(from, half_sz, radius, squircle_k);

    // -----------------------------------------------------------------------
    // 1. Apple Convex-Squircle Snell Bevel Refraction + 7-Tap Chromatic Dispersion
    // -----------------------------------------------------------------------
    var shown: vec4<f32>;
    var bg_luma: f32 = 0.16;
    var env_chroma = vec3<f32>(0.0);
    var refract_luma: f32 = 0.0;

    if has_backdrop {
        let x = clamp(-edge / depth, 0.0, 1.0);
        // Convex-squircle Snell profile: steep refractive pull along the curved outer bevel,
        // tapering smoothly with zero slope to exact 0.0 distortion in the flat text interior.
        let circ_pull = 1.0 - sqrt(max(0.0, (2.0 - x) * x));
        let quartic_pull = pow(1.0 - x, 2.55);
        let pull = bend * mix(circ_pull, quartic_pull, 0.40);

        // Variant 5 (`LensDroplet`: active seek slider knob) acts as a true convex magnifying
        // water droplet (`1.16x` dome magnification over the seek track right underneath!).
        var base = half_sz + from - out_dir * pull;
        if variant == 5 {
            let dome_zoom = 1.16;
            base = half_sz + from / dome_zoom - out_dir * (pull * 0.72);
        }
        let spread = out_dir * pull * split;

        if dot(spread, spread) < 0.04 {
            shown = sample_backdrop(base, soft);
        } else {
            let wide = max(soft, log2(max(length(spread) / 3.0, 1.0)));
            let a = sample_backdrop(base + spread, wide);
            let b = sample_backdrop(base + spread * 0.6667, wide);
            let c = sample_backdrop(base + spread * 0.3333, wide);
            let d = sample_backdrop(base, wide);
            let e = sample_backdrop(base - spread * 0.3333, wide);
            let f = sample_backdrop(base - spread * 0.6667, wide);
            let g = sample_backdrop(base - spread, wide);
            shown = vec4<f32>(
                (a.r + b.r * 0.6667 + c.r * 0.3333) * 0.5,
                (b.g * 0.3333 + c.g * 0.6667 + d.g + e.g * 0.6667 + f.g * 0.3333) / 3.0,
                (e.b * 0.3333 + f.b * 0.6667 + g.b) * 0.5,
                (a.a + b.a + c.a + d.a + e.a + f.a + g.a) / 7.0,
            );
        }

        // O(1) Ambient Luminance & Environmental Color Spill from the coarsest mip level.
        let env_local = sample_ambient(point);
        let env_center = sample_ambient(half_sz);
        let env = mix(env_center, env_local, 0.58);
        let env_straight = env.rgb / max(env.a, 0.001);
        bg_luma = luma709(env_straight);
        env_chroma = clamp(env_straight - vec3<f32>(bg_luma), vec3<f32>(0.0), vec3<f32>(0.65));

        let shown_straight = shown.rgb / max(shown.a, 0.001);
        refract_luma = luma709(shown_straight);

        // Brightness gain + Rec.709 optical vibrance boost (zero milky grey wash-out!).
        shown = vec4<f32>(min(shown.rgb * gain, vec3<f32>(shown.a)), shown.a);
        let grey = luma709(shown.rgb);
        let sat_rgb = clamp(mix(vec3<f32>(grey), shown.rgb, saturation), vec3<f32>(0.0), vec3<f32>(shown.a));
        shown = vec4<f32>(sat_rgb, shown.a);

        // Real-Time Adaptive Luminance & Light/Dark Mode (Apple HIG Spec),
        // modulated by user `tint_scale` (`u.flags.z`, exact 1.0 at default!).
        let bright_bg = smoothstep(0.32, 0.78, bg_luma);
        let dark_bg = 1.0 - smoothstep(0.06, 0.28, bg_luma);
        let tint_scale = clamp(u.flags.z, 0.30, 1.60);

        var tint_rgb = u.tint.rgb;
        var tint_a = u.tint.a;

        if light_mode && variant == 2 {
            tint_rgb = vec3<f32>(0.978, 0.982, 0.990);
            tint_a = clamp((0.66 + 0.10 * dark_bg + 0.12 * high_contrast) * mix(1.0, tint_scale, 0.48), 0.44, 0.94);
        } else if light_mode && variant == 6 {
            tint_rgb = vec3<f32>(0.974, 0.976, 0.986);
            tint_a = clamp((0.56 + 0.12 * dark_bg + 0.14 * high_contrast) * mix(1.0, tint_scale, 0.55), 0.34, 0.90);
        } else if variant == 6 {
            tint_a = clamp((u.tint.a - 0.06 * dark_bg + 0.22 * bright_bg + 0.14 * high_contrast) * tint_scale, 0.18, 0.88);
        } else if variant == 0 {
            tint_a = clamp((u.tint.a - 0.10 * dark_bg + 0.25 * bright_bg + 0.12 * high_contrast) * tint_scale, 0.06, 0.80);
        } else if variant == 1 {
            tint_a = clamp((u.tint.a - 0.12 * dark_bg + 0.22 * bright_bg + 0.12 * high_contrast) * tint_scale, 0.10, 0.85);
        } else if variant == 2 {
            tint_a = clamp((u.tint.a - 0.08 * dark_bg + 0.14 * bright_bg + 0.12 * high_contrast) * tint_scale, 0.22, 0.92);
        } else if variant == 3 {
            let expand_t = clamp((height_pt - 40.0) / 52.0, 0.0, 1.0);
            let top_anchor = 1.0 - smoothstep(0.0, mix(0.72, 0.50, expand_t), uv.y);
            tint_rgb = mix(vec3<f32>(0.068, 0.078, 0.108), vec3<f32>(0.032, 0.036, 0.052), top_anchor);
            tint_a = clamp(
                (u.tint.a + 0.14 * top_anchor - 0.09 * dark_bg + 0.20 * bright_bg + 0.10 * high_contrast) * tint_scale,
                0.14,
                0.88,
            );
        } else if variant == 4 {
            let expand_t = clamp((height_pt - 40.0) / 118.0, 0.0, 1.0);
            let top_void = 1.0 - smoothstep(0.0, mix(0.76, 0.44, expand_t), uv.y);
            let mid_veil = 1.0 - smoothstep(0.32, 0.96, uv.y);
            tint_rgb = mix(
                vec3<f32>(0.076, 0.086, 0.118),
                vec3<f32>(0.026, 0.030, 0.044),
                smoothstep(0.78, 0.08, uv.y),
            );
            let base_desktop_a = mix(0.46, 0.40, expand_t)
                + mix(0.18, 0.26, expand_t) * top_void
                + 0.06 * expand_t * mid_veil;
            let raw_a = base_desktop_a - 0.08 * dark_bg + 0.24 * bright_bg + 0.10 * high_contrast;
            // Scale lower transparency strongly while keeping top obsidian legible.
            let local_tint_scale = mix(tint_scale, mix(1.0, tint_scale, 0.55), top_void);
            tint_a = clamp(raw_a * local_tint_scale, 0.14, 0.94);
        } else if variant == 5 {
            tint_rgb = vec3<f32>(0.96, 0.98, 1.0);
            tint_a = clamp(0.09 + 0.06 * dark_bg + 0.06 * high_contrast, 0.06, 0.22);
        }

        let tint_pm = vec4<f32>(tint_rgb * tint_a, tint_a);
        shown = shown * (1.0 - tint_a) + tint_pm;

        // Subtle Environmental Color Spill into the curved outer 0..18pt bevel (WWDC25).
        let spill_env = exp(-inside_pt / 11.0) * (1.0 - 0.45 * smoothstep(0.55, 0.95, bg_luma));
        let spill_strength = select(select(0.15, 0.07, variant == 5), 0.08, light_mode);
        shown = vec4<f32>(
            clamp(shown.rgb + env_chroma * spill_env * spill_strength * shown.a, vec3<f32>(0.0), vec3<f32>(shown.a)),
            shown.a,
        );
    } else if light_mode && (variant == 2 || variant == 6) {
        let body_a = clamp(0.92 + 0.06 * high_contrast, 0.90, 0.98);
        let body_rgb = vec3<f32>(0.975, 0.970, 0.956);
        shown = vec4<f32>(body_rgb * body_a, body_a);
    } else {
        // Synthesized Void-and-Glass crystal fallback (headless tests / capture warmup).
        let expand_t = clamp((height_pt - 40.0) / 118.0, 0.0, 1.0);
        let top_void = 1.0 - smoothstep(0.0, mix(0.82, 0.44, expand_t), uv.y);
        let mid_veil = 1.0 - smoothstep(0.34, 0.96, uv.y);
        let body_a = clamp(
            mix(0.78 + 0.10 * top_void, 0.70 + 0.09 * mid_veil + 0.14 * top_void, expand_t)
                + 0.08 * high_contrast,
            0.0,
            0.96,
        );
        let body_rgb = mix(
            vec3<f32>(0.080, 0.090, 0.122),
            vec3<f32>(0.028, 0.032, 0.045),
            smoothstep(0.76, 0.10, uv.y),
        );
        shown = vec4<f32>(body_rgb * body_a, body_a);
    }

    // 3D Sculpted Optical Meniscus:
    // - Subtle overhead glass dome sheen (`-n.y`)
    // - Microscopic 2pt inner refractive depth trough right inside the outer rim (`inside_pt ~ 2.2pt`)
    //   which creates true thick-lens contrast separation beside the bright specular edge!
    let dome_sheen = exp(-inside_pt / 8.5) * max(0.0, -n.y) * select(0.034, 0.085, variant == 5);
    let bottom_ground = exp(-inside_pt / 6.0) * max(0.0, n.y) * 0.026;
    let meniscus_trough = exp(-pow((inside_pt - 2.35) / 1.35, 2.0))
        * select(0.062, 0.032, light_mode)
        * select(1.0, 0.55, variant == 5);
    shown = vec4<f32>(
        clamp(
            shown.rgb + vec3<f32>(dome_sheen - bottom_ground - meniscus_trough) * shown.a,
            vec3<f32>(0.0),
            vec3<f32>(shown.a),
        ),
        shown.a,
    );

    // -----------------------------------------------------------------------
    // 3. Audio-reactive light along the lower glass edge
    // -----------------------------------------------------------------------
    if siri_amount > 0.01 {
        let accent = u.siri_accent.rgb;
        let drift = u.siri_accent.w;
        let secondary = u.siri_secondary.rgb;
        let energy = u.siri_secondary.w;
        let bass = u.siri_bands.x;
        let mid = u.siri_bands.y;
        let treble = u.siri_bands.z;
        let pulse = u.flags.w;

        let s = sin(drift);
        let c = cos(drift);
        let s2 = sin(drift * 1.35 + 1.4);
        let c_rose = mix(vec3<f32>(1.0, 0.32, 0.64), accent, 0.35);
        let c_violet = mix(vec3<f32>(0.62, 0.34, 1.0), secondary, 0.34);
        let c_cyan = mix(vec3<f32>(0.18, 0.80, 1.0), accent, 0.27);
        let c_acc = accent;

        let p1 = pool(uv, 0.10 + 0.09 * s, 1.02 - 0.08 * bass, 0.28, 0.36 + 0.14 * bass);
        let p2 = pool(uv, 0.37 - 0.11 * c, 1.06 - 0.08 * mid, 0.30, 0.34 + 0.14 * mid);
        let p3 = pool(uv, 0.65 + 0.10 * c, 1.06 - 0.08 * mid, 0.30, 0.34 + 0.14 * treble);
        let p4 = pool(uv, 0.90 - 0.09 * s2, 1.02 - 0.08 * treble, 0.28, 0.36 + 0.16 * treble);

        let w1 = p1 * (0.42 + 0.62 * bass);
        let w2 = p2 * (0.36 + 0.56 * mid);
        let w3 = p3 * (0.36 + 0.56 * mid);
        let w4 = p4 * (0.42 + 0.64 * treble);
        let wsum = max(0.001, w1 + w2 + w3 + w4);
        let siri_col = (c_rose * w1 + c_acc * w2 + c_violet * w3 + c_cyan * w4) / wsum;
        let lobe_intensity = clamp((w1 + w2 + w3 + w4) * 0.86, 0.0, 1.38);

        let expand_t = clamp((height_pt - 40.0) / 118.0, 0.0, 1.0);
        let rim_core = 0.66 * exp(-inside_pt / 2.5);
        let rim_halo = 0.34 * exp(-inside_pt / 10.5);
        let rim_envelope = smoothstep(mix(0.02, 0.12, expand_t), 0.72, uv.y)
            + 0.36 * pow(abs(n.x), 1.6) * smoothstep(0.0, 0.55, uv.y);
        let rim_wave = (rim_core + rim_halo)
            * clamp(rim_envelope, 0.0, 1.0)
            * (0.48 + 0.44 * lobe_intensity)
            * (0.86 + 0.34 * energy);
        let soft_caustic = min(
            0.16,
            lobe_intensity * smoothstep(mix(0.32, 0.56, expand_t), 1.0, uv.y) * 0.16 * (0.82 + 0.36 * energy),
        );
        let siri_k = clamp((rim_wave + soft_caustic) * siri_amount, 0.0, 0.86);
        let lifted_col = clamp(siri_col + vec3<f32>(rim_core * 0.22), vec3<f32>(0.0), vec3<f32>(1.0));
        let base = clamp(shown.rgb + lifted_col * siri_k * shown.a, vec3<f32>(0.0), vec3<f32>(shown.a));
        // Keep the existing colour field and glass at rest. On a transient,
        // lift the inner halo only where the backdrop leaves room for it.
        let response = pulse * siri_amount * smoothstep(0.38, 0.94, uv.y)
            * exp(-inside_pt / mix(10.0, 17.0, expand_t)) * (0.46 + 0.32 * lobe_intensity);
        let halo = (vec3<f32>(shown.a) - base) * siri_col * min(response, 0.86);
        shown = vec4<f32>(base + halo, shown.a);
    }

    // -----------------------------------------------------------------------
    // 4. Interactive Pointer-Following Specular + Adjacent Glass Light-Coupling
    // -----------------------------------------------------------------------
    let ptr_active = clamp(u.pointer_px.z, 0.0, 1.0);
    let energize = clamp(u.pointer_px.w, 0.0, 1.0);
    var ptr_rim_boost = 0.0;
    if ptr_active > 0.01 {
        let d_ptr_pt = (point - u.pointer_px.xy) / scale;
        let dist_pt = length(d_ptr_pt);
        ptr_rim_boost = exp(-dist_pt / 50.0) * exp(-inside_pt / 2.4) * (0.24 + 0.08 * energize) * ptr_active;
        let gel_sheen = exp(-(dist_pt * dist_pt) / (70.0 * 70.0))
            * (0.055 + 0.038 * energize)
            * ptr_active
            * select(1.0, 0.45, light_mode);
        shown = vec4<f32>(
            clamp(shown.rgb + vec3<f32>(gel_sheen) * shown.a, vec3<f32>(0.0), vec3<f32>(shown.a)),
            shown.a,
        );
    }

    // Mutual optical light-coupling between adjacent Liquid Glass panes (`< 28pt` gap):
    // facing bevels subtly catch reflected light from their sibling glass pane.
    var neighbor_rim_boost = 0.0;
    let couple = clamp(u.neighbor_px.z, 0.0, 1.0);
    if couple > 0.01 {
        let d_nb_pt = length((point - u.neighbor_px.xy) / scale);
        neighbor_rim_boost = exp(-d_nb_pt / 42.0) * exp(-inside_pt / 2.8) * 0.14 * couple;
    }

    // -----------------------------------------------------------------------
    // 5. Schlick-Fresnel Sculpted iOS 26.1 `.glassEffect()` Specular Rim
    // -----------------------------------------------------------------------
    // Corner curvature boost: corners (`|nx| * |ny| > 0`) catch sharper grazing Fresnel light!
    let corner_fresnel = 1.0 + 0.24 * pow(abs(n.x * n.y) * 2.0, 1.3);
    let rim_shine = base_rim_shine
        * corner_fresnel
        * (1.0 + 0.18 * energize + 0.14 * (1.0 - smoothstep(0.08, 0.35, bg_luma)) + 0.22 * high_contrast);
    let rim_width = select(1.26, 1.52, variant == 5);
    let facing = abs(n.x + n.y);
    let along = inside_pt / (rim_width * sqrt(max(1.0, facing)));
    let is_echo = select(1.0, 0.76, (n.x + n.y) > 0.0);
    let dir_weight = is_echo * pow(min(1.0, facing), 1.42);
    var rim_light = 0.0;
    if along < 1.0 {
        rim_light = rim_shine * dir_weight * (1.0 - pow(along, 1.5));
    }
    let bevel_glow = rim_shine * 0.28 * dir_weight * exp(-inside_pt / 2.6) * clamp(1.0 - inside_pt / 8.0, 0.0, 1.0);
    let inner_caustic = clamp(refract_luma * 0.16, 0.0, 0.15)
        * exp(-inside_pt / 3.0)
        * (0.35 + 0.65 * dir_weight)
        * select(0.0, 1.0, has_backdrop);
    let lit = max(rim_light, bevel_glow) + inner_caustic + ptr_rim_boost + neighbor_rim_boost;

    if light_mode {
        // Light Liquid Glass: luminous white bevel specular + crisp subtle dark outer definition
        // so the glass reads cleanly against bright surfaces and obeys Increase Contrast.
        let white_rim = clamp(lit * 1.15, 0.0, 0.85);
        shown = shown * (1.0 - white_rim) + vec4<f32>(white_rim);
        let dark_hair = (0.11 + 0.16 * high_contrast)
            * (1.0 - smoothstep(0.35, 0.95, inside_pt))
            * (1.0 - min(white_rim * 0.65, 0.65));
        shown = vec4<f32>(
            clamp(shown.rgb * (1.0 - dark_hair), vec3<f32>(0.0), vec3<f32>(shown.a)),
            shown.a,
        );
    } else {
        let edge_hairline = (0.095 + 0.14 * high_contrast)
            * (1.0 - smoothstep(0.35, 0.90, inside_pt))
            * (1.0 - min(lit, 1.0));
        let rim_add = clamp(lit + edge_hairline, 0.0, 0.82);
        shown = shown * (1.0 - rim_add) + vec4<f32>(rim_add);
    }

    let out_pm = shown * (shape_cov * slot_opacity);
    return encode_output(out_pm, linear_io);
}
