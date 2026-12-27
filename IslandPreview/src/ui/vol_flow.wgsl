// Playback-Island-matched Liquid Glass volume fill: Void-and-Glass translucent crystal
// interior + exact-pt iOS 27 iridescent fiber-optic rim waveguide + sculpted meniscus edge.
// Intentionally decoupled from music beat/rhythm (calm at rest; glides smoothly with drag/stretch).
fn lobe(uv: vec2<f32>, cx: f32, cy: f32, rx: f32, ry: f32) -> f32 {
    let q = (uv - vec2<f32>(cx, cy)) / vec2<f32>(rx, ry);
    return exp2(-dot(q, q));
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let uv = in.uv;
    let accent = rune_linear_to_srgb(u_rune.params[0].rgb);
    let secondary = rune_linear_to_srgb(u_rune.params[1].rgb);
    let fill_w = max(u_rune.params[2].x, 1.0);
    let fill_h = max(u_rune.params[2].y, 1.0);
    let ratio = clamp(u_rune.params[2].z, 0.0, 1.0);
    let stretch = clamp(u_rune.params[2].w, 0.0, 1.0);
    let flow_gain = clamp(u_rune.params[3].x, 0.0, 2.0);

    // Exact point distances inside the filled liquid region (never stretched by bar width!).
    let x_pt = uv.x * fill_w;
    let y_pt = uv.y * fill_h;
    let dist_top = y_pt;
    let dist_bot = max(fill_h - y_pt, 0.0);
    let dist_right = max(fill_w - x_pt, 0.0);
    let dist_left = x_pt;

    // Exact 4-lobe palette harmony from our Playback Island (`glisse_glass.wgsl`), shifted calmly
    // ONLY by slider ratio and elastic pull (zero beat reactivity, zero idle redraws).
    let phase = ratio * 1.85 + stretch * 0.95;
    let s = sin(phase);
    let c = cos(phase);
    let c_rose = mix(vec3<f32>(1.0, 0.32, 0.64), accent, 0.36);
    let c_violet = mix(vec3<f32>(0.62, 0.34, 1.0), secondary, 0.34);
    let c_cyan = mix(vec3<f32>(0.18, 0.80, 1.0), accent, 0.28);
    let c_acc = accent;

    let w1 = lobe(uv, 0.12 + 0.08 * s, 1.0, 0.30, 0.52);
    let w2 = lobe(uv, 0.38 - 0.08 * c, 1.0, 0.32, 0.50);
    let w3 = lobe(uv, 0.68 + 0.08 * c, 1.0, 0.32, 0.50);
    let w4 = lobe(uv, 0.92 - 0.06 * s, 1.0, 0.28, 0.52);
    let wsum = max(0.001, w1 + w2 + w3 + w4);
    let wave_col = (c_rose * w1 + c_acc * w2 + c_violet * w3 + c_cyan * w4) / wsum;

    // 1. Translucent Void-and-Glass crystal tint: keeps interior airy & transparent so the real
    //    `liquid_glass_layer` backdrop refraction underneath shines straight through (zero plastic!).
    let body_tint = mix(accent, wave_col, 0.38);
    let body_a = 0.17 + 0.09 * smoothstep(0.0, 1.0, uv.x) + 0.08 * stretch;

    // 2. Playback-Island-style fiber-optic rim waveguide hugging the bottom & left perimeter.
    let bot_core = 0.68 * exp(-dist_bot / 2.2);
    let bot_halo = 0.30 * exp(-dist_bot / 8.5);
    let left_wrap = 0.22 * exp(-dist_left / 3.2) * smoothstep(0.18, 0.92, uv.y);
    let rim_energy = (bot_core + bot_halo + left_wrap) * (0.58 + 0.26 * stretch) * flow_gain;

    // 3. Delicate top glass hairline (matches iOS 26.1 1.2pt Fresnel edge, not a thick plastic bar).
    let top_hair = 0.18 * exp(-dist_top / 1.5);

    // 4. Sculpted luminous meniscus line right at the liquid leading edge (`x = fill_w`),
    //    fading smoothly away at 100% so full volume melts cleanly into the right glass cap.
    let not_full = 1.0 - smoothstep(0.96, 0.998, ratio);
    let tip_core = exp(-dist_right / 1.35) * not_full * (0.52 + 0.26 * stretch);
    let tip_halo = exp(-dist_right / 7.0) * not_full * (0.22 + 0.14 * stretch);

    let edge_col = clamp(wave_col + vec3<f32>(bot_core * 0.24), vec3<f32>(0.0), vec3<f32>(1.0));
    let tip_col = mix(wave_col, vec3<f32>(1.0, 0.99, 1.0), 0.58);

    // Premultiply cleanly into straight sRGB + alpha so dark glass interior stays crisp & clear.
    let col = body_tint * body_a
            + edge_col * rim_energy
            + vec3<f32>(0.96, 0.98, 1.0) * top_hair
            + tip_col * (tip_core + tip_halo);
    let alpha = clamp(body_a + rim_energy * 0.85 + top_hair * 0.65 + tip_core * 0.85 + tip_halo * 0.55, 0.0, 0.92);
    let straight = clamp(col / max(alpha, 0.001), vec3<f32>(0.0), vec3<f32>(1.0));

    return rune_from_srgb(vec4<f32>(straight, alpha));
}
