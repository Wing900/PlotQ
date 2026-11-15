//! Frozen input scene for the cached dense prepare experiment.
//!
//! One scene: 5000 translucent two-point lines on a 640x480 target at 100 DPI,
//! every endpoint replaced each frame. The geometry formula matches
//! `experiments/2026-11-14-bulk-short-line-update/src/workload.rs`, so the
//! numbers stay comparable with the U3 screening run.
//!
//! The update classes are separated on purpose: a data frame replaces
//! coordinates only, a style frame replaces style only, and a static frame
//! commits nothing. The driver asserts the counts, so a data measurement can
//! never be credited with uniform work it did not isolate.

use matplotlib_gx_core::render::primitives::stroke::{LineCap, LineJoin};

/// Target width in physical pixels.
pub const WIDTH: u32 = 640;
/// Target height in physical pixels.
pub const HEIGHT: u32 = 480;
/// Device pixels per inch.
pub const DPI: f64 = 100.0;
/// Opaque sRGB8 background.
pub const BACKGROUND: [u8; 4] = [255, 255, 255, 255];
/// Stroke width in points, shared by every line.
pub const WIDTH_POINTS: f64 = 1.5;
/// Cap style every line uses.
pub const CAP: LineCap = LineCap::Butt;
/// Join style every line uses.
pub const JOIN: LineJoin = LineJoin::Miter;

/// What one frame changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Update {
    /// Every line gets new coordinates; no style changes.
    Dense,
    /// Only every `stride`-th line gets new coordinates.
    Sparse(u64),
    /// Every line gets a new style; no coordinates change.
    Style,
    /// Nothing changes.
    Static,
}

impl Update {
    /// Stable label for reports and scene ids.
    pub fn label(self) -> &'static str {
        match self {
            Self::Dense => "dense",
            Self::Sparse(100) => "sparse100",
            Self::Sparse(_) => "sparse10",
            Self::Style => "style",
            Self::Static => "static",
        }
    }
}

/// One frozen scene.
#[derive(Debug, Clone)]
pub struct Scene {
    /// Stable id, also the report row name.
    pub id: String,
    /// Line count.
    pub lines: usize,
    /// What a frame changes.
    pub update: Update,
    /// Whether the lines are translucent.
    pub transparent: bool,
}

impl Scene {
    /// Build one scene from its parts.
    pub fn new(lines: usize, update: Update, transparent: bool) -> Self {
        let id = format!(
            "cached-n{lines}-{}-{}",
            if transparent { "transparent" } else { "opaque" },
            update.label()
        );
        Self {
            id,
            lines,
            update,
            transparent,
        }
    }

    /// The decisive scene: 5000 translucent dense lines.
    pub fn decisive() -> Self {
        Self::new(5000, Update::Dense, true)
    }

    /// The correctness matrix, in order.
    pub fn matrix() -> Vec<Self> {
        let mut scenes = vec![Self::decisive()];
        for lines in [1usize, 128, 500, 2000] {
            scenes.push(Self::new(lines, Update::Dense, true));
            scenes.push(Self::new(lines, Update::Dense, false));
        }
        for update in [Update::Sparse(10), Update::Sparse(100)] {
            scenes.push(Self::new(5000, update, true));
            scenes.push(Self::new(5000, update, false));
        }
        for update in [Update::Style, Update::Static] {
            scenes.push(Self::new(5000, update, true));
            scenes.push(Self::new(5000, update, false));
        }
        scenes
    }

    /// Look one scene up by id.
    pub fn by_id(id: &str) -> Result<Self, String> {
        Self::matrix()
            .into_iter()
            .find(|scene| scene.id == id)
            .ok_or_else(|| format!("unknown scene `{id}`"))
    }

    /// Alpha every line carries.
    pub fn alpha(&self) -> f32 {
        if self.transparent { 0.5 } else { 1.0 }
    }

    /// Viewport in physical pixels.
    pub fn viewport(&self) -> [f64; 2] {
        [f64::from(WIDTH), f64::from(HEIGHT)]
    }

    /// Data ranges for one frame.
    pub fn view_ranges(&self) -> ([f64; 2], [f64; 2]) {
        (
            [0.0, f64::from(WIDTH)],
            [0.0, f64::from(HEIGHT)],
        )
    }
}

/// Painter order key for one line.
pub fn zorder(index: usize) -> f64 {
    (index % 7) as f64 * 0.5
}

/// Base coordinates for one line: two endpoints.
pub fn short_points(index: usize) -> Vec<[f64; 2]> {
    let row = (index % 100) as f64;
    let column = (index / 100) as f64;
    let x0 = 8.0 + column * 12.4 + (index % 5) as f64 * 0.7;
    let y0 = 8.0 + row * 4.6;
    vec![[x0, y0], [x0 + 9.0 + (index % 3) as f64, y0 + 2.5]]
}

/// Alternate coordinates for one line: both endpoints move.
pub fn alt_points(base: &[[f64; 2]], index: usize) -> Vec<[f64; 2]> {
    let shift = 0.35 + (index % 4) as f64 * 0.11;
    base.iter()
        .map(|point| [point[0] + shift, point[1] + shift * 0.5])
        .collect()
}

/// Style color for one line at one alpha.
pub fn palette_color(index: usize, alpha: f32) -> [f32; 4] {
    let table = [
        [0.12_f32, 0.34, 0.72],
        [0.72, 0.18, 0.22],
        [0.16, 0.56, 0.30],
        [0.55, 0.24, 0.66],
        [0.86, 0.52, 0.10],
        [0.10, 0.58, 0.62],
        [0.30, 0.30, 0.34],
    ];
    let color = table[index % table.len()];
    [color[0], color[1], color[2], alpha]
}

/// Deterministic byte description of a scene, for the result record.
pub fn scene_bytes(scene: &Scene) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(scene.id.as_bytes());
    bytes.extend_from_slice(&(scene.lines as u64).to_le_bytes());
    bytes.push(u8::from(scene.transparent));
    for index in 0..scene.lines.min(64) {
        for point in short_points(index) {
            bytes.extend_from_slice(&point[0].to_le_bytes());
            bytes.extend_from_slice(&point[1].to_le_bytes());
        }
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_decisive_scene_is_five_thousand_dense_translucent_lines() {
        let scene = Scene::decisive();
        assert_eq!(scene.id, "cached-n5000-transparent-dense");
        assert_eq!(scene.alpha(), 0.5);
        assert_eq!(scene.lines, 5000);
    }

    #[test]
    fn every_matrix_scene_has_a_unique_id() {
        let scenes = Scene::matrix();
        let mut ids: Vec<&str> = scenes.iter().map(|scene| scene.id.as_str()).collect();
        ids.sort_unstable();
        let before = ids.len();
        ids.dedup();
        assert_eq!(before, ids.len());
    }

    #[test]
    fn alt_points_move_both_endpoints() {
        let base = short_points(3);
        let alt = alt_points(&base, 3);
        assert_eq!(base.len(), 2);
        assert_eq!(alt.len(), 2);
        assert_ne!(base[0], alt[0]);
        assert_ne!(base[1], alt[1]);
    }

    #[test]
    fn scene_bytes_are_stable_for_the_same_id() {
        let scene = Scene::decisive();
        assert_eq!(scene_bytes(&scene), scene_bytes(&scene));
    }

    #[test]
    fn by_id_round_trips_every_matrix_scene() {
        for scene in Scene::matrix() {
            assert_eq!(Scene::by_id(&scene.id).map(|found| found.id), Ok(scene.id));
        }
    }
}
