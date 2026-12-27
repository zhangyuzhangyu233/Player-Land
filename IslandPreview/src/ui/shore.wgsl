// A static, edge-lit fold of glass below the search field. The same surface stays
// mounted when the field opens, so refracted details don't jump between states.
fn mist(p: vec2<f32>, centre: vec2<f32>, scale: vec2<f32>) -> f32 {
    let q = (p - centre) / scale;
    return exp2(-dot(q, q));
}

// A soft band inside the fold and a narrow reflection at grazing incidence.
// Keep the line antialiased even on a very small window.
fn fold(d: f32, width: f32, clarity: f32) -> vec3<f32> {
    let edge = max(0.001, fwidth(d));
    let penumbra = mix(0.030, edge, clarity);
    let face = smoothstep(-penumbra, penumbra, d);
    let reflection = exp2(-abs(d) / penumbra) * clarity;
    let light = exp2(-abs(d) / width);
    return vec3<f32>(face, reflection, light);
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let p = in.uv;
    let day = u_rune.params[0].x;
    let drag = u_rune.params[0].y;
    let left = mist(p, vec2<f32>(0.05, 0.70), vec2<f32>(0.39, 0.36));
    let right = mist(p, vec2<f32>(1.05, 0.53), vec2<f32>(0.34, 0.35));
    let pool = mist(p, vec2<f32>(0.62, 1.06), vec2<f32>(0.45, 0.29));
    let sky = mist(p, vec2<f32>(0.82, 0.02), vec2<f32>(0.55, 0.48));
    let pearl = mist(p, vec2<f32>(0.42, 0.38), vec2<f32>(0.36, 0.32));
    let mint = vec3<f32>(0.20, 0.81, 0.77);
    let iris = vec3<f32>(0.53, 0.53, 0.95);
    let blue = vec3<f32>(0.26, 0.57, 0.96);

    let paper = vec3<f32>(0.966, 0.977, 0.977)
        - vec3<f32>(0.132, 0.021, 0.034) * left
        - vec3<f32>(0.052, 0.084, -0.016) * right
        - vec3<f32>(0.062, 0.028, -0.018) * sky
        + vec3<f32>(0.022, 0.018, 0.015) * pearl;
    let night = vec3<f32>(0.045, 0.056, 0.078)
        + vec3<f32>(0.016, 0.092, 0.103) * left
        + vec3<f32>(0.052, 0.035, 0.108) * right
        + vec3<f32>(0.025, 0.036, 0.065) * sky;
    var col = mix(night, paper, day);

    // The two silhouettes meet below the central working area. Let the
    // highlights fall off before they cross, leaving the middle quiet.
    let x = p.x;
    let back_y = 0.877 - 0.56 * (x - 0.46) * (x - 0.46) - 0.070 * x
        + 0.070 * sin(5.9 * x - 0.45);
    let front_y = 0.775 + 0.117 * sin(4.6 * x - 1.20) + 0.122 * x;
    let back = fold(p.y - back_y, 0.085, 0.97 * smoothstep(0.44, 0.91, x));
    let front = fold(p.y - front_y, 0.065, 0.96 * (1.0 - smoothstep(0.06, 0.52, x)));
    let tint = mix(blue, iris, smoothstep(0.58, 0.99, x));
    let depth = 0.08 + 0.15 * right + 0.19 * pool;
    let base = mix(tint * 0.67, tint, day);
    col = mix(col, base, depth * back.x);
    col += mix(tint, vec3<f32>(1.0), day) * (0.13 * back.y + 0.044 * back.z) * (0.12 + right) * mix(1.0, 0.53, day);
    let ice = mix(mint, blue, smoothstep(0.13, 0.78, x));
    col = mix(col, ice * mix(0.58, 1.0, day), front.x * (0.09 + 0.22 * left));
    col += mix(ice, vec3<f32>(1.0), day) * (0.19 * front.y + 0.073 * front.z) * left * mix(1.0, 0.52, day);
    let glow = mist(p, vec2<f32>(0.16, 0.94), vec2<f32>(0.36, 0.16));
    col += mix(mint, vec3<f32>(0.85, 0.99, 1.0), day) * (0.055 * glow);
    col = mix(col, mint, 0.11 * drag);
    return rune_from_srgb(vec4<f32>(clamp(col, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0));
}
