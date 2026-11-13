//! Artist order, alpha resolution, skip rules and the background clear.
//!
//! A composite plan is the ordered list of artists for one frame plus the
//! background clear. Order is the caller's frame order: entry `n` is composited
//! over the result of entries `0..n`.
//!
//! # Alpha resolution follows Matplotlib
//!
//! `Line2D.draw` calls `to_rgba(self._color, self._alpha)`
//! (`lib/matplotlib/lines.py:838`); `colors.to_rgba(c, alpha)` replaces the
//! color's alpha when `alpha is not None` and uses the color's own alpha
//! otherwise (`lib/matplotlib/colors.py:314-370`). `Patch` resolves the same way
//! when it bakes `_facecolor`/`_edgecolor` through `to_rgba(color, self._alpha)`
//! (`lib/matplotlib/patches.py:382`, `:399`) and the renderer's
//! `GraphicsContextBase` carries the identical rule as `forced_alpha`
//! (`backend_bases.py:835-850`, `:918`; `backend_agg.py:202`).
//!
//! So an explicit artist alpha **overrides** the color's alpha; it is not
//! multiplied by it. `None` inherits the color's alpha. [`Paint::None`] is
//! Matplotlib's `"none"`, which ignores the artist alpha entirely and stays
//! invisible (`colors.py:329`); it cannot be represented by an RGBA byte tuple
//! because `to_rgba((0,0,0,0), 0.5)` is a visible half-transparent black.
//!
//! Coverage is applied afterwards, once per artist, in the composite shader.
//!
//! # Clip
//!
//! Layers carry no clip rectangle. The caller resolves one
//! [`crate::draw::clip::ClipOutcome`] per ordered slot and passes it to
//! [`CompositePlan::push`], so the coverage pass, the composite pass and the
//! opaque stroke route share one integer scissor and one rounding rule. A scene
//! clip must already be folded into the rect before resolution; this module
//! never intersects clips a second time.

use super::CompositeError;
use super::blend::Srgba8;
use crate::draw::clip::{ClipOutcome, ClipTarget, ScissorAction};

/// Upper bound on artists per frame.
///
/// One composite uniform slot is reserved per layer, so the bound also caps the
/// uniform ring. It is far above the artist counts the current chart types
/// produce; a larger figure needs a second ring, not a bigger slot.
pub const MAX_ARTISTS_PER_FRAME: usize = 4096;

/// What an artist paints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paint {
    /// Matplotlib `"none"`: no paint at all, whatever the artist alpha says.
    None,
    /// Authored straight sRGB bytes. The alpha channel is the color's own
    /// alpha, used only when the artist alpha is `None`.
    Color(Srgba8),
}

/// Paint and alpha supplied for one experimental frame slot.
///
/// The integration entry derives the geometry kind, the clip and the prepared
/// draw count from the prepared line plan, so a caller cannot disagree with the
/// resident geometry. A slot with no prepared resident geometry is planned as
/// [`Paint::None`] and performs no pass, even when this value says otherwise.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayerPaint {
    /// Artist frame slot, matching one `draw::frame::FrameSlot`.
    pub slot: u32,
    /// Paint or Matplotlib `"none"`.
    pub paint: Paint,
    /// Matplotlib artist alpha. `None` inherits the color alpha; `Some(a)`
    /// overrides it, including `Some(0.0)`.
    pub alpha: Option<f32>,
}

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
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArtistLayer {
    /// Caller-assigned frame slot, the same id `draw::order` sorts and
    /// `draw::clip` resolves. Unique within a frame.
    pub slot: u32,
    /// Paint or Matplotlib `"none"`.
    pub paint: Paint,
    /// Matplotlib artist alpha. `None` inherits the color alpha; `Some(a)`
    /// overrides it, including `Some(0.0)`.
    pub alpha: Option<f32>,
    /// Geometry kind, for cost reporting.
    pub geometry: GeometryKind,
}

impl ArtistLayer {
    /// Source alpha before coverage, resolved the Matplotlib way.
    ///
    /// Computed once here so the coverage stage and the composite stage cannot
    /// disagree about it. Returns `0.0` for [`Paint::None`].
    pub fn resolved_source_alpha(&self) -> f32 {
        match self.paint {
            Paint::None => 0.0,
            Paint::Color(color) => match self.alpha {
                Some(alpha) => alpha.clamp(0.0, 1.0),
                None => color.alpha(),
            },
        }
    }

    /// Painted color, if any.
    pub const fn source_color(&self) -> Option<Srgba8> {
        match self.paint {
            Paint::None => None,
            Paint::Color(color) => Some(color),
        }
    }

    /// Whether the layer can change a pixel before coverage is considered.
    pub fn is_visible(&self) -> bool {
        self.resolved_source_alpha() > 0.0
    }
}

/// Why a layer produced no work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipReason {
    /// Resolved source alpha is zero, so the composite cannot change a pixel.
    ZeroAlpha,
    /// The resolved clip has no visible area.
    EmptyClip,
}

/// Background clear for the scene target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Background {
    /// Clear color. Alpha below 255 makes the frame transparent.
    pub color: Srgba8,
}

impl Background {
    /// Opaque black.
    pub const BLACK: Self = Self {
        color: Srgba8::BLACK,
    };

    /// Opaque white, the current offscreen default.
    pub const WHITE: Self = Self {
        color: Srgba8::WHITE,
    };

    /// Fully transparent background.
    pub const TRANSPARENT: Self = Self {
        color: Srgba8::TRANSPARENT,
    };

    /// Clear value for an `Rgba8Unorm` scene target.
    ///
    /// The target stores encoded premultiplied values, so the authored color is
    /// premultiplied by its own alpha before it becomes a clear value. For an
    /// opaque color this is the identity, which is why the same formula serves
    /// both backgrounds. Passing linear-light values to an sRGB target, or
    /// encoded straight values to a premultiplied buffer, are both contract
    /// violations.
    pub fn clear_value(self) -> [f64; 4] {
        let stored = self.color.premultiplied(self.color.alpha());
        [
            f64::from(stored.r) / 255.0,
            f64::from(stored.g) / 255.0,
            f64::from(stored.b) / 255.0,
            f64::from(stored.a) / 255.0,
        ]
    }

    /// Whether the frame stores premultiplied values and needs a demultiply on
    /// readback.
    pub fn is_transparent(self) -> bool {
        self.color.a < 255
    }
}

/// One plan entry: the artist and the clip resolved for its slot.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlanEntry {
    /// The artist.
    pub layer: ArtistLayer,
    /// Clip outcome resolved for the same slot.
    pub clip: ClipOutcome,
}

/// Ordered artists plus the background for one frame.
#[derive(Debug)]
pub struct CompositePlan {
    background: Background,
    entries: Vec<PlanEntry>,
}

impl CompositePlan {
    /// Empty plan with a background.
    pub fn new(background: Background) -> Self {
        Self {
            background,
            entries: Vec::new(),
        }
    }

    /// Background clear for this frame.
    pub const fn background(&self) -> Background {
        self.background
    }

    /// Append an entry in composite order.
    ///
    /// Rejects a duplicate slot, a non-finite or out-of-range alpha, and a plan
    /// larger than [`MAX_ARTISTS_PER_FRAME`]. `clip` must be the outcome
    /// `draw::clip` resolved for this same slot.
    pub fn push(&mut self, layer: ArtistLayer, clip: ClipOutcome) -> Result<(), CompositeError> {
        if let Some(alpha) = layer.alpha {
            if !alpha.is_finite() {
                return Err(CompositeError::InvalidAlpha);
            }
            if !(0.0..=1.0).contains(&alpha) {
                return Err(CompositeError::AlphaOutOfRange { alpha });
            }
        }
        if self.entries.len() >= MAX_ARTISTS_PER_FRAME {
            return Err(CompositeError::TooManyArtists {
                limit: MAX_ARTISTS_PER_FRAME,
            });
        }
        if self
            .entries
            .iter()
            .any(|entry| entry.layer.slot == layer.slot)
        {
            return Err(CompositeError::DuplicateSlot { slot: layer.slot });
        }
        self.entries.push(PlanEntry { layer, clip });
        Ok(())
    }

    /// Entries in composite order.
    pub fn entries(&self) -> &[PlanEntry] {
        &self.entries
    }

    /// One entry by draw position.
    pub fn entry(&self, index: usize) -> Option<&PlanEntry> {
        self.entries.get(index)
    }

    /// Whether the frame has no layer.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Whether this frame needs the coverage/composite route.
    ///
    /// The default opaque path stays in place while every visible entry has a
    /// resolved source alpha of exactly one. One translucent entry selects the
    /// ordered coverage route for the whole frame, so opaque and transparent
    /// artists keep their interleaved order and one colour protocol. A fully
    /// clipped or zero-alpha translucent entry still selects the route; the
    /// cost is one unused coverage path, never a wrong order.
    pub fn needs_composite_route(&self) -> bool {
        self.entries
            .iter()
            .any(|entry| entry.layer.is_visible() && entry.layer.resolved_source_alpha() < 1.0)
    }

    /// Decide whether one entry produces work.
    ///
    /// `Ok(())` means "encode a coverage pass and a composite pass". `Err`
    /// means "encode nothing for this entry", which keeps a zero alpha or an
    /// empty clip free of passes.
    pub fn drawable(entry: &PlanEntry, target: ClipTarget) -> Result<(), SkipReason> {
        if !entry.layer.is_visible() {
            return Err(SkipReason::ZeroAlpha);
        }
        match entry.clip.action(target) {
            ScissorAction::Set(_) => Ok(()),
            ScissorAction::SkipDraw => Err(SkipReason::EmptyClip),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::blend::Srgba8;
    use super::{ArtistLayer, Background, CompositePlan, GeometryKind, Paint, SkipReason};
    use crate::draw::clip::{ClipOutcome, ClipTarget, ScissorRect};

    fn target() -> ClipTarget {
        match ClipTarget::new(64, 64) {
            Ok(target) => target,
            Err(error) => panic!("{error}"),
        }
    }

    fn color(a: u8) -> Srgba8 {
        Srgba8 {
            r: 214,
            g: 39,
            b: 40,
            a,
        }
    }

    fn layer(alpha: Option<f32>) -> ArtistLayer {
        layer_at(1, 128, alpha)
    }

    /// One artist at an explicit slot with an explicit paint colour alpha.
    fn layer_at(slot: u32, color_alpha: u8, alpha: Option<f32>) -> ArtistLayer {
        ArtistLayer {
            slot,
            paint: Paint::Color(color(color_alpha)),
            alpha,
            geometry: GeometryKind::Line,
        }
    }

    /// An artist whose paint and resolved alpha are both fully opaque.
    fn opaque_layer(slot: u32) -> ArtistLayer {
        layer_at(slot, 255, None)
    }

    /// An artist whose paint is opaque and whose artist alpha is one half.
    fn translucent_layer(slot: u32) -> ArtistLayer {
        layer_at(slot, 255, Some(0.5))
    }

    #[test]
    fn explicit_alpha_overrides_the_color_alpha() {
        assert!((layer(Some(0.5)).resolved_source_alpha() - 0.5).abs() < 1e-6);
        assert!((layer(Some(1.0)).resolved_source_alpha() - 1.0).abs() < 1e-6);
    }

    #[test]
    fn missing_alpha_inherits_the_color_alpha() {
        assert!((layer(None).resolved_source_alpha() - 128.0 / 255.0).abs() < 1e-6);
    }

    #[test]
    fn explicit_zero_is_honoured_and_none_stays_invisible() {
        assert!(!layer(Some(0.0)).is_visible());
        let none = ArtistLayer {
            slot: 2,
            paint: Paint::None,
            alpha: Some(1.0),
            geometry: GeometryKind::Line,
        };
        assert_eq!(none.resolved_source_alpha(), 0.0);
        assert!(!none.is_visible());
        assert_eq!(none.source_color(), None);
    }

    #[test]
    fn plan_rejects_repeated_slots_and_bad_alpha() {
        let mut plan = CompositePlan::new(Background::WHITE);
        assert!(plan.push(layer(None), ClipOutcome::Unclipped).is_ok());
        assert!(matches!(
            plan.push(layer(None), ClipOutcome::Unclipped),
            Err(super::super::CompositeError::DuplicateSlot { slot: 1 })
        ));
        let out_of_range = ArtistLayer {
            slot: 3,
            alpha: Some(1.5),
            ..layer(None)
        };
        assert!(matches!(
            plan.push(out_of_range, ClipOutcome::Unclipped),
            Err(super::super::CompositeError::AlphaOutOfRange { .. })
        ));
        let not_finite = ArtistLayer {
            slot: 4,
            alpha: Some(f32::NAN),
            ..layer(None)
        };
        assert!(matches!(
            plan.push(not_finite, ClipOutcome::Unclipped),
            Err(super::super::CompositeError::InvalidAlpha)
        ));
    }

    #[test]
    fn one_translucent_layer_selects_the_ordered_route() {
        let mut opaque = CompositePlan::new(Background::WHITE);
        assert!(opaque.push(opaque_layer(0), ClipOutcome::Unclipped).is_ok());
        assert!(!opaque.needs_composite_route());

        let mut mixed = CompositePlan::new(Background::WHITE);
        assert!(mixed.push(opaque_layer(0), ClipOutcome::Unclipped).is_ok());
        assert!(
            mixed
                .push(translucent_layer(1), ClipOutcome::Unclipped)
                .is_ok()
        );
        assert!(mixed.needs_composite_route());

        // An absent artist alpha inherits the paint alpha, so this layer is
        // translucent even though no artist alpha was supplied.
        let mut inherited = CompositePlan::new(Background::WHITE);
        assert!(
            inherited
                .push(layer_at(0, 128, None), ClipOutcome::Unclipped)
                .is_ok()
        );
        assert!(inherited.needs_composite_route());

        let mut hidden = CompositePlan::new(Background::WHITE);
        assert!(
            hidden
                .push(layer_at(0, 255, Some(0.0)), ClipOutcome::Unclipped)
                .is_ok()
        );
        assert!(!hidden.needs_composite_route());
    }

    #[test]
    fn transparent_background_clear_is_premultiplied() {
        let background = Background {
            color: Srgba8 {
                r: 255,
                g: 0,
                b: 0,
                a: 128,
            },
        };
        assert!(background.is_transparent());
        let clear = background.clear_value();
        assert!((clear[0] - 128.0 / 255.0).abs() < 1e-6);
        assert_eq!(clear[1], 0.0);
        assert!((clear[3] - 128.0 / 255.0).abs() < 1e-6);
        assert!(!Background::WHITE.is_transparent());
        assert_eq!(Background::WHITE.clear_value(), [1.0, 1.0, 1.0, 1.0]);
    }

    #[test]
    fn drawable_uses_the_resolved_clip_and_source_alpha() {
        let entry = super::PlanEntry {
            layer: layer(Some(0.5)),
            clip: ClipOutcome::Unclipped,
        };
        assert_eq!(CompositePlan::drawable(&entry, target()), Ok(()));

        let empty = super::PlanEntry {
            layer: layer(Some(0.5)),
            clip: ClipOutcome::Empty,
        };
        assert_eq!(
            CompositePlan::drawable(&empty, target()),
            Err(SkipReason::EmptyClip)
        );

        let invisible = super::PlanEntry {
            layer: layer(Some(0.0)),
            clip: ClipOutcome::Unclipped,
        };
        assert_eq!(
            CompositePlan::drawable(&invisible, target()),
            Err(SkipReason::ZeroAlpha)
        );

        let clipped = super::PlanEntry {
            layer: layer(Some(0.5)),
            clip: ScissorRect::new(2, 2, 8, 8)
                .map(ClipOutcome::Scissor)
                .unwrap_or_else(|error| panic!("{error}")),
        };
        assert_eq!(CompositePlan::drawable(&clipped, target()), Ok(()));
    }
}
