//! Pure support checks for the ordered MSAA depth route.
//!
//! These checks run before prepare, resource creation or submission, so `Auto`
//! can pick the composite path without touching depth state.

use std::fmt;

use crate::draw::frame::FrameSlot;
use crate::render::line::{CurveRenderRequest, LineRenderRequest};

/// Why a frame cannot use the ordered MSAA depth route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DepthUnsupported {
    /// The renderer was not created with MSAA4.
    SampleCount {
        /// Actual sample count.
        actual: u32,
    },
    /// The depth route requires an opaque background.
    TransparentBackground,
    /// A line artist requested dash; the depth route has no dash pipeline.
    Dash {
        /// Frame slot of the first dash request.
        slot: u32,
    },
    /// The frame has more artists than the painter-rank bound.
    ArtistLimit {
        /// Artist count in the frame.
        artists: u32,
        /// Maximum supported count.
        limit: u32,
    },
    /// The slot list does not hold exactly one slot per line and path.
    SlotCount {
        /// Expected slot count, one per line and path.
        expected: u32,
        /// Supplied slot count.
        actual: u32,
    },
    /// A caller supplied a `LayerPaint` override that the style-driven depth
    /// route cannot reproduce.
    LayerOverride {
        /// Frame slot with the override.
        slot: u32,
    },
}

impl fmt::Display for DepthUnsupported {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SampleCount { actual } => write!(
                f,
                "ordered MSAA depth requires sample_count=4, renderer has {actual}"
            ),
            Self::TransparentBackground => {
                f.write_str("ordered MSAA depth requires an opaque background")
            }
            Self::Dash { slot } => {
                write!(
                    f,
                    "artist slot {slot} requests dash; depth has no dash pipeline"
                )
            }
            Self::ArtistLimit { artists, limit } => write!(
                f,
                "frame has {artists} artists; ordered MSAA depth supports at most {limit}"
            ),
            Self::SlotCount { expected, actual } => write!(
                f,
                "frame has {actual} slots for {expected} artists; depth requires one slot per artist"
            ),
            Self::LayerOverride { slot } => write!(
                f,
                "artist slot {slot} has a LayerPaint override; depth consumes request style"
            ),
        }
    }
}

impl std::error::Error for DepthUnsupported {}

/// Check whether one frame can use the ordered MSAA depth route.
///
/// `sample_count` is the renderer's actual color sample count. `background` is
/// straight sRGB8; alpha must be 255. The artist count includes lines and
/// curves. Structural slot validation stays with the frame planner.
pub fn check_support(
    sample_count: u32,
    background: [u8; 4],
    lines: &[LineRenderRequest<'_>],
    paths: &[CurveRenderRequest<'_>],
) -> Result<(), DepthUnsupported> {
    if sample_count != 4 {
        return Err(DepthUnsupported::SampleCount {
            actual: sample_count,
        });
    }
    if background[3] != 255 {
        return Err(DepthUnsupported::TransparentBackground);
    }
    let artists = lines.len().saturating_add(paths.len());
    if artists > 65_536 {
        return Err(DepthUnsupported::ArtistLimit {
            artists: u32::try_from(artists).unwrap_or(u32::MAX),
            limit: 65_536,
        });
    }
    for (index, request) in lines.iter().enumerate() {
        if request.dash.is_some() {
            return Err(DepthUnsupported::Dash {
                slot: u32::try_from(index).unwrap_or(u32::MAX),
            });
        }
    }
    for (index, request) in paths.iter().enumerate() {
        if request.dash.is_some() {
            return Err(DepthUnsupported::Dash {
                slot: u32::try_from(index).unwrap_or(u32::MAX),
            });
        }
    }
    Ok(())
}

/// Check that one slot is supplied per line and path.
///
/// The depth route assigns one constant depth per ordered slot, so a missing or
/// extra slot would shift every later artist's depth. Structural slot rules
/// (dense ids, explicit targets, finite zorders) stay with the frame planner.
pub fn check_slots(
    lines: &[LineRenderRequest<'_>],
    paths: &[CurveRenderRequest<'_>],
    slots: &[FrameSlot],
) -> Result<(), DepthUnsupported> {
    let expected = lines.len().saturating_add(paths.len());
    if slots.len() == expected {
        Ok(())
    } else {
        Err(DepthUnsupported::SlotCount {
            expected: u32::try_from(expected).unwrap_or(u32::MAX),
            actual: u32::try_from(slots.len()).unwrap_or(u32::MAX),
        })
    }
}

/// Reject frames whose `LayerPaint` overrides cannot be reproduced by the
/// style-driven depth route.
///
/// A zero-length override list is accepted. Any override entry is rejected:
/// the depth route draws request style colors, so callers that need paint
/// overrides stay on the composite path.
#[cfg(feature = "experimental-composite")]
pub fn check_layer_overrides(layers: usize) -> Result<(), DepthUnsupported> {
    if layers == 0 {
        Ok(())
    } else {
        Err(DepthUnsupported::LayerOverride { slot: 0 })
    }
}

#[cfg(test)]
mod tests {
    use super::DepthUnsupported;
    use crate::model::{Line2D, LineData, LineId, LineStyle};
    use crate::render::line::{LineCap, LineDash, LineJoin, LineRenderRequest, LineView};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn line_request<'a>(
        line: &'a Line2D,
        dash: bool,
    ) -> Result<LineRenderRequest<'a>, Box<dyn std::error::Error>> {
        let view = LineView::from_ranges([0.0, 1.0], [0.0, 1.0], [64.0, 64.0], 100.0)?;
        let dash = if dash {
            Some(LineDash::new(
                &[2.0, 2.0],
                0.0,
                LineCap::Butt,
                LineJoin::Miter,
                4.0,
            )?)
        } else {
            None
        };
        Ok(LineRenderRequest {
            line,
            view,
            appearance: Default::default(),
            dash,
        })
    }

    fn test_line() -> Result<Line2D, Box<dyn std::error::Error>> {
        Ok(Line2D::new(
            LineId::new(1),
            LineData::from_points(vec![[0.0, 0.0], [1.0, 1.0]]),
            LineStyle::default(),
        )?)
    }

    #[test]
    fn sample_count_and_background_are_checked_first() -> TestResult {
        let line = test_line()?;
        let request = line_request(&line, false)?;
        assert_eq!(
            super::check_support(1, [255; 4], &[request], &[]),
            Err(DepthUnsupported::SampleCount { actual: 1 })
        );
        assert_eq!(
            super::check_support(4, [255, 255, 255, 128], &[request], &[]),
            Err(DepthUnsupported::TransparentBackground)
        );
        Ok(())
    }

    #[test]
    fn dash_is_rejected_by_slot() -> TestResult {
        let line = test_line()?;
        let request = line_request(&line, true)?;
        assert_eq!(
            super::check_support(4, [255; 4], &[request], &[]),
            Err(DepthUnsupported::Dash { slot: 0 })
        );
        Ok(())
    }

    #[test]
    fn slot_count_must_match_the_artist_count() -> TestResult {
        let line = test_line()?;
        let request = line_request(&line, false)?;
        assert_eq!(
            super::check_slots(&[request], &[], &[]),
            Err(DepthUnsupported::SlotCount {
                expected: 1,
                actual: 0
            })
        );
        Ok(())
    }
}
