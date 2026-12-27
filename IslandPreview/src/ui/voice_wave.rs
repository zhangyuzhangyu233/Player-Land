use super::*;
use crate::voice::{VoiceSessionState, VoiceTarget};
use rune::{ElementShader, ShaderSpec};
use std::sync::LazyLock;

static WAVE: LazyLock<ShaderSpec> =
    LazyLock::new(|| ShaderSpec::new(include_str!("voice_wave.wgsl")));

pub(super) fn shader_spec() -> ShaderSpec {
    WAVE.clone()
}

/// Advances a 2nd-order damped harmonic spring (`x`, `v`) toward `target` with sub-stepping
/// for unconditional stability and buttery-smooth velocity continuity across mid-flight interrupts.
fn step_spring(x: &mut f32, v: &mut f32, target: f32, omega: f32, zeta: f32, dt: f32) {
    const SUBS: usize = 4;
    let h = dt / SUBS as f32;
    let k = omega * omega;
    let c = 2.0 * zeta * omega;
    for _ in 0..SUBS {
        let a = -k * (*x - target) - c * *v;
        *v += a * h;
        *x += *v * h;
    }
}

/// Scheme A Voice Dictation Animator:
/// - The voice button itself blooms smoothly via damped spring physics into a compact
///   Liquid Glass waveform pill whose 5 GPU-rendered SDF bars emerge seamlessly out of
///   the idle `VOICE_WAVE` icon (zero square stop button, zero abrupt icon swap).
/// - Simultaneously, a subtle Siri-style iridescent breathing rim aura unfurls outward
///   from the voice pill around the search bar perimeter while keeping the search field
///   clean, legible, and unobstructed.
#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) struct VoiceWave {
    owner: Option<VoiceTarget>,
    session: VoiceSessionState,
    /// Spring-driven pill bloom progress (`0.0 = idle icon`, `1.0 = listening pill`, `~0.60 = transcribing`).
    morph: f32,
    morph_v: f32,
    /// Slightly staggered spring-driven search-bar perimeter rim aura (`0.0..=1.0`).
    rim: f32,
    rim_v: f32,
    /// Smoothed perceptual speech envelope (`0.0..=1.0`).
    energy: f32,
    /// Smooth blend from listening (`0.0`) to transcribing (`1.0`).
    processing: f32,
}

impl VoiceWave {
    pub(crate) fn update(
        &mut self,
        session: VoiceSessionState,
        level: f32,
        dt: f32,
        motion: bool,
    ) -> bool {
        let previous = *self;
        if let VoiceSessionState::Recording { target } | VoiceSessionState::Transcribing { target } =
            session
            && self.owner != Some(target)
        {
            *self = Self {
                owner: Some(target),
                ..Self::default()
            };
        }
        if self.owner.is_none() {
            return false;
        }
        self.session = session;
        let dt = dt.clamp(0., 0.05);
        let busy = self.busy();
        let recording = self.recording();
        let transcribing = self.transcribing();

        let (morph_target, morph_omega, morph_zeta) = if recording {
            (1.0, 13.5, 0.78)
        } else if transcribing {
            (0.60, 11.0, 0.90)
        } else {
            (0.0, 15.0, 0.92)
        };
        let (rim_target, rim_omega, rim_zeta) = if recording {
            (1.0, 10.5, 0.88)
        } else if transcribing {
            (0.76, 9.0, 0.94)
        } else {
            (0.0, 13.5, 0.94)
        };
        let proc_target = if transcribing { 1.0 } else { 0.0 };

        if motion {
            step_spring(
                &mut self.morph,
                &mut self.morph_v,
                morph_target,
                morph_omega,
                morph_zeta,
                dt,
            );
            self.morph = self.morph.clamp(-0.02, 1.08);

            step_spring(
                &mut self.rim,
                &mut self.rim_v,
                rim_target,
                rim_omega,
                rim_zeta,
                dt,
            );
            self.rim = self.rim.clamp(0.0, 1.04);

            // Ultra-snappy vocal syllable attack (18ms) with clean, lively release (90ms)
            // so the borderless silk wave tracks every spoken syllable instantaneously.
            let target_e = if recording { level.clamp(0., 1.) } else { 0. };
            let tau = if target_e > self.energy { 0.018 } else { 0.090 };
            self.energy += (target_e - self.energy) * (1. - (-dt / tau).exp());
            if (target_e - self.energy).abs() < 0.002 {
                self.energy = target_e;
            }

            if busy {
                self.processing +=
                    (proc_target - self.processing) * (1. - (-dt / 0.11).exp());
                if (proc_target - self.processing).abs() < 0.002 {
                    self.processing = proc_target;
                }
            }
        } else {
            self.morph = morph_target;
            self.morph_v = 0.0;
            self.rim = rim_target;
            self.rim_v = 0.0;
            self.energy = if recording { 0.36 } else { 0.0 };
            self.processing = proc_target;
        }

        if !busy
            && self.morph.abs() < 0.004
            && self.morph_v.abs() < 0.015
            && self.rim < 0.004
            && self.rim_v.abs() < 0.015
            && self.energy < 0.003
        {
            *self = Self::default();
        }
        *self != previous
    }

    pub(super) fn for_target(self, target: VoiceTarget) -> Self {
        if self.owner == Some(target) {
            self
        } else {
            Self::default()
        }
    }

    pub(super) fn for_motion(mut self, motion: bool) -> Self {
        if !motion {
            self.update(self.session, 0., 0., false);
        }
        self
    }

    pub(super) fn visible(self) -> bool {
        self.owner.is_some()
    }

    pub(super) fn busy(self) -> bool {
        !matches!(self.session, VoiceSessionState::Idle)
    }

    pub(super) fn recording(self) -> bool {
        matches!(self.session, VoiceSessionState::Recording { .. })
    }

    pub(super) fn transcribing(self) -> bool {
        matches!(self.session, VoiceSessionState::Transcribing { .. })
    }

    pub(super) fn label(self, ready: bool) -> &'static str {
        if self.recording() {
            "正在聆听 · 点击波形结束听写"
        } else if self.transcribing() {
            "正在识别语音 · 点击取消"
        } else if ready {
            "语音输入"
        } else {
            "语音输入（点击配置听写 API）"
        }
    }

    /// Search input text stays razor-sharp during live streaming dictation so recognized
    /// words appear clearly in real time.
    pub(super) fn text_opacity(self) -> f32 {
        1.0
    }

    /// Spring-interpolated button width: blooms seamlessly from idle `base_w` into `expanded_w`.
    pub(super) fn button_width(self, base_w: f32, expanded_w: f32) -> f32 {
        let m = self.morph.clamp(0.0, 1.06);
        (base_w + (expanded_w - base_w) * m).max(base_w)
    }

    /// Renders the voice button content:
    /// - Idle: crisp static 5-bar `VOICE_WAVE` icon.
    /// - Active / Morphing: seamless GPU SDF Liquid Glass pill + 5 live audio-reactive bars
    ///   emerging directly out of the idle 5-bar icon coordinates.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn pill_content(
        self,
        width: f32,
        height: f32,
        icon_size: f32,
        pill_height: f32,
        fg: Color,
        accent: Color,
        light: bool,
        motion: bool,
    ) -> El {
        let idle_mark = icon(&VOICE_WAVE, icon_size).color(fg);
        if self.owner.is_none() {
            return idle_mark;
        }
        let m = self.morph.clamp(0.0, 1.0);
        // Smoothly crossfade out the idle 5-bar icon while the sculpted Liquid Glass pill
        // and flowing multi-strand silk wave bloom seamlessly in its place.
        let idle_alpha = 1.0 - smooth(m / 0.24);
        let shader = el()
            .key("voice-pill-wave")
            .absolute(0., 0.)
            .size(width, height)
            .shader(
                ElementShader::new(&*WAVE)
                    .uniform_vec4([width, height, m, self.energy])
                    .uniform_vec4([
                        self.processing,
                        if light { 1.0 } else { 0.0 },
                        accent.r,
                        accent.g,
                    ])
                    .uniform_vec4([accent.b, 0.0, icon_size, pill_height])
                    .clock(motion),
            );
        let mut wrap = el().size(width, height).center().child(shader);
        if idle_alpha > 0.005 {
            wrap = wrap.child(idle_mark.scale(1.0 - (1.0 - idle_alpha) * 0.24).opacity(idle_alpha));
        }
        wrap
    }

    /// Restrained Siri-style breathing iridescent rim aura hugging the search bar perimeter
    /// while keeping the entire interior clean and readable.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn rim_layer(
        self,
        width: f32,
        height: f32,
        corner_radius: f32,
        origin_x: f32,
        accent: Color,
        light: bool,
        motion: bool,
    ) -> Option<El> {
        self.owner?;
        let closing = if self.busy() { 0.0 } else { 1.0 };
        Some(
            el().key("dictation-wave")
                .absolute(0., 0.)
                .size(width, height)
                .shader(
                    ElementShader::new(&*WAVE)
                        .uniform_vec4([width, height, self.rim.clamp(0.0, 1.0), self.energy])
                        .uniform_vec4([
                            self.processing,
                            if light { 1.0 } else { 0.0 },
                            accent.r,
                            accent.g,
                        ])
                        .uniform_vec4([accent.b, 1.0, corner_radius, origin_x])
                        .uniform_vec4([closing, 0.0, 0.0, 0.0])
                        .clock(motion),
                ),
        )
    }
}

fn smooth(x: f32) -> f32 {
    let t = x.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speech_level_is_smoothed_and_the_wave_settles_after_exit() {
        let mut wave = VoiceWave::default();
        let recording = VoiceSessionState::Recording {
            target: VoiceTarget::HomeSearch,
        };
        wave.update(recording, 0., 10., true);
        assert!(wave.button_width(44., 78.) > 44.);
        for _ in 0..45 {
            wave.update(recording, 0., 0.016, true);
        }
        assert!(
            wave.button_width(44., 78.) >= 76.,
            "listening pill should bloom smoothly to expanded width"
        );
        // Search text remains legible during dictation (never vanishes to 0).
        assert!(wave.text_opacity() >= 0.60);

        wave.update(recording, 1., 0.016, true);
        let peak = wave.energy;
        assert!(peak > 0. && peak < 1.);
        wave.update(recording, 0., 0.016, true);
        assert!(wave.energy > peak * 0.7 && wave.energy < peak);

        // Transcribing softly cinches the pill inward without snapping to zero.
        let transcribing = VoiceSessionState::Transcribing {
            target: VoiceTarget::HomeSearch,
        };
        for _ in 0..45 {
            wave.update(transcribing, 0., 0.016, true);
        }
        let think_w = wave.button_width(44., 78.);
        assert!(think_w > 56. && think_w < 72.);

        for _ in 0..60 {
            wave.update(VoiceSessionState::Idle, 0., 0.016, true);
        }
        assert_eq!(wave.text_opacity(), 1.);
        assert_eq!(wave.button_width(44., 78.), 44.);
        assert!(!wave.update(VoiceSessionState::Idle, 0., 0.016, true));
        assert!(wave.owner.is_none());
    }
}
