//! Renderer construction configuration.
//!
//! One [`RendererConfig`] carries every construction-time choice a renderer
//! makes: canvas size and background, antialiasing, storage organization,
//! translucent-frame route and the short-line batching switch. Both
//! [`crate::render::OffscreenRenderer`] and
//! [`crate::render::SurfaceRenderer`] take it, so a caller that switches between
//! an offscreen target and a window keeps one configuration value.

#[cfg(feature = "experimental-depth")]
use super::TransparentStrategy;
use super::{Antialiasing, LineInstancing};

/// Storage organization for solid line resources.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StorageStrategy {
    /// Every line owns its own point, run-id and uniform buffers.
    PerLine,
    /// Solid lines share one storage arena.
    ///
    /// The arena keeps the same geometry, draw count and painter order and
    /// changes only how point, run-id and uniform storage is organized. Dash
    /// and curve lines keep their own buffers.
    #[default]
    SharedArena,
}

impl StorageStrategy {
    /// Whether this strategy routes solid lines through the shared arena.
    pub const fn uses_arena(self) -> bool {
        matches!(self, Self::SharedArena)
    }
}

/// Everything a renderer needs at construction time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RendererConfig {
    /// Target width in physical pixels; must be positive.
    pub width: u32,
    /// Target height in physical pixels; must be positive.
    pub height: u32,
    /// Opaque background, sRGB8 `[r, g, b, a]`.
    pub background_srgb8: [u8; 4],
    /// Requested antialiasing; unsupported requests fail instead of falling back.
    pub antialiasing: Antialiasing,
    /// Solid line storage organization.
    pub storage: StorageStrategy,
    /// Route used by the translucent frame entry.
    #[cfg(feature = "experimental-depth")]
    pub transparent: TransparentStrategy,
    /// Short-line instancing switch for the depth route.
    pub instancing: LineInstancing,
}

impl Default for RendererConfig {
    fn default() -> Self {
        Self {
            width: 640,
            height: 480,
            background_srgb8: [255, 255, 255, 255],
            antialiasing: Antialiasing::Msaa4,
            storage: StorageStrategy::default(),
            #[cfg(feature = "experimental-depth")]
            transparent: TransparentStrategy::default(),
            instancing: LineInstancing::default(),
        }
    }
}

impl RendererConfig {
    /// Same canvas and background, every other choice at its default.
    pub fn new(width: u32, height: u32, background_srgb8: [u8; 4]) -> Self {
        Self {
            width,
            height,
            background_srgb8,
            ..Self::default()
        }
    }
}
