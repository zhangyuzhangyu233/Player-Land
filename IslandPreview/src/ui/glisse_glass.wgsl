// Player Land glass pass. Keep the uniform layout in sync with glass_compositor.rs.
// The shared mip pyramid supplies both the refraction and the tint behind text.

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
    // variant_id: 0=Clear, 1=Island, 2=Regular, 3=AudioDock, 4=DesktopNotch, 5=LensDroplet, 6=ModalSheet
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

// Fast 5-tap rotated diamond filter for outer-bevel chromatic dispersion (cuts per-pixel
// dispersion texture bandwidth by 76% vs 7x9 taps while keeping prismatic edges razor-crisp).
fn sample_backdrop_5tap(local_point: vec2<f32>, level: f32) -> vec4<f32> {
    let span = max(u.target_px.xy, vec2<f32>(1.0, 1.0));
    let max_mip = u.target_px.z;
    let linear_io = u.target_px.w > 0.5;
    let uv = clamp((u.rect_px.xy + local_point) / span, vec2<f32>(0.001), vec2<f32>(0.999));
    let clamped_lvl = clamp(level, 0.0, max_mip);
    if clamped_lvl < 0.45 {
        return decode_sample(textureSampleLevel(under_tex, under_samp, uv, clamped_lvl), linear_io);
    }
    let finer = clamp(clamped_lvl - 0.85, 0.0, max_mip);
    let step_uv = exp2(finer) * 0.72 / span;
    var sum = textureSampleLevel(under_tex, under_samp, uv, finer) * 2.0;
    sum += textureSampleLevel(under_tex, under_samp, uv + step_uv, finer)
         + textureSampleLevel(under_tex, under_samp, uv - step_uv, finer)
         + textureSampleLevel(under_tex, under_samp, uv + vec2<f32>(step_uv.x, -step_uv.y), finer)
         + textureSampleLevel(under_tex, under_samp, uv + vec2<f32>(-step_uv.x, step_uv.y), finer);
    return decode_sample(sum * (1.0 / 6.0), linear_io);
}

// Fast single-tap ambient sample from the coarsest mip for O(1) adaptive luminance & color spill.
fn sample_ambient(local_point: vec2<f32>) -> vec4<f32> {
    let span = max(u.target_px.xy, vec2<f32>(1.0, 1.0));
    let max_mip = u.target_px.z;
    let linear_io = u.target_px.w > 0.5;
    let uv = clamp((u.rect_px.xy + local_point) / span, vec2<f32>(0.002), vec2<f32>(0.998));
    return decode_sample(textureSampleLevel(under_tex, under_samp, uv, max_mip), linear_io);
}

// True Apple continuous-curvature superellipse SDF (G2 melted-ice corners on rounded rects,
// smoothly collapsing to exact circular arcs on capsules/circles when `squircle_k == 0`).
// Normalized by `m = max(qp.x, qp.y)` to guarantee zero `pow(0)` NaNs on D3D12 FXC SM 5.1.
fn sd_superellipse_box(from: vec2<f32>, half_sz: vec2<f32>, r: f32, squircle_k: f32) -> f32 {
    let max_r = min(half_sz.x, half_sz.y);
    let r_eff = min(r * (1.0 + 0.16 * squircle_k), max_r);
    let q = abs(from) - half_sz + vec2<f32>(r_eff, r_eff);
    let qp = max(q, vec2<f32>(0.0));
    if qp.x <= 1e-5 && qp.y <= 1e-5 {
        return max(q.x, q.y) - r_eff;
    }
    let m = max(qp.x, qp.y);
    let u_n = qp / m;
    let p = 2.0 + 0.56 * squircle_k;
    let ax = select(0.0, pow(u_n.x, p), u_n.x > 1e-5);
    let ay = select(0.0, pow(u_n.y, p), u_n.y > 1e-5);
    let outer = m * pow(ax + ay, 1.0 / p);
    return outer - r_eff;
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

@fragment
fn fs_glass(in: GlassOut) -> @location(0) vec4<f32> {
    let size = max(u.rect_px.zw, vec2<f32>(2.0, 2.0));
    let half_sz = size * 0.5;
    let point = in.local_px;
    let from = point - half_sz;
    let uv = clamp(point / size, vec2<f32>(0.0), vec2<f32>(1.0));

    let max_r = min(half_sz.x, half_sz.y);
    let radius = clamp(u.optics.x, 0.0, max_r);
    let is_pill = smoothstep(0.84, 0.99, radius / max(max_r, 1.0));
    let squircle_k = 1.0 - is_pill;
    let edge = sd_superellipse_box(from, half_sz, radius, squircle_k);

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

        // Pure seamless optical micro-blur across the entire glass body (no inner frosted
        // rectangle or inside_pt step change). On AudioDock (3) & DesktopNotch (4), keep a
        // smooth vertical gradient so the translucent lower glass softens desktop text cleanly.
        var local_soft = soft;
        if variant == 3 || variant == 4 {
            local_soft *= mix(0.82, 1.08, smoothstep(0.24, 0.72, uv.y));
        }

        if dot(spread, spread) < 0.06 {
            shown = sample_backdrop(base, local_soft);
        } else {
            // Crisp 3-channel optical chromatic dispersion (15 taps vs 63 taps):
            // sharper crown-glass bevel lensing + 76% lower texture bandwidth.
            let wide = max(local_soft * 0.90, log2(max(length(spread) / 3.2, 1.0)));
            let c_r = sample_backdrop_5tap(base + spread * 0.92, wide);
            let c_g = sample_backdrop_5tap(base, wide);
            let c_b = sample_backdrop_5tap(base - spread * 0.92, wide);
            shown = vec4<f32>(
                mix(c_r.r, c_g.r, 0.16),
                c_g.g,
                mix(c_b.b, c_g.b, 0.16),
                (c_r.a + c_g.a * 2.0 + c_b.a) * 0.25,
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

        // Uniform optical color transmission across the whole glass piece (no inside_pt split).
        let sheet = variant == 2 || variant == 6;
        let eff_sat = select(saturation, 1.08, sheet);
        shown = vec4<f32>(min(shown.rgb * gain, vec3<f32>(shown.a)), shown.a);
        let grey = luma709(shown.rgb);
        let sat_rgb = clamp(mix(vec3<f32>(grey), shown.rgb, eff_sat), vec3<f32>(0.0), vec3<f32>(shown.a));
        shown = vec4<f32>(sat_rgb, shown.a);

        // Real-Time Adaptive Luminance & Light/Dark Mode (macOS 26 Tahoe translucent frosted
        // glass with smoked-obsidian dark tint), modulated by `tint_scale`.
        let bright_bg = smoothstep(0.32, 0.78, bg_luma);
        let dark_bg = 1.0 - smoothstep(0.06, 0.28, bg_luma);
        let tint_scale = clamp(u.flags.z, 0.30, 1.60);

        var tint_rgb = u.tint.rgb;
        var tint_a = u.tint.a;

        if sheet {
            // Single-piece macOS translucent glass right to the specular bevel (zero inner slab):
            // Light mode keeps airy readable white frost; dark mode uses smoked obsidian `#07090d`.
            let behind = mix(bg_luma, refract_luma, 0.56);
            let large = variant == 6;
            let opacity = mix(1.0, tint_scale, 0.55);
            if light_mode {
                tint_rgb = vec3<f32>(0.986, 0.991, 0.998);
                let shade = 1.0 - smoothstep(0.16, 0.94, behind);
                let base_a = select(0.54, 0.48, large);
                tint_a = base_a + 0.28 * shade;
                tint_a = clamp(tint_a * opacity + 0.20 * high_contrast, 0.24, 0.94);
            } else {
                tint_rgb = mix(vec3<f32>(0.028, 0.035, 0.050), u.tint.rgb, smoothstep(0.0, 0.92, uv.y));
                let tall_bias = select(0.0, smoothstep(76.0, 180.0, height_pt) * 0.04, large);
                tint_a = u.tint.a + tall_bias + 0.36 * smoothstep(0.16, 0.84, behind);
                tint_a = clamp(tint_a * opacity + 0.22 * high_contrast, 0.18, 0.90);
            }
        } else if variant == 0 {
            tint_a = clamp((u.tint.a - 0.08 * dark_bg + 0.22 * bright_bg + 0.14 * high_contrast) * tint_scale, 0.05, 0.76);
        } else if variant == 1 {
            // Seamless smoked obsidian dock right to the outer rim (no bright 10pt outer band).
            let under_text = smoothstep(0.14, 0.84, mix(bg_luma, refract_luma, 0.48));
            tint_rgb = vec3<f32>(0.024, 0.030, 0.044);
            tint_a = clamp((u.tint.a + 0.08 + 0.28 * under_text) * tint_scale + 0.18 * high_contrast, 0.16, 0.84);
        } else if variant == 3 {
            // In-app AudioDock & Home mini music island: pure obsidian top -> clear sunglasses glass.
            let expand_t = clamp((height_pt - 40.0) / 52.0, 0.0, 1.0);
            let anchor_len = mix(0.26, 0.34, expand_t);
            let feather_len = mix(0.56, 0.44, expand_t);
            let u_f = clamp((uv.y - anchor_len) / max(feather_len, 0.01), 0.0, 1.0);
            let hermite = u_f * u_f * (3.0 - 2.0 * u_f);
            let top_void = pow(1.0 - hermite, 1.70);
            tint_rgb = mix(
                vec3<f32>(0.018, 0.020, 0.028),
                vec3<f32>(0.002, 0.003, 0.005),
                top_void,
            );
            let floor_a = mix(0.24, 0.18, expand_t) - 0.03 * dark_bg + 0.12 * bright_bg + 0.12 * high_contrast;
            let top_a = mix(0.92, 0.96, expand_t) + 0.03 * high_contrast;
            let raw_a = mix(floor_a, top_a, top_void);
            let local_tint_scale = mix(tint_scale, mix(1.0, tint_scale, 0.35), top_void);
            tint_a = clamp(raw_a * local_tint_scale, 0.12, 0.98);
        } else if variant == 4 {
            // Floating Desktop Music Island — Exact Douasa Liquid-Glass-Design-Spec §2.4 & §6.2:
            //   Layer 1 underneath: TRUE `.glassEffect(.clear)` crystal lens (zero frosted fog!)
            //   Layer 2 on top: pure #000000 obsidian top feathering via smooth Hermite^1.70 curve
            //   down to crisp designer-sunglasses floor (`0.18` dark / `0.29` pure white) so
            //   underlying text & UI lines refract with crystal clarity while white controls pop!
            let expand_t = clamp((height_pt - 40.0) / 118.0, 0.0, 1.0);
            let anchor_len = mix(0.24, 0.34, expand_t);
            let feather_len = mix(0.54, 0.42, expand_t);
            let u_f = clamp((uv.y - anchor_len) / max(feather_len, 0.01), 0.0, 1.0);
            let hermite = u_f * u_f * (3.0 - 2.0 * u_f);
            let top_void = pow(1.0 - hermite, 1.70);
            tint_rgb = mix(
                vec3<f32>(0.014, 0.016, 0.022),
                vec3<f32>(0.000, 0.000, 0.000),
                top_void,
            );
            let floor_a = mix(0.22, 0.18, expand_t) - 0.02 * dark_bg + 0.11 * bright_bg + 0.12 * high_contrast;
            let top_a = mix(0.94, 0.98, expand_t) + 0.02 * high_contrast;
            let raw_a = mix(floor_a, top_a, top_void);
            let local_tint_scale = mix(tint_scale, mix(1.0, tint_scale, 0.35), top_void);
            tint_a = clamp(raw_a * local_tint_scale, 0.10, 0.99);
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
            1.0 - smoothstep(0.10, 0.76, uv.y),
        );
        shown = vec4<f32>(body_rgb * body_a, body_a);
    }

    // 3D Sculpted Optical Meniscus:
    // - Subtle overhead glass dome sheen (`-n.y`)
    // - Keep inner meniscus trough strictly on thick dome islands (`variant 3/4/5`) so main UI
    //   sheets & menus read as one pure uninterrupted piece of curved glass.
    let dome_k = select(select(0.034, 0.020, light_mode), 0.085, variant == 5);
    let dome_sheen = exp(-inside_pt / 9.0) * max(0.0, -n.y) * dome_k;
    let bottom_ground = exp(-inside_pt / 6.0) * max(0.0, n.y) * 0.022;
    let is_dome = variant == 3 || variant == 4 || variant == 5;
    let trough_dist = (inside_pt - 2.35) / 1.35;
    let meniscus_trough = select(0.0, 1.0, is_dome)
        * exp(-trough_dist * trough_dist)
        * select(0.036, 0.020, light_mode)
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
    // 3. Sculpted Total-Internal-Reflection Optical Fiber Waveguide
    //    Concentrates 100% of musical energy strictly along the curved outer glass bevel
    //    (0..3pt incandescent prism filament + 3..10pt tight caustic meniscus) so the crystal
    //    interior behind lyrics, timeline & buttons stays 100% pure and free of pastel fog,
    //    while traveling harmonic color waves visibly dance and climb the side walls on beats!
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

        // Counter-flowing harmonic prism waves traveling along the curved superellipse rim.
        let arc = atan2(n.y, n.x); // 0=right, +pi/2=bottom, +-pi=left
        let w_fwd = 0.5 + 0.5 * sin(arc * 2.0 - drift * 1.85 + bass * 1.4);
        let w_rev = 0.5 + 0.5 * cos(arc * 3.0 + drift * 1.40 - treble * 1.2);
        let w_mid = 0.5 + 0.5 * sin(uv.x * 5.2 + drift * 1.15 + mid * 1.3);

        // Rich saturated jewel palette anchored to the song's live album accent & secondary.
        let c_acc = clamp(accent * 1.15, vec3<f32>(0.0), vec3<f32>(1.0));
        let c_sec = clamp(secondary * 1.15, vec3<f32>(0.0), vec3<f32>(1.0));
        let c_rose = mix(vec3<f32>(0.98, 0.24, 0.58), c_acc, 0.45);
        let c_cyan = mix(vec3<f32>(0.10, 0.82, 1.00), c_sec, 0.45);

        let mix_a = mix(c_acc, c_rose, w_fwd * (0.45 + 0.45 * bass));
        let mix_b = mix(c_sec, c_cyan, w_rev * (0.45 + 0.45 * treble));
        let siri_col = normalize(max(mix(mix_a, mix_b, w_mid), vec3<f32>(0.02))) * 0.96;
        // Boost chroma slightly without lifting into milky white.
        let sc_luma = luma709(siri_col);
        let prism_col = clamp(mix(vec3<f32>(sc_luma), siri_col, 1.38), vec3<f32>(0.0), vec3<f32>(1.0));

        let expand_t = clamp((height_pt - 40.0) / 118.0, 0.0, 1.0);
        let beat_energy = clamp(energy * 1.05 + pulse * 1.55, 0.0, 2.00);
        let wave_mod = 0.52 + 0.48 * mix(w_fwd, w_rev, 0.45) + 0.35 * (bass * (1.0 - uv.x) + treble * uv.x);

        // 3 tightly layered optical-fiber components strictly hugging the outer curved bevel:
        //   1) `filament`: razor-sharp 1.3pt incandescent glass rim catching beat transients
        //   2) `fiber_core`: vivid 2.8..4.0pt jewel-saturated waveguide along the curved bezel
        //   3) `bevel_caustic`: tight 7..11pt internal reflection meniscus (decays to ~0 before buttons!)
        let filament = exp(-inside_pt / (1.25 + 0.55 * pulse));
        let fiber_core = exp(-inside_pt / (2.75 + 1.35 * pulse + 0.65 * energy));
        let bevel_caustic = exp(-inside_pt / (mix(6.2, 9.2, expand_t) * (1.0 + 0.40 * pulse)));

        // Calm at rest along lower arc; visibly climbs BOTH left & right curved walls on drum hits!
        let climb = clamp(0.14 * energy + 0.24 * pulse, 0.0, 0.34);
        let lower_mask = smoothstep(mix(0.32, 0.46, expand_t) - climb, 0.90, uv.y);
        let side_climb = (0.48 + 0.38 * beat_energy)
            * pow(abs(n.x), 1.45)
            * smoothstep(mix(0.16, 0.28, expand_t) - climb * 0.85, 0.78, uv.y);
        let corner_focus = 1.0 + 0.28 * pow(abs(n.x * n.y) * 2.0, 1.2);
        let rim_envelope = clamp(lower_mask + side_climb, 0.0, 1.0) * corner_focus;

        let core_k = clamp(
            fiber_core * rim_envelope * wave_mod * (0.72 + 0.58 * beat_energy) * siri_amount,
            0.0,
            1.15,
        );
        let caustic_k = clamp(
            bevel_caustic * rim_envelope * wave_mod * (0.24 + 0.32 * beat_energy) * siri_amount,
            0.0,
            0.52,
        );

        // Edge-only jewel refraction:
        // - `stain_k` keeps the rim saturated and razor-vivid even on bright white Explorer/WeChat!
        // - `bloom_k` + `filament` gives genuine Apple Siri incandescent fiber brilliance on dark/beats!
        let stain_k = clamp(core_k * 0.64 + caustic_k * 0.36, 0.0, 0.86);
        let tinted = mix(shown.rgb, prism_col * shown.a, stain_k);
        let hot_core = clamp(
            prism_col + vec3<f32>(filament * (0.26 + 0.34 * pulse)),
            vec3<f32>(0.0),
            vec3<f32>(1.0),
        );
        let bloom_k = clamp(core_k * 0.62 + caustic_k * 0.42, 0.0, 0.92);
        let lit_base = clamp(tinted + hot_core * bloom_k * shown.a, vec3<f32>(0.0), vec3<f32>(shown.a));

        // Crisp specular rim flare strictly on beat transients (`inside_pt <= 8pt`).
        let beat_flare = pulse * siri_amount * rim_envelope * exp(-inside_pt / (5.5 + 3.5 * expand_t)) * 0.58;
        let halo = (vec3<f32>(shown.a) - lit_base) * hot_core * min(beat_flare, 0.65);
        shown = vec4<f32>(lit_base + halo, shown.a);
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
    let rim_width = select(1.04, 1.52, variant == 5);
    let facing = abs(n.x + n.y);
    let along = inside_pt / (rim_width * sqrt(max(1.0, facing)));
    let is_echo = select(1.0, 0.52, (n.x + n.y) > 0.0);
    let dir_weight = is_echo * pow(min(1.0, facing), 1.42);
    var rim_light = 0.0;
    if along < 1.0 {
        rim_light = rim_shine * dir_weight * (1.0 - pow(along, 1.5));
    }
    // Tight crisp Fresnel bevel on sheets/docks (variant 1, 2, 6) so white backgrounds never
    // form a muddy outer halo while still catching sculpted glass light at curved corners.
    let tight_rim = variant == 1 || variant == 2 || variant == 6;
    let bevel_glow = rim_shine
        * select(0.28, 0.16, tight_rim)
        * dir_weight
        * exp(-inside_pt / select(2.6, 1.55, tight_rim))
        * clamp(1.0 - inside_pt / select(8.0, 4.0, tight_rim), 0.0, 1.0);
    let inner_caustic = clamp(refract_luma * select(0.16, 0.09, tight_rim), 0.0, select(0.15, 0.09, tight_rim))
        * exp(-inside_pt / select(3.0, 1.7, tight_rim))
        * (0.35 + 0.65 * dir_weight)
        * select(0.0, 1.0, has_backdrop);
    let lit = max(rim_light, bevel_glow) + inner_caustic + ptr_rim_boost + neighbor_rim_boost;

    if light_mode {
        // Light Liquid Glass: luminous cut-crystal white specular bevel + ultra-crisp 0.5pt outer hairline.
        let white_rim = clamp(lit * 1.24, 0.0, 0.90);
        shown = shown * (1.0 - white_rim) + vec4<f32>(white_rim);
        let dark_hair = (0.082 + 0.18 * high_contrast)
            * (1.0 - smoothstep(0.28, 0.78, inside_pt))
            * (1.0 - min(white_rim * 0.70, 0.70));
        shown = vec4<f32>(
            clamp(shown.rgb * (1.0 - dark_hair), vec3<f32>(0.0), vec3<f32>(shown.a)),
            shown.a,
        );
    } else {
        // Dark Liquid Glass: Douasa top-lit window gradient (`0.24 -> 0.08 -> 0.04`) fused with
        // Apple Fresnel corner specular so edges read as razor-thin sculpted crystal.
        let top_lit = mix(0.25, 0.045, smoothstep(0.0, 0.72, uv.y));
        let edge_hairline = (top_lit * 0.56 + 0.055 + 0.18 * high_contrast)
            * (1.0 - smoothstep(0.28, 0.78, inside_pt))
            * (1.0 - min(lit, 1.0));
        let rim_add = clamp(lit + edge_hairline, 0.0, 0.86);
        shown = shown * (1.0 - rim_add) + vec4<f32>(rim_add);
    }

    let out_pm = shown * (shape_cov * slot_opacity);
    return encode_output(out_pm, linear_io);
}
