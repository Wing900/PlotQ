//! Pure support checks for the ordered MSAA depth route.
//!
//! These checks run before prepare, resource creation or submission, so an
//! unsupported frame fails without touching ordered-route state.

use std::fmt;

use crate::draw::frame::FrameSlot;
use crate::render::primitives::stroke::{CurveRenderRequest, LineRenderRequest};

/// Why a frame cannot use the ordered MSAA depth route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DepthUnsupported {
    /// The renderer was not created with MSAA4.
    SampleCount {
        /// Actual sample count.
        actual: u32,
    },
    /// A curve path requested dash. Line dashes are supported; a dashed curve
    /// stays a typed rejection because the curve flatten stage has no dash
    /// phase input.
    DashCurve {
        /// Frame slot of the first dashed path request.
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
}

impl fmt::Display for DepthUnsupported {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SampleCount { actual } => write!(
                f,
                "ordered MSAA depth requires sample_count=4, renderer has {actual}"
            ),
            Self::DashCurve { slot } => {
                write!(
                    f,
                    "path slot {slot} requests dash; dashed curves stay unsupported on the depth route"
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
        }
    }
}

impl std::error::Error for DepthUnsupported {}

/// Check whether one frame can use the ordered MSAA depth route.
///
/// `sample_count` is the renderer's actual color sample count. `background` is
/// straight sRGB8; every alpha value is accepted, including a fully
/// transparent background, because the route stores premultiplied encoded
/// bytes and clears with the premultiplied background. The artist count
/// includes lines and curves. Structural slot validation stays with the frame
/// planner.
///
/// Line dashes are accepted: the depth route draws them through a depth
/// variant of the dash render stage, with one constant depth per artist.
/// Dashed curves stay a typed rejection.
///
/// Any background alpha is accepted, including a fully transparent one. The
/// clear carries the background premultiplied and the MSAA resolve averages the
/// samples per channel, so a transparent frame resolves to premultiplied RGBA
/// that is zero outside the strokes.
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
    let _ = background;
    let artists = lines.len().saturating_add(paths.len());
    if artists > 65_536 {
        return Err(DepthUnsupported::ArtistLimit {
            artists: u32::try_from(artists).unwrap_or(u32::MAX),
            limit: 65_536,
        });
    }
    for (index, request) in paths.iter().enumerate() {
        if request.dash.is_some() {
            return Err(DepthUnsupported::DashCurve {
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

#[cfg(test)]
mod tests {
    use super::DepthUnsupported;
    use crate::model::{Line2D, LineData, LineId, LineStyle};
    use crate::render::primitives::stroke::{
        LineCap, LineDash, LineJoin, LineRenderRequest, LineView,
    };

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
    fn sample_count_is_checked_first() -> TestResult {
        let line = test_line()?;
        let request = line_request(&line, false)?;
        assert_eq!(
            super::check_support(1, [255; 4], &[request], &[]),
            Err(DepthUnsupported::SampleCount { actual: 1 })
        );
        Ok(())
    }

    #[test]
    fn transparent_background_is_supported() -> TestResult {
        let line = test_line()?;
        let request = line_request(&line, false)?;
        // Every background alpha is accepted: the route clears with the
        // premultiplied background and stores premultiplied encoded bytes.
        for alpha in [0_u8, 1, 128, 254, 255] {
            assert_eq!(
                super::check_support(4, [255, 255, 255, alpha], &[request], &[]),
                Ok(()),
                "background alpha {alpha}"
            );
        }
        Ok(())
    }

    #[test]
    fn line_dash_is_supported_by_the_depth_route() -> TestResult {
        let line = test_line()?;
        let request = line_request(&line, true)?;
        assert_eq!(super::check_support(4, [255; 4], &[request], &[]), Ok(()));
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
