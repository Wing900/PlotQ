//! Artist order, skip rules and the effective alpha contract.
//!
//! A composite plan is the ordered list of artists for one frame plus the
//! background clear. Order is the submission order: layer `n` is composited
//! over the result of layers `0..n`. The module validates the plan once per
//! frame and decides which layers produce work, so a zero-alpha or fully
//! clipped layer costs no pass at all.

use super::CompositeError;
use super::blend::{LinearRgba, Srgba8, effective_alpha};
use super::coverage::{ClipRect, CoverageTargetSpec};

/// Upper bound on artists per frame.
///
/// One composite uniform slot is reserved per layer, so the bound also caps the
/// uniform ring. It is far above the artist counts the current chart types
/// produce; a larger figure needs a second ring, not a bigger slot.
pub const MAX_ARTISTS_PER_FRAME: usize = 4096;

/// Stable artist identity used to reject duplicates and report diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ArtistId(pub u64);

/// Which prepared geometry an artist draws.
///
/// Reporting only: the coverage stage re-issues whatever draws the color stage
/// already issues for that geometry kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeometryKind {
    /// Solid polyline runs and their joins/caps.
    Line,
    /// GPU dash tessellation output.
    Dash,
    /// Flattened `Path2D` stroke.
    Curve,
}

/// One artist to composite.
#[derive(Debug, Clone, Copy)]
pub struct ArtistLayer {
    /// Stable identity; duplicates are rejected.
    pub id: ArtistId,
    /// Authored sRGB color. Its alpha still participates in the effective alpha.
    pub color: Srgba8,
    /// Matplotlib artist alpha in `0..=1`, applied on top of the color alpha.
    pub alpha: f32,
    /// Clip rectangle in display pixels.
    pub clip: ClipRect,
    /// Geometry kind, for cost reporting.
    pub geometry: GeometryKind,
}

impl ArtistLayer {
    /// Alpha actually used for this layer: artist alpha times color alpha.
    ///
    /// Computed once here so the coverage stage and the composite stage cannot
    /// disagree about it.
    pub fn effective_alpha(&self) -> f32 {
        effective_alpha(self.alpha, self.color.alpha())
    }

    /// Authored color as linear light with the effective alpha, the exact value
    /// written into the composite uniform.
    pub fn linear_source(&self) -> LinearRgba {
        let linear = self.color.to_linear();
        LinearRgba {
            r: linear.r,
            g: linear.g,
            b: linear.b,
            a: self.effective_alpha(),
        }
    }

    /// Clip intersected with the scene clip.
    pub fn resolved_clip(&self, scene_clip: ClipRect) -> ClipRect {
        self.clip.intersect(scene_clip)
    }
}

/// Why a layer produced no work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipReason {
    /// Effective alpha is zero, so the composite cannot change any pixel.
    ZeroAlpha,
    /// The clip rectangle is empty or misses the target.
    EmptyClip,
}

/// Background clear for the scene target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Background {
    /// Clear color. Alpha 0 gives a transparent background.
    pub color: Srgba8,
}

impl Background {
    /// Opaque black, used by contract tests for contrast checks.
    pub const BLACK: Self = Self {
        color: Srgba8::BLACK,
    };

    /// Opaque white, the current offscreen default.
    pub const WHITE: Self = Self {
        color: Srgba8 {
            r: 255,
            g: 255,
            b: 255,
            a: 255,
        },
    };

    /// Fully transparent background.
    pub const TRANSPARENT: Self = Self {
        color: Srgba8::TRANSPARENT,
    };

    /// Clear value in the target's space.
    ///
    /// `Rgba8UnormSrgb` takes linear-light clear values and encodes them on
    /// store, so the authored sRGB color is decoded here. Alpha is not encoded.
    pub fn clear_linear(self) -> [f64; 4] {
        let linear = self.color.to_linear();
        [
            f64::from(linear.r),
            f64::from(linear.g),
            f64::from(linear.b),
            f64::from(linear.a),
        ]
    }

    /// Whether the background leaves any transparency for the readback path.
    pub fn is_transparent(self) -> bool {
        self.color.a < 255
    }
}

/// Ordered artists plus the background for one frame.
#[derive(Debug)]
pub struct CompositePlan {
    background: Background,
    layers: Vec<ArtistLayer>,
    scene_clip: ClipRect,
}

impl CompositePlan {
    /// Empty plan with a background and no scene clip.
    pub fn new(background: Background) -> Self {
        Self {
            background,
            layers: Vec::new(),
            scene_clip: ClipRect::UNBOUNDED,
        }
    }

    /// Set the scene clip applied to every layer.
    pub fn set_scene_clip(&mut self, clip: ClipRect) {
        self.scene_clip = clip;
    }

    /// Background clear for this frame.
    pub const fn background(&self) -> Background {
        self.background
    }

    /// Scene clip applied on top of every layer clip.
    pub const fn scene_clip(&self) -> ClipRect {
        self.scene_clip
    }

    /// Append a layer in composite order.
    ///
    /// Rejects a duplicate id and a non-finite alpha. The layer count is capped
    /// by [`MAX_ARTISTS_PER_FRAME`].
    pub fn push(&mut self, layer: ArtistLayer) -> Result<(), CompositeError> {
        if !layer.alpha.is_finite() {
            return Err(CompositeError::InvalidAlpha);
        }
        if self.layers.len() >= MAX_ARTISTS_PER_FRAME {
            return Err(CompositeError::TooManyArtists {
                limit: MAX_ARTISTS_PER_FRAME,
            });
        }
        if self.layers.iter().any(|existing| existing.id == layer.id) {
            return Err(CompositeError::DuplicateArtist { id: layer.id.0 });
        }
        self.layers.push(layer);
        Ok(())
    }

    /// Layers in composite order.
    pub fn layers(&self) -> &[ArtistLayer] {
        &self.layers
    }

    /// Whether the frame has no layer to draw.
    pub fn is_empty(&self) -> bool {
        self.layers.is_empty()
    }

    /// Decide whether one layer produces work.
    ///
    /// `Ok(())` means "draw a coverage pass and a composite pass". `Err(reason)`
    /// means "encode nothing for this layer", which keeps `alpha = 0` free and
    /// an empty clip from allocating passes.
    pub fn drawable(
        &self,
        layer: &ArtistLayer,
        target: CoverageTargetSpec,
    ) -> Result<(), SkipReason> {
        if layer.effective_alpha() <= 0.0 {
            return Err(SkipReason::ZeroAlpha);
        }
        let clip = layer.resolved_clip(self.scene_clip);
        if clip.scissor(target.width(), target.height()).is_none() {
            return Err(SkipReason::EmptyClip);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::blend::Srgba8;
    use super::super::coverage::{ClipRect, CoverageFormat, CoverageTargetSpec};
    use super::{ArtistId, ArtistLayer, Background, CompositePlan, GeometryKind, SkipReason};

    fn target() -> CoverageTargetSpec {
        match CoverageTargetSpec::new(64, 64, 4, CoverageFormat::R8Unorm) {
            Ok(spec) => spec,
            Err(error) => panic!("{error}"),
        }
    }

    fn layer(id: u64, alpha: f32, clip: ClipRect) -> ArtistLayer {
        ArtistLayer {
            id: ArtistId(id),
            color: Srgba8 {
                r: 10,
                g: 20,
                b: 30,
                a: 255,
            },
            alpha,
            clip,
            geometry: GeometryKind::Line,
        }
    }

    #[test]
    fn effective_alpha_multiplies_color_alpha_once() {
        let mut plan = CompositePlan::new(Background::WHITE);
        let mut layer = layer(1, 0.5, ClipRect::UNBOUNDED);
        layer.color.a = 128;
        let _ = plan.push(layer);
        let expected = 0.5 * (128.0 / 255.0);
        assert!((layer.effective_alpha() - expected).abs() < 1e-6);
    }

    #[test]
    fn zero_alpha_and_empty_clip_are_skipped() {
        let plan = CompositePlan::new(Background::WHITE);
        assert_eq!(
            plan.drawable(&layer(1, 0.0, ClipRect::UNBOUNDED), target()),
            Err(SkipReason::ZeroAlpha)
        );
        let outside = ClipRect::from_bounds([100.0, 100.0], [120.0, 120.0])
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(
            plan.drawable(&layer(2, 1.0, outside), target()),
            Err(SkipReason::EmptyClip)
        );
        assert_eq!(
            plan.drawable(&layer(3, 1.0, ClipRect::UNBOUNDED), target()),
            Ok(())
        );
    }

    #[test]
    fn duplicate_ids_are_rejected() {
        let mut plan = CompositePlan::new(Background::WHITE);
        assert!(plan.push(layer(7, 1.0, ClipRect::UNBOUNDED)).is_ok());
        assert!(plan.push(layer(7, 0.5, ClipRect::UNBOUNDED)).is_err());
    }

    #[test]
    fn order_is_submission_order() {
        let mut plan = CompositePlan::new(Background::WHITE);
        for id in 0..4 {
            let _ = plan.push(layer(id, 1.0, ClipRect::UNBOUNDED));
        }
        let ids: Vec<u64> = plan.layers().iter().map(|layer| layer.id.0).collect();
        assert_eq!(ids, vec![0, 1, 2, 3]);
    }

    #[test]
    fn transparent_background_clear_has_zero_alpha() {
        let clear = Background::TRANSPARENT.clear_linear();
        assert_eq!(clear, [0.0, 0.0, 0.0, 0.0]);
        assert!(Background::TRANSPARENT.is_transparent());
        assert!(!Background::WHITE.is_transparent());
        let white = Background::WHITE.clear_linear();
        assert!((white[0] - 1.0).abs() < 1e-6);
        assert!((white[3] - 1.0).abs() < 1e-6);
    }
}
