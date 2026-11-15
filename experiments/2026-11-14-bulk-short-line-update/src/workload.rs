//! Frozen input scenes for the bulk-update experiment.
//!
//! Every scene is a deterministic function of its id, so two arms can run the
//! same frame sequence without shipping input files. The formulas match
//! `experiments/2026-11-13-short-line-instancing/src/workload.rs`, so the
//! decisive dense scene is the same 5000-line input the isolated fast
//! experiment used.
//!
//! Two update classes exist:
//!
//! - `Dense`: every line replaces both of its points each frame.
//! - `Sparse`: only a fixed subset of lines changes, so the frame has real
//!   dirty windows instead of one contiguous span.
//!
//! `View` and `Style` scenes change something other than the data, which is
//! what tells a point-upload optimisation from a uniform one.

use matplotlib_gx_core::render::primitives::stroke::LineCap;

/// Target width in physical pixels.
pub const WIDTH: u32 = 640;
/// Target height in physical pixels.
pub const HEIGHT: u32 = 480;
/// Device pixels per inch.
pub const DPI: f64 = 100.0;
/// Opaque sRGB8 background.
pub const BACKGROUND: [u8; 4] = [255, 255, 255, 255];

/// What a frame changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Update {
    /// Every line gets new coordinates.
    Dense,
    /// Only the first `1 / every` lines get new coordinates.
    Sparse(u64),
    /// No line changes; only the view moves.
    View,
    /// No line changes; only the style changes.
    Style,
    /// Nothing changes at all.
    Static,
}

impl Update {
    /// Stable label for reports and scene ids.
    ///
    /// A sparse update names its stride, because two strides are two different
    /// inputs and must not share a scene id.
    pub fn label(self) -> &'static str {
        match self {
            Self::Dense => "dense",
            Self::Sparse(100) => "sparse100",
            Self::Sparse(_) => "sparse10",
            Self::View => "view",
            Self::Style => "style",
            Self::Static => "static",
        }
    }

    /// Whether every line keeps its coordinates this frame.
    #[cfg(test)]
    pub fn is_static(self) -> bool {
        matches!(self, Self::Static | Self::View | Self::Style)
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
            "short-n{lines}-{}-{}",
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

    /// Alpha every line carries.
    pub fn alpha(&self) -> f32 {
        if self.transparent { 0.5 } else { 1.0 }
    }

    /// Viewport in physical pixels.
    pub fn viewport(&self) -> [f64; 2] {
        [f64::from(WIDTH), f64::from(HEIGHT)]
    }

    /// Data ranges for one frame.
    ///
    /// A view scene narrows the ranges on the alternate frame, which changes
    /// every line's scale and anchor without touching its data.
    pub fn view_ranges(&self, alternate: bool) -> ([f64; 2], [f64; 2]) {
        if self.update == Update::View && alternate {
            ([64.0, 576.0], [48.0, 432.0])
        } else {
            ([0.0, f64::from(WIDTH)], [0.0, f64::from(HEIGHT)])
        }
    }

    /// The scenes the matrix runs, in order.
    pub fn matrix() -> Vec<Self> {
        let mut scenes = Vec::new();
        for lines in [1usize, 128, 500, 2000, 5000] {
            for update in [Update::Dense, Update::Static] {
                for transparent in [false, true] {
                    scenes.push(Self::new(lines, update, transparent));
                }
            }
        }
        for lines in [500usize, 5000] {
            for update in [Update::Sparse(10), Update::Sparse(100)] {
                for transparent in [false, true] {
                    scenes.push(Self::new(lines, update, transparent));
                }
            }
        }
        for update in [Update::View, Update::Style] {
            for transparent in [false, true] {
                scenes.push(Self::new(500, update, transparent));
            }
        }
        scenes
    }

    /// Look up one scene by id.
    pub fn by_id(id: &str) -> Result<Self, String> {
        Self::matrix()
            .into_iter()
            .find(|scene| scene.id == id)
            .ok_or_else(|| format!("unknown scene `{id}`"))
    }
}

/// Palette of the short-line experiment, as sRGB bytes.
const PALETTE: [(u8, u8, u8); 8] = [
    (214, 39, 40),
    (31, 119, 180),
    (44, 160, 44),
    (255, 127, 14),
    (148, 103, 189),
    (140, 86, 75),
    (23, 190, 207),
    (188, 189, 34),
];

/// Palette color with the given straight alpha.
pub fn palette_color(index: usize, alpha: f32) -> [f32; 4] {
    let (r, g, b) = PALETTE[index % PALETTE.len()];
    [
        f32::from(r) / 255.0,
        f32::from(g) / 255.0,
        f32::from(b) / 255.0,
        alpha,
    ]
}

/// Base two-point short line for one artist.
pub fn short_points(index: usize) -> Vec<[f64; 2]> {
    let x0 = ((index * 53) % 600) as f64;
    let y0 = 20.0 + ((index * 29) % 440) as f64;
    let dy = (index % 3) as f64 - 1.0;
    vec![[x0, y0], [(x0 + 24.0).min(636.0), y0 + dy * 3.0]]
}

/// Alternate two-point line for one artist.
pub fn alt_points(points: &[[f64; 2]], index: usize) -> Vec<[f64; 2]> {
    let shift = 4.0 + (index % 5) as f64;
    points.iter().map(|[x, y]| [x + shift, y + 2.0]).collect()
}

/// Stroke width in points.
pub const WIDTH_POINTS: f64 = 2.0;

/// Cap every scene uses.
pub const CAP: LineCap = LineCap::Butt;

/// zorder of one artist.
pub fn zorder(index: usize) -> f64 {
    index as f64
}

/// Canonical encoding of one scene, for the identity hash.
///
/// The encoding is byte-for-byte reproducible from the scene id alone, so two
/// runs that report the same hash ran the same input.
pub fn scene_bytes(scene: &Scene) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(scene.id.as_bytes());
    bytes.extend_from_slice(&(scene.lines as u64).to_le_bytes());
    bytes.extend_from_slice(scene.update.label().as_bytes());
    bytes.push(u8::from(scene.transparent));
    bytes.extend_from_slice(&WIDTH.to_le_bytes());
    bytes.extend_from_slice(&HEIGHT.to_le_bytes());
    bytes.extend_from_slice(&DPI.to_le_bytes());
    bytes.extend_from_slice(&scene.alpha().to_le_bytes());
    for index in 0..scene.lines {
        for point in short_points(index) {
            bytes.extend_from_slice(&point[0].to_le_bytes());
            bytes.extend_from_slice(&point[1].to_le_bytes());
        }
        for point in alt_points(&short_points(index), index) {
            bytes.extend_from_slice(&point[0].to_le_bytes());
            bytes.extend_from_slice(&point[1].to_le_bytes());
        }
        bytes.extend_from_slice(&zorder(index).to_le_bytes());
        for channel in palette_color(index, scene.alpha()) {
            bytes.extend_from_slice(&channel.to_le_bytes());
        }
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn the_decisive_scene_is_five_thousand_dense_transparent_lines() {
        let scene = Scene::new(5000, Update::Dense, true);
        assert_eq!(scene.id, "short-n5000-transparent-dense");
        assert_eq!(scene.alpha(), 0.5);
        assert!(!scene.update.is_static());
    }

    #[test]
    fn only_the_data_updates_keep_line_coordinates_fixed() {
        assert!(!Update::Dense.is_static());
        assert!(!Update::Sparse(10).is_static());
        for update in [Update::View, Update::Style, Update::Static] {
            assert!(update.is_static());
        }
    }

    #[test]
    fn the_view_scene_changes_ranges_only_on_the_alternate_frame() {
        let scene = Scene::new(8, Update::View, false);
        assert_eq!(scene.view_ranges(false), ([0.0, 640.0], [0.0, 480.0]));
        assert_eq!(scene.view_ranges(true), ([64.0, 576.0], [48.0, 432.0]));
    }

    #[test]
    fn a_static_scene_keeps_one_view_for_both_frames() {
        let scene = Scene::new(8, Update::Static, false);
        assert_eq!(scene.view_ranges(false), scene.view_ranges(true));
    }

    #[test]
    fn scene_bytes_are_stable_for_the_same_id() {
        let scene = Scene::new(16, Update::Dense, false);
        assert_eq!(scene_bytes(&scene), scene_bytes(&scene));
    }

    #[test]
    fn scene_bytes_differ_when_the_alpha_class_differs() {
        let opaque = Scene::new(16, Update::Dense, false);
        let transparent = Scene::new(16, Update::Dense, true);
        assert_ne!(scene_bytes(&opaque), scene_bytes(&transparent));
    }

    #[test]
    fn by_id_round_trips_every_matrix_scene() {
        for scene in Scene::matrix() {
            let found = Scene::by_id(&scene.id).expect("matrix scene resolves");
            assert_eq!(found.id, scene.id);
        }
    }
}
