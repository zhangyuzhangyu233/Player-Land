//! Theme extraction operates on the display-referred BGRA sample, never on
//! HDR signal values or on a composited screenshot of the controls.
use rune::Color;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn mint() -> Color {
    Color::srgb(0x67ecd6)
}

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub accent: Color,
    pub wash: Color,
    pub secondary: Color,
}

impl Default for Palette {
    fn default() -> Self {
        Self::flat(mint())
    }
}

/// Returns the OKLab hue angle in degrees `[0, 360)` for chromatic colors, or `None` for neutrals.
pub fn hue_degrees(c: Color) -> Option<f32> {
    let [_, a, b, _] = c.to_oklab();
    if a.hypot(b) < 0.028 {
        return None;
    }
    Some(b.atan2(a).to_degrees().rem_euclid(360.))
}

/// Generates a fresh, harmonious jewel-tone OKLab palette for audio tracks that have no
/// embedded album artwork. Guarantees at least 55° hue separation from `avoid_hue_deg` so
/// coverless tracks never feel stuck on the previous track's color.
pub fn random_music_palette(avoid_hue_deg: Option<f32>) -> Palette {
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    let mix = |mut x: u64| -> u64 {
        x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        x ^ (x >> 31)
    };
    let s1 = mix(nanos ^ seq.wrapping_mul(0x517c_c1b7_2722_0a95));
    let s2 = mix(s1 ^ 0x6c62_272e_07bb_0142);
    let s3 = mix(s2 ^ 0xa076_1d64_78bd_642f);

    let u01 = |v: u64| -> f32 { ((v >> 40) as f32) / ((1u32 << 24) as f32) };
    let mut hue_deg = u01(s1) * 360.0;
    if let Some(prev) = avoid_hue_deg {
        let diff = (hue_deg - prev + 540.0).rem_euclid(360.0) - 180.0;
        if diff.abs() < 55.0 {
            let push = 55.0 + u01(s2) * 185.0;
            hue_deg = (prev + if (s1 & 1) == 0 { push } else { -push }).rem_euclid(360.0);
        }
    }

    let rad = hue_deg.to_radians();
    let (sin, cos) = rad.sin_cos();
    let accent_l = 0.78 + u01(s2) * 0.035;
    let accent_c = 0.145 + u01(s3) * 0.042;
    let accent = Color::from_oklab_mapped([accent_l, accent_c * cos, accent_c * sin, 1.0]);
    let wash_l = 0.72 + u01(s3) * 0.05;
    let wash_c = (accent_c + 0.012).min(0.195);
    let wash = Color::from_oklab_mapped([wash_l, wash_c * cos, wash_c * sin, 1.0]);
    let shift = 28.0 + u01(mix(s3)) * 16.0;
    let secondary = shift_hue(accent, if (s2 & 1) == 0 { shift } else { -shift });
    Palette {
        accent,
        wash,
        secondary,
    }
}

/// Rotates a color's OKLab hue angle while leaving near-neutral grays untouched.
pub fn shift_hue(c: Color, degrees: f32) -> Color {
    let [l, a, b, alpha] = c.to_oklab();
    if a.hypot(b) < 0.028 {
        return c;
    }
    let (sin, cos) = degrees.to_radians().sin_cos();
    Color::from_oklab_mapped([l, a * cos - b * sin, a * sin + b * cos, alpha])
}

/// Deepens and enriches a theme color in OKLab for luminous dark-surface ambient glows
/// (avoids chalky pastel or muddy brown washes when alpha-composited onto dark obsidian).
pub fn glow_rich(c: Color) -> Color {
    let [l, a, b, alpha] = c.to_oklab();
    let chroma = a.hypot(b);
    if chroma < 0.028 {
        return Color::from_oklab_mapped([l.clamp(0.68, 0.78), a, b, alpha]);
    }
    let boosted = (chroma * 1.24).min(0.24) / chroma;
    Color::from_oklab_mapped([l.clamp(0.58, 0.67), a * boosted, b * boosted, alpha])
}

impl Palette {
    pub fn flat(c: Color) -> Self {
        Self {
            accent: c,
            wash: c,
            secondary: shift_hue(c, -22.),
        }
    }

    fn mix(self, b: Self, t: f32) -> Self {
        let interpolate = |x: Color, y: Color| {
            let p = x.to_oklab();
            let q = y.to_oklab();
            Color::from_oklab_mapped(std::array::from_fn(|i| p[i] + (q[i] - p[i]) * t))
        };
        Self {
            accent: interpolate(self.accent, b.accent),
            wash: interpolate(self.wash, b.wash),
            secondary: interpolate(self.secondary, b.secondary),
        }
    }
}

pub fn legible(c: Color, light_bg: bool) -> Color {
    let [l, a, b, _] = c.to_oklab();
    let l = if light_bg { l.min(0.49) } else { l.max(0.77) };
    Color::from_oklab_mapped([l, a, b, 1.])
}

const GLIDE_SECS: f64 = 0.55;

fn hue(a: f32, b: f32) -> Color {
    let magnitude = a.hypot(b);
    let k = (magnitude * 1.85).clamp(0.115, 0.21) / magnitude.max(0.001);
    Color::from_oklab_mapped([0.79, a * k, b * k, 1.])
}

#[derive(Default, Clone, Copy)]
struct Bin {
    weight: f32,
    a: f32,
    b: f32,
}

impl Bin {
    fn add(&mut self, a: f32, b: f32, weight: f32) {
        self.weight += weight;
        self.a += a * weight;
        self.b += b * weight;
    }
    fn color(self) -> Color {
        hue(self.a / self.weight, self.b / self.weight)
    }
}

pub fn extract(pixels: &[[u8; 4]]) -> Palette {
    extract_channels(pixels.len(), pixels.len() == 64 * 36, |idx| {
        let [b, g, r, _] = pixels[idx];
        (r, g, b)
    })
}

/// Extracts an adaptive accent palette from an RGBA8 artwork buffer (e.g. embedded album cover).
pub fn extract_rgba(rgba: &[u8]) -> Palette {
    let total = rgba.len() / 4;
    if total == 0 {
        return Palette::default();
    }
    let stride = (total / 2304).max(1);
    let count = total.div_ceil(stride);
    extract_channels(count, false, |i| {
        let off = (i * stride).min(total - 1) * 4;
        (rgba[off], rgba[off + 1], rgba[off + 2])
    })
}

fn extract_channels(len: usize, grid: bool, mut rgb: impl FnMut(usize) -> (u8, u8, u8)) -> Palette {
    // Circular vote smoothing prevents flicker at the 0°/360° seam.
    let mut bins = [Bin::default(); 24];
    let mut visible = 0usize;
    let mut bright = 0usize;
    let mut colorful = 0usize;
    for idx in 0..len {
        let (r, g, b) = rgb(idx);
        if r.max(g).max(b) < 18 {
            continue;
        }
        if r.min(g).min(b) > 242 {
            bright += 1;
            continue;
        }
        let [l, a, b, _] = Color::srgb_u8(r, g, b).to_oklab();
        if !(0.16..=0.97).contains(&l) {
            continue;
        }
        visible += 1;
        let c = a.hypot(b);
        if c < 0.018 {
            continue;
        }
        colorful += 1;
        let focus = if grid {
            let x = (idx % 64) as f32 / 63. - 0.5;
            let y = (idx / 64) as f32 / 35. - 0.5;
            1.35 - 0.7 * (x * x + y * y).sqrt().min(0.5)
        } else {
            1.
        };
        let angle = b.atan2(a).to_degrees().rem_euclid(360.) / 15.;
        let i = angle.round() as usize;
        let w = c.min(0.24).powf(1.35) * (1. - (l - 0.60).abs() * 0.75) * focus;
        for (j, k) in [(i + 23, 0.45), (i, 1.), (i + 1, 0.45)] {
            bins[j % 24].add(a, b, w * k);
        }
    }
    let non_black = visible + bright;
    if non_black == 0 || (visible < len / 35 && bright < len / 20 && colorful < 6) {
        return Palette::default();
    }
    if colorful < 6 || colorful * 90 < non_black {
        return Palette::flat(Color::srgb(0xdbe4ef));
    }
    let (i, primary) = bins
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.weight.total_cmp(&b.1.weight))
        .unwrap();
    let secondary = bins
        .iter()
        .enumerate()
        .filter(|(j, _)| (3..=21).contains(&i.abs_diff(*j)))
        .map(|(_, bin)| bin)
        .max_by(|a, b| a.weight.total_cmp(&b.weight))
        .unwrap();
    let accent = primary.color();
    let secondary_color = if secondary.weight > primary.weight * 0.16 {
        secondary.color()
    } else {
        shift_hue(accent, -22.)
    };
    let wash = if secondary.weight > primary.weight * 0.25 {
        accent.mix(secondary_color, 0.42)
    } else {
        accent
    };
    Palette {
        accent,
        wash,
        secondary: secondary_color,
    }
}

fn distance(a: Color, b: Color) -> f32 {
    let [l, x, y, _] = a.to_oklab();
    let [ll, xx, yy, _] = b.to_oklab();
    (l - ll).hypot(x - xx).hypot(y - yy)
}

#[derive(Default)]
pub struct Adaptive {
    start: Palette,
    target: Palette,
    candidate: Option<Palette>,
    changed: Option<f64>,
}

impl Adaptive {
    pub fn sample(&mut self, next: Palette, now: f64) {
        if self.changed.is_some() {
            if distance(next.accent, self.target.accent) < 0.018
                && distance(next.wash, self.target.wash) < 0.04
                && distance(next.secondary, self.target.secondary) < 0.045
            {
                self.candidate = None;
                return;
            }
            // A new shot must survive a second sample. A single flash is ignored.
            if !self
                .candidate
                .is_some_and(|v| distance(v.accent, next.accent) < 0.085)
            {
                self.candidate = Some(next);
                return;
            }
        }
        self.set_target(next, now);
    }

    pub fn set_target(&mut self, next: Palette, now: f64) {
        self.start = self.at(now, true);
        self.target = next;
        self.changed = Some(now);
        self.candidate = None;
    }

    pub fn animating(&self, now: f64) -> bool {
        self.changed.is_some_and(|t| now - t < GLIDE_SECS)
    }
    pub fn at(&self, now: f64, motion: bool) -> Palette {
        if !motion {
            return self.target;
        }
        let Some(start) = self.changed else {
            return self.target;
        };
        let t = ((now - start) / GLIDE_SECS).clamp(0., 1.) as f32;
        self.start.mix(self.target, t * t * (3. - 2. * t))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ignores_bars_subtitles_and_flash() {
        let mut p = vec![[0, 0, 0, 255]; 600];
        p.extend([[255; 4]; 50]);
        p.extend([[26, 115, 250, 255]; 300]);
        let sunset = extract(&p);
        assert!(sunset.accent.r > sunset.accent.b + 0.3);
        let sea = extract(&[[243, 129, 18, 255]; 240]);
        let mut a = Adaptive::default();
        a.sample(sunset, 0.);
        a.sample(sea, 1.6);
        assert!(distance(a.at(3.2, true).accent, sunset.accent) < 0.005);
        a.sample(sea, 1.9);
        assert!(a.at(3.5, true).accent.b > a.at(3.5, true).accent.r);
        assert!(distance(a.at(2.1, true).accent, sea.accent) > 0.03);
        assert!(distance(a.at(2.1, false).accent, sea.accent) < 0.005);
    }

    #[test]
    fn catches_vivid_accents_and_monochrome_white_scenes() {
        // Pure white frame with black logo stays crisp neutral silver, not mint.
        let mut mono = vec![[255, 255, 255, 255]; 2200];
        mono.extend([[10, 10, 10, 255]; 104]);
        assert_eq!(extract(&mono).accent, Color::srgb(0xdbe4ef));
        // Even a ~2% vivid crimson subject on a bright white frame is captured cleanly.
        let mut accent_on_white = vec![[255, 255, 255, 255]; 2254];
        accent_on_white.extend([[32, 32, 235, 255]; 50]);
        let red = extract(&accent_on_white).accent;
        assert!(red.r > red.g + 0.25 && red.r > red.b + 0.25, "got {red:?}");
    }

    #[test]
    fn neutral_and_contrast() {
        assert_eq!(extract(&[[0, 0, 0, 255]; 48]).accent, mint());
        assert_eq!(
            extract(&[[118, 118, 118, 255]; 48]).accent,
            Color::srgb(0xdbe4ef)
        );
        for rgb in [0, 0xff00, 0xff0000, 255, 0xffffff, 0x550079] {
            let c = Color::srgb(rgb);
            assert!(legible(c, false).luminance() > 0.28);
            assert!(legible(c, true).luminance() < 0.18);
        }
    }

    #[test]
    fn extract_rgba_preserves_channel_order() {
        // Warm crimson-orange cover art in RGBA order must produce a warm red accent, not blue.
        let mut warm = Vec::with_capacity(64 * 64 * 4);
        for _ in 0..(64 * 64) {
            warm.extend_from_slice(&[238, 72, 48, 255]);
        }
        let p = extract_rgba(&warm);
        assert!(p.accent.r > p.accent.b + 0.3, "expected warm red accent, got {:?}", p.accent);

        // Deep cyan-blue cover art in RGBA order must produce a cool blue accent, not red.
        let mut cool = Vec::with_capacity(64 * 64 * 4);
        for _ in 0..(64 * 64) {
            cool.extend_from_slice(&[24, 138, 240, 255]);
        }
        let q = extract_rgba(&cool);
        assert!(q.accent.b > q.accent.r + 0.3, "expected cool blue accent, got {:?}", q.accent);

        // Two-tone sunset + ocean cover preserves both primary orange and secondary blue hues.
        let mut duotone = Vec::with_capacity(64 * 64 * 4);
        for i in 0..(64 * 64) {
            if i < (64 * 42) {
                duotone.extend_from_slice(&[242, 132, 64, 255]);
            } else {
                duotone.extend_from_slice(&[34, 142, 232, 255]);
            }
        }
        let duo = extract_rgba(&duotone);
        assert!(duo.accent.r > duo.accent.b + 0.25, "expected warm primary: {:?}", duo.accent);
        assert!(duo.secondary.b > duo.secondary.r + 0.2, "expected cool secondary: {:?}", duo.secondary);

        // Near-neutral silver stays neutral under shift_hue (no artificial color cast).
        let neutral = Color::srgb(0xdbe4ef);
        assert_eq!(shift_hue(neutral, -28.), neutral);
    }

    #[test]
    fn random_music_palette_avoids_previous_hue_and_stays_vivid() {
        let prev_hue = 30.0_f32;
        for _ in 0..24 {
            let p = random_music_palette(Some(prev_hue));
            let h = hue_degrees(p.accent).expect("random music palette must be chromatic");
            let diff = ((h - prev_hue + 540.0).rem_euclid(360.0) - 180.0).abs();
            assert!(
                diff >= 50.0,
                "random palette hue {h:.1}° must stay clear of previous hue {prev_hue:.1}° (diff={diff:.1}°)"
            );
            let [l, a, b, _] = p.accent.to_oklab();
            assert!(
                l >= 0.70 && a.hypot(b) >= 0.095,
                "expected vivid accent: L={l}, C={}",
                a.hypot(b)
            );
        }
    }
}
