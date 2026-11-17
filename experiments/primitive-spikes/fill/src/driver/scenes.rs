//! Scene definitions: the polygon and band inputs the spike draws.
//!
//! Every scene is deterministic and described by data-space coordinates, so the
//! same scene can be rendered by the GPU candidate and by Agg and compared
//! pixel for pixel after one shared view mapping.
//!
//! # Scene sizes
//!
//! [`SceneKind`] covers the correctness set (convex, concave, clockwise,
//! repeated point, zero area, self-intersecting, band with NaN, band with a
//! crossing) and the scale set (1/100/1000 regions at 4/32/256 points).

use std::f64::consts::TAU;

use crate::candidate::request::{DisplayRect, FillView};

/// One polygon scene in data space.
#[derive(Debug, Clone, PartialEq)]
pub struct PolygonScene {
    /// Human-readable scene name.
    pub name: &'static str,
    /// Ring points in data space.
    pub points: Vec<[f64; 2]>,
    /// Whether the scene is expected to be rejected, and by which rule.
    pub expected: Expectation,
}

/// What the spike expects for a scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expectation {
    /// A legal mesh that must render.
    Renders,
    /// A typed rejection.
    Rejects,
}

/// One band scene in data space.
#[derive(Debug, Clone, PartialEq)]
pub struct BandScene {
    /// Human-readable scene name.
    pub name: &'static str,
    /// Sample x positions.
    pub x: Vec<f64>,
    /// Lower boundary.
    pub lower: Vec<f64>,
    /// Upper boundary.
    pub upper: Vec<f64>,
    /// Whether the boundaries cross.
    pub crossing: bool,
    /// Sample indices whose value is NaN.
    pub nan_samples: Vec<usize>,
}

/// The scene families the spike runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SceneKind {
    /// A convex regular polygon.
    Convex(usize),
    /// A concave L shape.
    Concave,
    /// A clockwise square.
    Clockwise,
    /// A square with a repeated closing point.
    RepeatedPoint,
    /// A collinear ring with zero area.
    ZeroArea,
    /// A bowtie outline.
    SelfIntersecting,
    /// A band with finite boundaries.
    Band,
    /// A band with NaN samples.
    BandNan,
    /// A band whose boundaries cross.
    BandCrossing,
}

/// Build one polygon scene.
pub fn polygon_scene(kind: SceneKind) -> PolygonScene {
    match kind {
        SceneKind::Convex(sides) => {
            let sides = sides.max(3);
            let mut points = Vec::with_capacity(sides);
            for i in 0..sides {
                let angle = TAU * (i as f64) / (sides as f64);
                points.push([angle.cos(), angle.sin()]);
            }
            PolygonScene {
                name: "convex",
                points,
                expected: Expectation::Renders,
            }
        }
        SceneKind::Concave => PolygonScene {
            name: "concave",
            points: vec![
                [0.0, 0.0],
                [2.0, 0.0],
                [2.0, 0.8],
                [0.8, 0.8],
                [0.8, 2.0],
                [0.0, 2.0],
            ],
            expected: Expectation::Renders,
        },
        SceneKind::Clockwise => PolygonScene {
            name: "clockwise",
            points: vec![[0.0, 0.0], [0.0, 2.0], [2.0, 2.0], [2.0, 0.0]],
            expected: Expectation::Renders,
        },
        SceneKind::RepeatedPoint => PolygonScene {
            name: "repeated-point",
            points: vec![
                [0.0, 0.0],
                [2.0, 0.0],
                [2.0, 0.0],
                [2.0, 2.0],
                [0.0, 2.0],
                [0.0, 0.0],
            ],
            expected: Expectation::Renders,
        },
        SceneKind::ZeroArea => PolygonScene {
            name: "zero-area",
            points: vec![[0.0, 0.0], [1.0, 0.0], [2.0, 0.0]],
            expected: Expectation::Rejects,
        },
        SceneKind::SelfIntersecting => PolygonScene {
            name: "self-intersecting",
            points: vec![[0.0, 0.0], [2.0, 2.0], [2.0, 0.0], [0.0, 2.0]],
            expected: Expectation::Rejects,
        },
        SceneKind::Band | SceneKind::BandNan | SceneKind::BandCrossing => PolygonScene {
            name: "band-as-polygon",
            points: Vec::new(),
            expected: Expectation::Rejects,
        },
    }
}

/// Build one band scene with `samples` samples over the shared view's data box.
///
/// The band spans `x` in `[-1.4, 1.4]` and oscillates inside `[-0.6, 0.6]`, so
/// it stays inside the `[-1.5, 1.5]` data box every scene is drawn in.
pub fn band_scene(kind: SceneKind, samples: usize) -> BandScene {
    let samples = samples.max(2);
    let mut x = Vec::with_capacity(samples);
    let mut lower = Vec::with_capacity(samples);
    let mut upper = Vec::with_capacity(samples);
    for i in 0..samples {
        let t = i as f64 / (samples - 1) as f64;
        x.push(-1.4 + 2.8 * t);
        let base = (t * TAU).sin() * 0.4;
        lower.push(base - 0.2);
        upper.push(base + 0.2);
    }
    let mut crossing = false;
    let mut nan_samples = Vec::new();
    match kind {
        SceneKind::BandNan if samples >= 4 => {
            let middle = samples / 2;
            lower[middle] = f64::NAN;
            upper[middle] = f64::NAN;
            nan_samples.push(middle);
        }
        SceneKind::BandCrossing if samples >= 3 => {
            // A crossing is a run of samples where the upper boundary falls
            // below the lower one. Swapping a single sample would leave two
            // one-sample runs, which are not drawable, so the scene inverts a
            // short span instead.
            let middle = samples / 2;
            let end = (middle + 2).min(samples);
            for index in middle..end {
                std::mem::swap(&mut lower[index], &mut upper[index]);
            }
            crossing = true;
        }
        _ => {}
    }
    BandScene {
        name: match kind {
            SceneKind::BandNan => "band-nan",
            SceneKind::BandCrossing => "band-crossing",
            _ => "band",
        },
        x,
        lower,
        upper,
        crossing,
        nan_samples,
    }
}

/// The shared view the spike draws every scene with.
///
/// Data space `[-1.5, 1.5] x [-1.5, 1.5]` maps onto a 600x600 display square
/// inset by 50 px, so a scene's boundary never touches the target edge and a
/// clip rectangle has room to bite.
pub fn shared_view(width: u32, height: u32) -> FillView {
    let inset = 50.0;
    let span = 3.0;
    let scale_x = (f64::from(width) - 2.0 * inset) / span;
    let scale_y = (f64::from(height) - 2.0 * inset) / span;
    FillView {
        scale_x,
        scale_y,
        origin: [inset + 1.5 * scale_x, inset + 1.5 * scale_y],
        width,
        height,
    }
}

/// The rectangle a band scene occupies in data space.
pub fn band_display_rect(samples: usize) -> DisplayRect {
    let _ = samples;
    DisplayRect {
        min_x: 0.0,
        min_y: -0.4,
        max_x: 1.0,
        max_y: 0.4,
    }
}

#[cfg(test)]
mod tests {
    use super::{SceneKind, band_scene, polygon_scene, shared_view};

    #[test]
    fn convex_scene_has_the_requested_side_count() {
        let scene = polygon_scene(SceneKind::Convex(32));
        assert_eq!(scene.points.len(), 32);
    }

    #[test]
    fn band_nan_scene_marks_its_sample() {
        let scene = band_scene(SceneKind::BandNan, 9);
        assert_eq!(scene.nan_samples, vec![4]);
        assert!(scene.lower[4].is_nan());
    }

    #[test]
    fn shared_view_maps_the_origin_to_the_centre() {
        let view = shared_view(600, 600);
        let centre = view.to_display([0.0, 0.0]);
        assert!((centre[0] - 300.0).abs() < 1e-9);
        assert!((centre[1] - 300.0).abs() < 1e-9);
    }

    #[test]
    fn shared_view_keeps_the_data_box_inside_the_target() {
        let view = shared_view(600, 600);
        let corner = view.to_display([-1.5, -1.5]);
        assert!(corner[0] >= 49.0 && corner[1] >= 49.0);
        let far = view.to_display([1.5, 1.5]);
        assert!(far[0] <= 551.0 && far[1] <= 551.0);
    }
}
