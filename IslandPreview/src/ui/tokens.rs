//! Shared control sizes, spacing and contrast for Player Land's glass surfaces.

use super::{Theme, white};
use rune::Color;

// Converged radii (always paired with `.continuous_corners()` for superellipse curvature).
pub(super) const RADIUS_XS: f32 = 8.;
pub(super) const RADIUS_SM: f32 = 10.;
pub(super) const RADIUS_MD: f32 = 12.;
pub(super) const RADIUS_LG: f32 = 14.;
pub(super) const RADIUS_XL: f32 = 16.;
pub(super) const RADIUS_2XL: f32 = 22.;
pub(super) const RADIUS_3XL: f32 = 24.;
pub(super) const RADIUS_4XL: f32 = 26.;

// Converged control heights.
pub(super) const CTRL_XS: f32 = 20.;
pub(super) const CTRL_SM: f32 = 28.;
pub(super) const CTRL_MD: f32 = 36.;

// Hairline thickness (0.5pt crisp optical rule instead of heavy 1pt borders).
pub(super) const HAIRLINE: f32 = 0.5;
pub(super) const HAIRLINE_INSET: f32 = 14.;

// Swiss layout spacing scale.
pub(super) const SPACE_2: f32 = 8.;
pub(super) const SPACE_2_5: f32 = 10.;
pub(super) const SPACE_3: f32 = 12.;
pub(super) const SPACE_4: f32 = 16.;
pub(super) const SPACE_5: f32 = 20.;

/// Apple concentric corner formula: `R_inner = max(0, R_outer - inset)`.
#[inline]
pub(super) const fn concentric(outer_radius: f32, inset: f32) -> f32 {
    let r = outer_radius - inset;
    if r > 0. { r } else { 0. }
}

/// Single right-pane reading surface inside the Liquid Glass Settings window (zero nested sub-cards).
pub(super) fn settings_content_fill(theme: Theme) -> Color {
    let solid = !theme.glass || theme.high_contrast;
    if theme.light {
        Color::srgb(0xffffff).alpha(if solid { 1. } else { 0.78 })
    } else {
        Color::srgb(0x12151d).alpha(if solid { 0.96 } else { 0.58 })
    }
}

/// Recessed `0.5pt` internal hairline divider separating rows inside one flat group.
pub(super) fn hairline_divider(theme: Theme) -> Color {
    if theme.light {
        theme.fg.alpha(if theme.high_contrast { 0.16 } else { 0.068 })
    } else {
        white().alpha(if theme.high_contrast { 0.18 } else { 0.072 })
    }
}

/// Luminous Pastel semantic amber (dark glass `#FABE52` / light crisp `#B86A00`).
pub(super) fn semantic_amber(light: bool) -> Color {
    Color::srgb(if light { 0xb86a00 } else { 0xfabe52 })
}

/// Luminous Pastel semantic coral for warnings/destructive controls (dark `#FF7A75` / light `#D1433E`).
pub(super) fn semantic_coral(light: bool) -> Color {
    Color::srgb(if light { 0xd1433e } else { 0xff7a75 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concentric_radius_obeys_apple_geometry_formula() {
        assert_eq!(concentric(RADIUS_3XL, SPACE_2_5), RADIUS_LG); // 24 - 10 = 14
        assert_eq!(concentric(RADIUS_4XL, 14.), RADIUS_MD); // 26 - 14 = 12
        assert_eq!(concentric(RADIUS_LG, 6.), RADIUS_XS); // 14 - 6 = 8
        assert_eq!(concentric(RADIUS_LG, 4.), RADIUS_SM); // 14 - 4 = 10
        assert_eq!(concentric(8., 12.), 0.);
    }
}
