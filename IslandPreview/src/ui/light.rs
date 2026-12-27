//! One visual envelope shared by the stage, transport and desktop island.
//! No independent animation clock. Silence and pause let the lights settle.
use super::*;
use ktp_core::MusicLevels;
use rune::{ElementShader, ShaderSpec};
use std::sync::LazyLock;

#[derive(Default, Copy, Clone, PartialEq)]
pub(crate) struct MusicLight {
    levels: MusicLevels,
    // Bass, midrange, treble, broadband RMS.
    average: [f32; 4],
    pub(super) pulse: f32,
    drift: f32,
}

static FLOW_SHADER: LazyLock<ShaderSpec> =
    LazyLock::new(|| ShaderSpec::new(include_str!("flow.wgsl")));

pub(super) fn flow_shader_spec() -> ShaderSpec {
    FLOW_SHADER.clone()
}

impl MusicLight {
    pub(super) fn envelope(self) -> ([f32; 4], f32) {
        (Self::mix(self.levels), self.drift)
    }

    fn mix(signal: MusicLevels) -> [f32; 4] {
        let [
            sub,
            kick,
            bass,
            low,
            body,
            voice,
            upper,
            presence,
            air,
            high,
        ] = signal.bands;
        [
            sub * 0.2 + kick * 0.5 + bass * 0.3,
            low * 0.18 + body * 0.30 + voice * 0.32 + upper * 0.2,
            presence * 0.36 + air * 0.43 + high * 0.21,
            signal.energy,
        ]
    }

    pub(crate) fn advance(&mut self, dt: f32, signal: MusicLevels) -> bool {
        if signal == MusicLevels::default() && self.levels == signal && self.pulse == 0. {
            return false;
        }
        let dt = dt.clamp(0., 0.08);
        let before = *self;
        // Preserve the slow colour and radius envelope.
        let follow = |current: &mut f32, target: f32| {
            let tau = if target > *current { 0.047 } else { 0.17 };
            *current += (target - *current) * (1. - (-dt / tau).exp());
            if (*current - target).abs() < 0.002 {
                *current = target;
            }
        };
        follow(&mut self.levels.energy, signal.energy);
        for (level, target) in self.levels.bands.iter_mut().zip(signal.bands) {
            follow(level, target);
        }

        // Detect attacks before the visual smoothing. A sustained note keeps
        // its colour but stops driving the pulse as the moving average catches up.
        let adapt = 1. - (-dt / 0.18).exp();
        let mut peak = 0.0_f32;
        for (i, target) in Self::mix(signal).into_iter().enumerate() {
            let avg = &mut self.average[i];
            *avg += (target - *avg) * adapt;
            let rise = (target - *avg - 0.018).max(0.);
            let weight = [1., 0.68, 0.58, 0.84][i];
            peak = peak.max(weight * rise / (0.235 + 0.155 * *avg));
        }
        // Limit the extra light and speed together. Ease into the beat so a
        // single loud sample can't take the whole halo to its peak in one frame.
        let target = 0.70 * peak.min(1.);
        let tau = if target > self.pulse { 0.038 } else { 0.145 };
        self.pulse += (target - self.pulse) * (1. - (-dt / tau).exp());
        if self.pulse < 0.003 {
            self.pulse = 0.;
        }
        if self.levels == MusicLevels::default() && self.pulse == 0. {
            self.average = [0.; 4];
        }
        let speed = self.levels.energy * 0.91 + self.pulse * 1.4;
        // The glass also samples sin(1.35 * drift), which repeats after 20 turns.
        self.drift = (self.drift + dt * speed) % (20. * std::f32::consts::TAU);
        self.levels != before.levels || self.pulse != before.pulse || speed > 0.
    }

    fn effect(self, theme: Theme, light_home: bool) -> ElementShader {
        ElementShader::new(&*FLOW_SHADER)
            .uniform_color(palette::glow_rich(theme.accent))
            .uniform_color(palette::glow_rich(theme.secondary))
            .uniform_vec4(Self::mix(self.levels))
            .uniform_vec4([self.drift, if light_home { 1. } else { 0. }, self.pulse, 0.])
    }

    pub(super) fn stage(self, w: f32, h: f32, theme: Theme) -> El {
        el().key("music-atmosphere")
            .absolute(0., 0.)
            .size(w, h)
            .gradient(Color::srgb(0x252638), Color::srgb(0x0b0e1c))
            .shader(self.effect(theme, false))
    }

    /// Adaptive color-sampled flowing aurora backdrop for Home while audio or video plays
    /// in the background. Uses pre-alpha feathered pools on Light mode so dark typography
    /// and Liquid Glass stay crisp, and full atmospheric aurora on Dark mode.
    pub(super) fn home_backdrop(self, w: f32, h: f32, dragging: bool, theme: Theme) -> El {
        let accent = palette::glow_rich(theme.accent);
        let secondary = palette::glow_rich(theme.secondary);
        if theme.light {
            let top = Color::srgb(0xf7fbff).mix(accent, if dragging { 0.14 } else { 0.08 });
            let bottom = Color::srgb(0xeaf5fb).mix(secondary, if dragging { 0.22 } else { 0.16 });
            el().key("home-flow-backdrop")
                .absolute(0., 0.)
                .size(w, h)
                .gradient(top, bottom)
                .child(
                    el().absolute(0., 0.)
                        .size(w, h)
                        .shader(self.effect(theme, true))
                        .opacity(0.68),
                )
        } else {
            let mut layer = el()
                .key("home-flow-backdrop")
                .absolute(0., 0.)
                .size(w, h)
                .gradient(Color::srgb(0x1b2030), Color::srgb(0x0b0e1c))
                .shader(self.effect(theme, false));
            if dragging {
                layer = layer.child(el().absolute(0., 0.).size(w, h).fill(accent.alpha(0.08)));
            }
            layer
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_active_bands_light_up_and_silence_settles() {
        let mut wave = MusicLight::default();
        assert!(!wave.advance(0.03, MusicLevels::default()));
        let mut hit = MusicLevels {
            energy: 0.8,
            ..MusicLevels::default()
        };
        hit.bands[3] = 1.;
        assert!(wave.advance(0.03, hit));
        let [bass, mid, treble, _] = MusicLight::mix(wave.levels);
        assert!(mid > 0. && mid < 1.);
        assert_eq!([bass, treble], [0., 0.]);
        let onset = wave.pulse;
        assert!((0.25..0.45).contains(&onset));
        wave.advance(0.03, hit);
        assert!(wave.pulse > onset && wave.pulse < 0.70);
        let peak = wave.pulse;
        wave.advance(0.03, MusicLevels::default());
        assert!(wave.pulse < peak && wave.pulse > peak * 0.75);
        for _ in 0..80 {
            wave.advance(0.03, MusicLevels::default());
        }
        assert_eq!(wave.levels, MusicLevels::default());
        assert_eq!(wave.pulse, 0.);
        assert!(!wave.advance(0.03, MusicLevels::default()));
    }

    #[test]
    fn repeated_bass_attacks_pulse_even_at_constant_master_volume() {
        for hz in [30, 60, 120] {
            let mut wave = MusicLight::default();
            let dt = 1. / hz as f32;
            let bed = MusicLevels {
                energy: 0.68,
                bands: [0.26; 10],
            };
            for _ in 0..hz * 2 {
                wave.advance(dt, bed);
            }
            assert_eq!(wave.pulse, 0.);
            let mut kick = bed;
            kick.bands[1] = 0.94;
            for _ in 0..3 {
                for _ in 0..hz / 15 {
                    wave.advance(dt, kick);
                }
                assert!(
                    (0.38..0.60).contains(&wave.pulse),
                    "attack at {hz} Hz: {}",
                    wave.pulse
                );
                for _ in 0..hz / 3 {
                    wave.advance(dt, bed);
                }
                assert!(wave.pulse < 0.09, "pulse stayed bright at {hz} Hz");
            }
        }
    }
}
