//! Scene definitions: the marker point sets the spike draws.
//!
//! Every scene is deterministic and described by data-space coordinates, so the
//! same scene can be rendered by the GPU candidate and by Agg and compared
//! pixel for pixel after one shared view mapping.
//!
//! # Scene families
//!
//! - correctness: one marker per shape at a known size, an outlined marker, a
//!   subpixel marker, a tiny and a huge marker, a large-offset marker, an
//!   overlapping pair, and a multi-Collection interleaved set.
//! - scale: 1k, 10k, 100k and 1M points, uniform or highly overlapping, at a
//!   small and a large size.

use std::f64::consts::TAU;

use crate::candidate::request::{MarkerShape, MarkerView};

/// One marker point in data space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MarkerPoint {
    /// Data-space position.
    pub position: [f64; 2],
    /// Marker size in points squared, Matplotlib's `s`.
    pub size: f64,
}

/// How a scale scene distributes its points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SceneLayout {
    /// A jittered grid over the data box.
    Uniform,
    /// A tight cluster around the centre, so markers overlap heavily.
    Overlapping,
}

/// One marker scene.
#[derive(Debug, Clone, PartialEq)]
pub struct MarkerScene {
    /// Human-readable scene name.
    pub name: &'static str,
    /// Points in data space.
    pub points: Vec<MarkerPoint>,
    /// Shape every point uses.
    pub shape: MarkerShape,
    /// Whether the scene is expected to be rejected, and by which rule.
    pub expected: Expectation,
}

/// What the spike expects for a scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expectation {
    /// A legal scene that must render.
    Renders,
    /// A typed rejection.
    Rejects,
}

/// The correctness scenes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SceneKind {
    /// One circle at the centre.
    Circle,
    /// One square at the centre.
    Square,
    /// One triangle at the centre.
    Triangle,
    /// One outlined circle: dark edge over a light face.
    Outlined,
    /// One marker one pixel across.
    Subpixel,
    /// One marker two pixels across.
    Tiny,
    /// One marker 200 pixels across.
    Huge,
    /// One marker at a large data offset, still inside the viewport.
    LargeOffset,
    /// Sixteen markers one pixel across, each on its own pixel.
    SubpixelGrid,
    /// Three translucent markers at one centre, one Collection.
    Stacked,
    /// Two translucent markers that overlap.
    Overlap,
    /// Two Collections, interleaved in painter order.
    Interleaved,
    /// A marker whose size is negative.
    NegativeSize,
    /// A marker whose position is not finite.
    NonFinite,
}

/// Build one correctness scene in data space.
pub fn marker_scene(kind: SceneKind) -> MarkerScene {
    let centre = [0.0, 0.0];
    match kind {
        SceneKind::Circle => MarkerScene {
            name: "circle",
            points: vec![MarkerPoint {
                position: centre,
                size: 900.0,
            }],
            shape: MarkerShape::Circle,
            expected: Expectation::Renders,
        },
        SceneKind::Square => MarkerScene {
            name: "square",
            points: vec![MarkerPoint {
                position: centre,
                size: 900.0,
            }],
            shape: MarkerShape::Square,
            expected: Expectation::Renders,
        },
        SceneKind::Triangle => MarkerScene {
            name: "triangle",
            points: vec![MarkerPoint {
                position: centre,
                size: 900.0,
            }],
            shape: MarkerShape::Triangle,
            expected: Expectation::Renders,
        },
        SceneKind::Outlined => MarkerScene {
            name: "outlined",
            points: vec![MarkerPoint {
                position: centre,
                size: 900.0,
            }],
            shape: MarkerShape::Circle,
            expected: Expectation::Renders,
        },
        SceneKind::Subpixel => MarkerScene {
            name: "subpixel",
            // s = 0.5184 -> k = 0.72 * 100 / 72 = 1.0 px
            points: vec![MarkerPoint {
                position: centre,
                size: 0.5184,
            }],
            shape: MarkerShape::Circle,
            expected: Expectation::Renders,
        },
        SceneKind::Tiny => MarkerScene {
            name: "tiny",
            points: vec![MarkerPoint {
                position: centre,
                size: 2.0736,
            }],
            shape: MarkerShape::Circle,
            expected: Expectation::Renders,
        },
        SceneKind::Huge => MarkerScene {
            name: "huge",
            points: vec![MarkerPoint {
                position: centre,
                size: 20_736.0,
            }],
            shape: MarkerShape::Circle,
            expected: Expectation::Renders,
        },
        SceneKind::LargeOffset => MarkerScene {
            name: "large-offset",
            // A point a million data units out, with a camera that puts it back
            // inside the viewport. The marker is at the same display pixel as
            // the origin scene, so the comparison proves the anchor-local
            // `f64` to `f32` path, which a point outside the viewport cannot.
            points: vec![MarkerPoint {
                position: [1.0e6, -1.0e6],
                size: 900.0,
            }],
            shape: MarkerShape::Circle,
            expected: Expectation::Renders,
        },
        SceneKind::SubpixelGrid => MarkerScene {
            name: "subpixel-grid",
            // s = 8.2944 -> k = 4.0 px at dpi 100, a 4x4 block of markers four
            // pixels apart, so each one covers its own 4x4 patch and a marker
            // that rounds away is a visible hole rather than a sub-pixel
            // coverage difference.
            points: (0..16)
                .map(|index| MarkerPoint {
                    position: [
                        -0.06 + 0.04 * f64::from(index % 4),
                        -0.06 + 0.04 * f64::from(index / 4),
                    ],
                    size: 8.2944,
                })
                .collect(),
            shape: MarkerShape::Circle,
            expected: Expectation::Renders,
        },
        SceneKind::Stacked => MarkerScene {
            name: "stacked",
            // Three translucent markers on one centre, 120 px, 90 px and 60 px
            // across, so each annulus is an order-sensitive blend: the innermost
            // pixel is the composite of all three and the outermost of one.
            // A Collection whose markers all share one depth plane must still
            // composite them in draw order.
            points: vec![
                MarkerPoint {
                    position: centre,
                    size: 7464.96,
                },
                MarkerPoint {
                    position: centre,
                    size: 4199.04,
                },
                MarkerPoint {
                    position: centre,
                    size: 1866.24,
                },
            ],
            shape: MarkerShape::Circle,
            expected: Expectation::Renders,
        },
        SceneKind::Overlap => MarkerScene {
            name: "overlap",
            points: vec![
                MarkerPoint {
                    position: [-0.2, 0.0],
                    size: 3600.0,
                },
                MarkerPoint {
                    position: [0.2, 0.0],
                    size: 3600.0,
                },
            ],
            shape: MarkerShape::Circle,
            expected: Expectation::Renders,
        },
        SceneKind::Interleaved => MarkerScene {
            name: "interleaved",
            points: vec![
                MarkerPoint {
                    position: [-0.5, 0.0],
                    size: 2500.0,
                },
                MarkerPoint {
                    position: [0.5, 0.0],
                    size: 2500.0,
                },
            ],
            shape: MarkerShape::Square,
            expected: Expectation::Renders,
        },
        SceneKind::NegativeSize => MarkerScene {
            name: "negative-size",
            points: vec![MarkerPoint {
                position: centre,
                size: -4.0,
            }],
            shape: MarkerShape::Circle,
            expected: Expectation::Rejects,
        },
        SceneKind::NonFinite => MarkerScene {
            name: "non-finite",
            points: vec![MarkerPoint {
                position: [f64::NAN, 0.0],
                size: 900.0,
            }],
            shape: MarkerShape::Circle,
            expected: Expectation::Rejects,
        },
    }
}

/// Build one scale scene with `count` points.
///
/// `Uniform` spreads points over the data box with a deterministic jitter;
/// `Overlapping` puts them in a tight gaussian-ish blob around the centre so
/// every marker covers its neighbours. `size` is Matplotlib's `s` in points
/// squared.
pub fn scale_scene(layout: SceneLayout, count: usize, size: f64) -> Vec<MarkerPoint> {
    let mut points = Vec::with_capacity(count);
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) as f64 / (1_u64 << 53) as f64
    };
    for index in 0..count {
        let position = match layout {
            SceneLayout::Uniform => {
                let grid = (count as f64).sqrt().ceil() as usize;
                let column = index % grid;
                let row = index / grid;
                let step = 1.0 / grid as f64;
                [
                    -0.5 + (column as f64 + 0.5) * step + (next() - 0.5) * step * 0.5,
                    -0.5 + (row as f64 + 0.5) * step + (next() - 0.5) * step * 0.5,
                ]
            }
            SceneLayout::Overlapping => {
                let angle = TAU * next();
                let radius = 0.02 * next().sqrt();
                [radius * angle.cos(), radius * angle.sin()]
            }
        };
        points.push(MarkerPoint { position, size });
    }
    points
}

/// The shared view the spike draws every scene with.
///
/// Data space `[-1, 1] x [-1, 1]` maps onto the target inset by 10 %, so a
/// marker at the data edge still has room for its radius and a clip rectangle
/// has room to bite.
pub fn shared_view(width: u32, height: u32, dpi: f64) -> MarkerView {
    let inset = 0.1 * f64::from(width.min(height));
    let span = 2.0;
    let scale_x = (f64::from(width) - 2.0 * inset) / span;
    let scale_y = (f64::from(height) - 2.0 * inset) / span;
    MarkerView {
        scale_x,
        scale_y,
        origin: [f64::from(width) * 0.5, f64::from(height) * 0.5],
        width,
        height,
        dpi,
    }
}

#[cfg(test)]
mod tests {
    use super::{Expectation, SceneKind, SceneLayout, marker_scene, scale_scene, shared_view};
    use crate::candidate::request::MarkerShape;

    #[test]
    fn correctness_scenes_carry_their_shape() {
        assert_eq!(marker_scene(SceneKind::Circle).shape, MarkerShape::Circle);
        assert_eq!(marker_scene(SceneKind::Square).shape, MarkerShape::Square);
        assert_eq!(
            marker_scene(SceneKind::Triangle).shape,
            MarkerShape::Triangle
        );
    }

    #[test]
    fn subpixel_scene_is_one_pixel_at_dpi_100() {
        let scene = marker_scene(SceneKind::Subpixel);
        let k = scene.points[0].size.sqrt() * 100.0 / 72.0;
        assert!((k - 1.0).abs() < 1e-9, "k = {k}");
    }

    #[test]
    fn huge_scene_is_two_hundred_pixels_at_dpi_100() {
        let scene = marker_scene(SceneKind::Huge);
        let k = scene.points[0].size.sqrt() * 100.0 / 72.0;
        assert!((k - 200.0).abs() < 1e-9, "k = {k}");
    }

    #[test]
    fn rejection_scenes_are_marked() {
        assert_eq!(
            marker_scene(SceneKind::NegativeSize).expected,
            Expectation::Rejects
        );
        assert_eq!(
            marker_scene(SceneKind::NonFinite).expected,
            Expectation::Rejects
        );
        assert_eq!(
            marker_scene(SceneKind::Circle).expected,
            Expectation::Renders
        );
    }

    #[test]
    fn stacked_scene_nests_three_sizes_on_one_centre() {
        let scene = marker_scene(SceneKind::Stacked);
        assert_eq!(scene.points.len(), 3);
        let px: Vec<f64> = scene
            .points
            .iter()
            .map(|point| point.size.sqrt() * 100.0 / 72.0)
            .collect();
        assert!((px[0] - 120.0).abs() < 1e-6, "outer {px:?}");
        assert!((px[1] - 90.0).abs() < 1e-6, "middle {px:?}");
        assert!((px[2] - 60.0).abs() < 1e-6, "inner {px:?}");
        for point in &scene.points {
            assert_eq!(point.position, [0.0, 0.0]);
        }
    }

    #[test]
    fn scale_scenes_are_deterministic() {
        let a = scale_scene(SceneLayout::Uniform, 1000, 36.0);
        let b = scale_scene(SceneLayout::Uniform, 1000, 36.0);
        assert_eq!(a, b);
        assert_eq!(a.len(), 1000);
    }

    #[test]
    fn overlapping_scene_stays_near_the_centre() {
        let points = scale_scene(SceneLayout::Overlapping, 5000, 36.0);
        for point in &points {
            let radius = (point.position[0].powi(2) + point.position[1].powi(2)).sqrt();
            assert!(radius <= 0.0201, "radius {radius}");
        }
    }

    #[test]
    fn uniform_scene_fills_the_data_box() {
        let points = scale_scene(SceneLayout::Uniform, 1000, 36.0);
        let mut min = [f64::INFINITY; 2];
        let mut max = [f64::NEG_INFINITY; 2];
        for point in &points {
            min[0] = min[0].min(point.position[0]);
            min[1] = min[1].min(point.position[1]);
            max[0] = max[0].max(point.position[0]);
            max[1] = max[1].max(point.position[1]);
        }
        assert!(min[0] < -0.4 && min[1] < -0.4);
        assert!(max[0] > 0.4 && max[1] > 0.4);
    }

    #[test]
    fn shared_view_maps_the_origin_to_the_centre() {
        let view = shared_view(600, 600, 100.0);
        let centre = view.to_display([0.0, 0.0]);
        assert!((centre[0] - 300.0).abs() < 1e-9);
        assert!((centre[1] - 300.0).abs() < 1e-9);
    }

    #[test]
    fn shared_view_keeps_the_data_box_inside_the_target() {
        let view = shared_view(600, 600, 100.0);
        let corner = view.to_display([-1.0, -1.0]);
        assert!(corner[0] >= 59.0 && corner[1] >= 59.0);
        let far = view.to_display([1.0, 1.0]);
        assert!(far[0] <= 541.0 && far[1] <= 541.0);
    }
}
