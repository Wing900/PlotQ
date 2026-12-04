//! Integer scissor rectangle and the per-slot pass action.
use super::{ClipError, ClipTarget};

/// Integer scissor rectangle in wgpu framebuffer space.
///
/// Origin is the top-left texel, `+y` points down, and the rect covers pixel
/// indices `[x, x + width) x [y, y + height)`. The four values are exactly the
/// arguments of `wgpu::RenderPass::set_scissor_rect(x, y, width, height)`
/// (wgpu 30.0.1), so applying it is a field copy with no further arithmetic.
///
/// Construction rejects a zero width or height and an `x + width` or
/// `y + height` overflow. wgpu-core validates `x + width <= target width` and
/// `y + height <= target height`
/// (`wgpu-core-30.0.1/src/command/render.rs:3065`); resolution additionally
/// guarantees both bounds against the target it was solved for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScissorRect {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

impl ScissorRect {
    /// Build a scissor rectangle and validate that it is encodable.
    ///
    /// # Errors
    ///
    /// Returns [`ClipError::InvalidScissor`] for a zero width or height, or
    /// when `x + width` or `y + height` overflows `u32`.
    pub fn new(x: u32, y: u32, width: u32, height: u32) -> Result<Self, ClipError> {
        let rejected = || ClipError::InvalidScissor {
            x,
            y,
            width,
            height,
        };
        if width == 0 || height == 0 {
            return Err(rejected());
        }
        x.checked_add(width).ok_or_else(rejected)?;
        y.checked_add(height).ok_or_else(rejected)?;
        Ok(Self {
            x,
            y,
            width,
            height,
        })
    }

    /// Full-target scissor for an already validated, non-empty target.
    pub fn full(target: ClipTarget) -> Self {
        Self {
            x: 0,
            y: 0,
            width: target.width(),
            height: target.height(),
        }
    }

    /// Build from exclusive right/bottom bounds already inside the target.
    ///
    /// Used by resolution after clamping and rounding, where `right > left`,
    /// `bottom > top` and both bounds are at most the target size, so no
    /// failure path exists. Debug builds still assert that precondition.
    pub(super) fn from_bounds(left: u32, top: u32, right: u32, bottom: u32) -> Self {
        debug_assert!(right > left, "clip scissor must have positive width");
        debug_assert!(bottom > top, "clip scissor must have positive height");
        Self {
            x: left,
            y: top,
            width: right - left,
            height: bottom - top,
        }
    }

    /// Left edge in pixel indices.
    pub const fn x(self) -> u32 {
        self.x
    }

    /// Top edge in pixel indices.
    pub const fn y(self) -> u32 {
        self.y
    }

    /// Width in pixels; always positive.
    pub const fn width(self) -> u32 {
        self.width
    }

    /// Height in pixels; always positive.
    pub const fn height(self) -> u32 {
        self.height
    }

    /// Exclusive right edge, `x + width`; cannot overflow by construction.
    pub const fn right(self) -> u32 {
        self.x + self.width
    }

    /// Exclusive bottom edge, `y + height`; cannot overflow by construction.
    pub const fn bottom(self) -> u32 {
        self.y + self.height
    }

    /// Arguments for `wgpu::RenderPass::set_scissor_rect`, in that order.
    pub const fn as_wgpu_tuple(self) -> (u32, u32, u32, u32) {
        (self.x, self.y, self.width, self.height)
    }
}

/// Pass action for one ordered frame slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScissorAction {
    /// Call `set_scissor_rect` with this rect before encoding the slot.
    Set(ScissorRect),
    /// Encode no draws for this slot; leave the scissor state untouched.
    SkipDraw,
}

/// Resolved clip state of one ordered frame slot.
///
/// Exactly one outcome exists per slot, so an Artist's segment, join, cap, dash
/// and curve passes cannot disagree about their clip. `Unclipped` still sets
/// the full-target scissor: wgpu keeps the last scissor rect across draws, so
/// returning to the default requires an explicit call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipOutcome {
    /// No clip was requested for this slot; encode with the full target.
    Unclipped,
    /// The rectangle has no visible area; encode nothing for this slot.
    Empty,
    /// Clip the slot to this integer rectangle.
    Scissor(ScissorRect),
}

impl ClipOutcome {
    /// Convert the outcome into the pass action that applies it.
    ///
    /// `Empty` maps to [`ScissorAction::SkipDraw`] and never to a full-target
    /// restore. `Unclipped` maps to the full-target rect so no previous slot's
    /// scissor can leak into this one.
    pub fn action(self, target: ClipTarget) -> ScissorAction {
        match self {
            Self::Unclipped => ScissorAction::Set(ScissorRect::full(target)),
            Self::Empty => ScissorAction::SkipDraw,
            Self::Scissor(rect) => ScissorAction::Set(rect),
        }
    }

    /// Whether the slot has nothing to draw.
    pub const fn is_empty(self) -> bool {
        matches!(self, Self::Empty)
    }

    /// Scissor rect when the outcome clips to one.
    pub const fn scissor(self) -> Option<ScissorRect> {
        match self {
            Self::Scissor(rect) => Some(rect),
            Self::Unclipped | Self::Empty => None,
        }
    }
}
