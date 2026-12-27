// Player Land Voice Input Shader (Borderless Immersive Liquid Wave + Perimeter Rim Aura):
//   mode == 0.0 -> Pure, shell-less multi-strand translucent silk wave floating directly inside
//                  the Liquid Glass search bar right where the voice button sits.
//   mode == 1.0 -> Whisper-subtle Siri breathing iridescent rim aura around the search bar
//                  perimeter, leaving the search text area 100% open for live streaming dictation.
//
// Uniform layout (100% pure basic WGSL ops for guaranteed DX12/FXC compatibility):
//   params[0] = [width, height, morph_or_rim, energy]
//   params[1] = [processing, light, accent.r, accent.g]
//   params[2] = [accent.b, mode, extra0, extra1]

fn sd_rounded_box(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - b + vec2<f32>(r, r);
    return length(max(q, vec2<f32>(0.0, 0.0))) + min(max(q.x, q.y), 0.0) - r;
}

fn ribbon(y: f32, a: f32, b: f32, feather: f32) -> f32 {
    let lo = min(a, b);
    let hi = max(a, b);
    return smoothstep(lo - feather, lo + feather, y)
         * (1.0 - smoothstep(hi - feather, hi + feather, y));
}

fn glow(d: f32, radius: f32) -> f32 {
    let r = d / max(radius, 0.001);
    return exp2(-1.44 * r * r);
}

fn wave_palette(u: f32, light: f32) -> vec3<f32> {
    // Rich translucent jewel inks on light frosted glass; luminous glowing strands on dark glass.
    let mint = mix(vec3<f32>(0.16, 1.00, 0.82), vec3<f32>(0.00, 0.68, 0.60), light);
    let blue = mix(vec3<f32>(0.18, 0.74, 1.00), vec3<f32>(0.04, 0.52, 0.98), light);
    let iris = mix(vec3<f32>(0.70, 0.52, 1.00), vec3<f32>(0.42, 0.28, 0.96), light);
    let rose = mix(vec3<f32>(1.00, 0.42, 0.74), vec3<f32>(0.92, 0.20, 0.54), light);
    let c0 = mix(mint, blue, smoothstep(0.08, 0.40, u));
    let c1 = mix(iris, rose, smoothstep(0.60, 0.92, u));
    return mix(c0, c1, smoothstep(0.32, 0.68, u));
}

fn render_wave(
    pt: vec2<f32>,
    size: vec2<f32>,
    morph_raw: f32,
    energy: f32,
    thinking: f32,
    light: f32,
    pill_h_target: f32,
    t: f32,
    aa: f32,
) -> vec4<f32> {
    let m = clamp(morph_raw, 0.0, 1.0);
    let wave_vis = smoothstep(0.04, 0.36, m);
    if (wave_vis <= 0.001) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }

    let center = size * 0.5;
    let p = pt - center;
    let span = max(size.x - 4.0, 12.0);
    let x = clamp((p.x + span * 0.5) / span, 0.0, 1.0);
    let edge = min(x, 1.0 - x);
    let end_fade = smoothstep(0.0, 0.22, edge);
    let bell = sin(3.1415926 * x);

    // High-contrast vocal reactivity:
    // - Quiet room (energy ~= 0): poised, slender breathing thread (h ~= 0.075)
    // - Speaking (energy -> 1): blooms up to 5.5x taller with lively harmonic weave!
    let vocal = clamp(energy, 0.0, 1.0);
    let calm_breath = 0.5 + 0.5 * sin(2.1 * t - x * 4.2);
    let scan = glow(x - (0.5 - 0.36 * cos(3.4 * t)), 0.16);
    let listen_h = 0.068 + 0.028 * calm_breath + vocal * (0.31 + 0.08 * calm_breath);
    let think_h = 0.038 + 0.145 * scan;
    let h_frac = mix(listen_h, think_h, thinking);
    let amp = pill_h_target * h_frac * bell * (0.35 + 0.65 * smoothstep(0.05, 0.90, m));

    let phase = x * 12.2;
    let speed = 1.0 + 0.55 * vocal;
    let drift = (0.45 + 0.55 * vocal) * sin(4.1 * x - 1.9 * t * speed);
    let harm = 0.28 + 0.72 * vocal;

    let a = amp * (0.84 * sin(phase + drift - 3.2 * t * speed) + 0.20 * harm * sin(1.92 * phase + 1.5 * t));
    let b = amp * (0.72 * cos(phase - drift + 2.4 * t * speed) - 0.26 * harm * sin(1.52 * phase - 1.3 * t));
    let c = amp * (0.88 * sin(phase * 1.18 - 2.6 * t * speed + 2.15) + 0.16 * harm * sin(2.18 * phase + 1.2 * t));
    let d = amp * (0.68 * sin(phase * 0.86 + 2.0 * t * speed - 1.35) + 0.28 * harm * cos(1.96 * phase - 1.4 * t));

    let u = clamp(x + 0.065 * sin(t * 2.0 + 5.2 * x), 0.0, 1.0);
    let front = wave_palette(u, light);
    let back = wave_palette(clamp(1.0 - u * 0.84, 0.0, 1.0), light);

    let core = (0.80 + 0.26 * vocal) * glow(p.y - a, aa + 0.42) + (0.56 + 0.22 * vocal) * glow(p.y - b, aa + 0.18);
    let weave = (0.74 + 0.24 * vocal) * glow(p.y - c, aa + 0.28) + (0.42 + 0.20 * vocal) * glow(p.y - d, aa + 0.12);
    let fill_str = mix(0.30, 0.50, vocal);
    let w0 = core + fill_str * ribbon(p.y, a, b, aa) + (0.14 + 0.14 * vocal) * glow(p.y - a, 4.0);
    let w1 = weave + (fill_str * 0.9) * ribbon(p.y, c, d, aa) + (0.12 + 0.12 * vocal) * glow(p.y - c, 4.0);
    let haze = (0.06 + 0.14 * vocal) * glow(p.y, 3.6 + amp * 0.85) * bell;

    let sum = max(0.0001, w0 + w1 + haze);
    var color = (front * w0 + back * w1 + 0.5 * (front + back) * haze) / sum;
    // Crisp specular core on dark glass; keep rich translucent chroma on light glass.
    color = mix(color, vec3<f32>(1.0, 1.0, 1.0), (1.0 - light) * 0.36 * smoothstep(0.75, 1.85, core + weave));

    let vert_fade = 1.0 - smoothstep(0.40, 0.50, abs(pt.y / max(size.y, 1.0) - 0.5));
    let alpha = clamp(min(1.0, sum) * end_fade * vert_fade * wave_vis, 0.0, 0.96);
    return rune_from_srgb(vec4<f32>(color, alpha));
}

fn render_rim(
    pt: vec2<f32>,
    size: vec2<f32>,
    rim_raw: f32,
    light: f32,
    accent: vec3<f32>,
    corner_r: f32,
    origin_x: f32,
    closing: f32,
    t: f32,
    aa: f32,
) -> vec4<f32> {
    let r = clamp(rim_raw, 0.0, 1.0);
    if (r <= 0.001) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    let center = size * 0.5;
    let p = pt - center;
    let half_ext = size * 0.5;
    let d = sd_rounded_box(p, half_ext, min(corner_r, half_ext.y));

    let inside = 1.0 - smoothstep(-aa * 0.5, aa * 0.5, d);
    let inset = max(-d, 0.0);

    // 1. Dynamic ignition & extinguish sweep anchored at the voice icon (`origin_x`):
    //    - Opening (`closing < 0.5`): twin luminous comet fronts race outward from the voice icon
    //      with a crisp leading spark that melts smoothly once the ring closes around the pill.
    //    - Closing (`closing >= 0.5`): peels gracefully back from the far left end-cap into the
    //      voice icon with a soft trailing ember.
    let dist = abs(pt.x - origin_x) / max(size.x, 1.0);
    let open_front = smoothstep(0.0, 0.90, r) * 1.16;
    let close_front = smoothstep(0.06, 1.0, r) * 1.18;
    let front = mix(open_front, close_front, closing);
    let soft = mix(0.22, 0.30, closing);
    let sweep = 1.0 - smoothstep(front - soft, front + 0.02, dist);
    let presence = sweep * smoothstep(0.0, 0.18, r);

    // Leading ignition spark while unfurling; gentle ember tail while peeling back.
    let front_dist = abs(dist - (front - 0.04));
    let fd1 = front_dist / 0.085;
    let fd2 = front_dist / 0.11;
    let ignite_spark = exp2(-(fd1 * fd1))
        * (1.0 - closing)
        * smoothstep(0.04, 0.25, r)
        * (1.0 - smoothstep(0.72, 0.98, r));
    let fade_ember = exp2(-(fd2 * fd2))
        * closing
        * smoothstep(0.05, 0.30, r)
        * (1.0 - smoothstep(0.82, 1.0, r));
    let transition_flare = ignite_spark * 0.62 + fade_ember * 0.34;

    // 2. Seamless 360-degree clockwise orbital rotation around the entire rounded capsule
    //    (pure dot-product orbit on normalized ellipse vectors — zero seam, zero voice jitter!).
    let ell = vec2<f32>(p.x / max(half_ext.x, 1.0), p.y / max(half_ext.y, 1.0));
    let ell_len = max(length(ell), 0.0001);
    let u_dir = ell / ell_len;

    let ang = t * 2.15;
    let ca = cos(ang);
    let sa = sin(ang);
    let orbit_a = dot(u_dir, vec2<f32>(ca, sa));
    let orbit_b = dot(u_dir, vec2<f32>(-sa, ca));

    // Rotating 4-hue Siri iridescent spectrum circling smoothly around the capsule.
    let u_col = clamp(0.5 + 0.48 * orbit_a + 0.14 * orbit_b, 0.0, 1.0);
    let col_base = mix(accent, wave_palette(u_col, light), 0.80);

    // Primary and secondary orbital light beads gliding continuously around the rim.
    let head1 = clamp(0.5 + 0.5 * orbit_a, 0.0, 1.0);
    let head1_focus = head1 * head1 * head1 * head1;
    let head2 = clamp(0.5 - 0.5 * dot(u_dir, vec2<f32>(cos(ang - 0.65), sin(ang - 0.65))), 0.0, 1.0);
    let head2_focus = head2 * head2 * head2;

    let stroke_w = 1.48 + 0.42 * head1_focus + 0.65 * transition_flare;
    let edge_t = inset / stroke_w;
    let edge_line = exp2(-(edge_t * edge_t));
    let halo_w = 4.4 + 2.8 * head1_focus + 3.2 * transition_flare;
    let halo_t = inset / halo_w;
    let inner_halo = exp2(-(halo_t * halo_t)) * (0.14 + 0.16 * head1_focus + 0.10 * head2_focus);

    let specular_tint = mix(col_base, vec3<f32>(1.0, 1.0, 1.0), (0.34 * head1_focus + 0.48 * transition_flare) * (1.0 - 0.35 * light));
    let base_int = mix(0.52, 0.42, light);
    let intensity = base_int + 0.36 * head1_focus + 0.16 * head2_focus + 0.42 * transition_flare;

    let alpha = clamp((edge_line * 0.86 + inner_halo) * intensity * presence * inside, 0.0, 0.92);
    return rune_from_srgb(vec4<f32>(specular_tint, alpha));
}

fn render_update_rim(
    pt: vec2<f32>,
    size: vec2<f32>,
    corner_r: f32,
    is_rc: f32,
    expanded: f32,
    active_dl: f32,
    accent: vec3<f32>,
    flow_gain: f32,
    t: f32,
    aa: f32,
) -> vec4<f32> {
    if (flow_gain <= 0.001) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    let center = size * 0.5;
    let p = pt - center;
    let half_ext = size * 0.5;
    let r_eff = min(corner_r, min(half_ext.x, half_ext.y));
    let d = sd_rounded_box(p, half_ext, r_eff);
    let inside = 1.0 - smoothstep(-aa * 0.5, aa * 0.5, d);
    let inset = max(-d, 0.0);

    // Seamless 360-degree clockwise orbital rotation around the Liquid Glass shell.
    let ell = vec2<f32>(p.x / max(half_ext.x, 1.0), p.y / max(half_ext.y, 1.0));
    let ell_len = max(length(ell), 0.0001);
    let u_dir = ell / ell_len;

    let speed = mix(0.85, 2.25, active_dl) * mix(1.0, 0.62, expanded);
    let ang = t * speed;
    let ca = cos(ang);
    let sa = sin(ang);
    let orbit_a = dot(u_dir, vec2<f32>(ca, sa));
    let orbit_b = dot(u_dir, vec2<f32>(-sa, ca));

    // Stable channel: cool cyan / sky blue / accent / iris glass flow.
    // RC pre-release channel: amber-gold / warm coral / iris glass flow.
    let u_col = clamp(0.5 + 0.48 * orbit_a + 0.16 * orbit_b, 0.0, 1.0);
    let stable_col = mix(accent, wave_palette(u_col, 0.0), 0.72);
    let rc_amber = vec3<f32>(1.00, 0.74, 0.28);
    let rc_coral = vec3<f32>(1.00, 0.44, 0.58);
    let rc_iris = vec3<f32>(0.68, 0.48, 1.00);
    let rc_mix0 = mix(rc_amber, rc_coral, smoothstep(0.12, 0.54, u_col));
    let rc_col = mix(rc_mix0, rc_iris, smoothstep(0.48, 0.90, u_col));
    let col_base = mix(stable_col, rc_col, is_rc);

    let head1 = clamp(0.5 + 0.5 * orbit_a, 0.0, 1.0);
    let head1_focus = head1 * head1 * head1 * head1;
    let head2 = clamp(0.5 - 0.5 * dot(u_dir, vec2<f32>(cos(ang - 0.75), sin(ang - 0.75))), 0.0, 1.0);
    let head2_focus = head2 * head2 * head2;

    let stroke_w = mix(1.45, 1.15, expanded) + (0.36 + 0.25 * active_dl) * head1_focus;
    let edge_t = inset / stroke_w;
    let edge_line = exp2(-(edge_t * edge_t));

    let halo_w = mix(4.6, 7.5, expanded) + 2.6 * head1_focus;
    let halo_t = inset / halo_w;
    let inner_halo = exp2(-(halo_t * halo_t)) * (0.14 + 0.16 * head1_focus + 0.10 * head2_focus);

    let specular = mix(col_base, vec3<f32>(1.0, 1.0, 1.0), 0.30 * head1_focus);
    let calm_scale = mix(1.0, 0.52, expanded) * (0.78 + 0.22 * active_dl) * flow_gain;
    let intensity = (0.48 + 0.42 * head1_focus + 0.18 * head2_focus) * calm_scale;
    let alpha = clamp((edge_line * 0.88 + inner_halo) * intensity * inside, 0.0, 0.88);
    return rune_from_srgb(vec4<f32>(specular, alpha));
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let p0 = u_rune.params[0];
    let p1 = u_rune.params[1];
    let p2 = u_rune.params[2];
    let p3 = u_rune.params[3];
    let size = p0.xy;
    let pt = in.uv * size;
    let aa = max(0.45, 0.85 / max(u_rune.scale, 1.0));
    let accent = vec3<f32>(p1.z, p1.w, p2.x);
    let thinking = smoothstep(0.0, 1.0, p1.x);

    if (p2.y < 0.5) {
        return render_wave(
            pt,
            size,
            p0.z,
            p0.w,
            thinking,
            p1.y,
            p2.w,
            u_rune.time,
            aa,
        );
    }
    if (p2.y < 1.5) {
        return render_rim(
            pt,
            size,
            p0.z,
            p1.y,
            accent,
            p2.z,
            p2.w,
            p3.x,
            u_rune.time,
            aa,
        );
    }
    return render_update_rim(
        pt,
        size,
        p2.z,
        p0.z,
        p0.w,
        p1.x,
        accent,
        p2.w,
        u_rune.time,
        aa,
    );
}
