//! Frozen scene definitions for the short-line instancing experiment.
//!
//! The main matrix and the three cross/dense/self scenes reproduce the exact
//! integer formulas of
//! `experiments/2026-11-13-scheduling-product/scripts/make_inputs.py`, so the
//! E2/C0 image comparison runs on identical input. The remaining targeted
//! scenes isolate one state change each.

use matplotlib_gx_core::draw::clip::ClipRect;
use matplotlib_gx_core::render::primitives::stroke::{LineCap, LineDash, LineJoin};

/// Target width in physical pixels, matching the scheduling experiment.
pub const WIDTH: u32 = 640;
/// Target height in physical pixels, matching the scheduling experiment.
pub const HEIGHT: u32 = 480;
/// DPI used for point-to-pixel width conversion.
pub const DPI: f64 = 100.0;
/// Opaque white background, matching the scheduling experiment.
pub const BACKGROUND: [u8; 4] = [255, 255, 255, 255];

/// Whether the alternate frame changes the scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// The alternate frame commits identical input, so hot frames upload nothing.
    Static,
    /// The alternate frame changes data, style, zorder or clip.
    Update,
}

impl Mode {
    /// Stable label used in result rows.
    pub fn label(self) -> &'static str {
        match self {
            Self::Static => "static",
            Self::Update => "update",
        }
    }
}

/// Alpha class of the frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Semantic {
    /// Every artist draws with alpha 1.
    Opaque,
    /// Every artist draws with alpha 0.5.
    Transparent,
}

impl Semantic {
    /// Artist alpha for this semantic.
    pub fn alpha(self) -> f32 {
        match self {
            Self::Opaque => 1.0,
            Self::Transparent => 0.5,
        }
    }

    /// Stable label used in scene ids and result rows.
    pub fn label(self) -> &'static str {
        match self {
            Self::Opaque => "opaque",
            Self::Transparent => "transparent",
        }
    }
}

/// One artist and its alternate-frame overrides.
#[derive(Debug, Clone)]
pub struct Artist {
    /// Base painter zorder.
    pub zorder: f64,
    /// Alternate painter zorder when it changes.
    pub alt_zorder: Option<f64>,
    /// Stable insertion position inside the child list.
    pub insertion_index: u64,
    /// Base committed points.
    pub base: Vec<[f64; 2]>,
    /// Alternate committed points.
    pub alt: Vec<[f64; 2]>,
    /// Base sRGB color with straight alpha.
    pub color: [f32; 4],
    /// Alternate color when it changes.
    pub alt_color: Option<[f32; 4]>,
    /// Base width in points.
    pub width_points: f64,
    /// Alternate width in points when it changes.
    pub alt_width_points: Option<f64>,
    /// Cap style.
    pub cap: LineCap,
    /// Join style.
    pub join: LineJoin,
    /// Dash pattern when the artist requests dash.
    pub dash: Option<LineDash>,
    /// Base clip rectangle.
    pub clip: Option<ClipRect>,
    /// Alternate clip rectangle when it changes.
    pub alt_clip: Option<Option<ClipRect>>,
}

impl Artist {
    /// Points for the selected frame.
    pub fn points(&self, alternate: bool) -> &[[f64; 2]] {
        if alternate { &self.alt } else { &self.base }
    }

    /// zorder for the selected frame.
    pub fn zorder(&self, alternate: bool) -> f64 {
        match (alternate, self.alt_zorder) {
            (true, Some(value)) => value,
            _ => self.zorder,
        }
    }

    /// Color for the selected frame.
    pub fn color(&self, alternate: bool) -> [f32; 4] {
        match (alternate, self.alt_color) {
            (true, Some(value)) => value,
            _ => self.color,
        }
    }

    /// Width in points for the selected frame.
    pub fn width(&self, alternate: bool) -> f64 {
        match (alternate, self.alt_width_points) {
            (true, Some(value)) => value,
            _ => self.width_points,
        }
    }

    /// Clip rectangle for the selected frame.
    pub fn clip(&self, alternate: bool) -> Option<ClipRect> {
        match (alternate, self.alt_clip) {
            (true, Some(value)) => value,
            _ => self.clip,
        }
    }
}

/// One complete scene.
#[derive(Debug, Clone)]
pub struct Scene {
    /// Stable scene id.
    pub id: String,
    /// Artists in child-list order.
    pub artists: Vec<Artist>,
    /// Static or update mode.
    pub mode: Mode,
    /// Alpha class.
    pub semantic: Semantic,
    /// Target width in pixels.
    pub width: u32,
    /// Target height in pixels.
    pub height: u32,
    /// DPI.
    pub dpi: f64,
    /// Opaque sRGB8 background.
    pub background: [u8; 4],
    /// Alternate x/y data ranges when the view itself changes.
    pub alt_view: Option<([f64; 2], [f64; 2])>,
}

impl Scene {
    /// Data ranges for the selected frame.
    pub fn view_ranges(&self, alternate: bool) -> ([f64; 2], [f64; 2]) {
        match (alternate, self.alt_view) {
            (true, Some((x, y))) => (x, y),
            _ => ([0.0, f64::from(self.width)], [0.0, f64::from(self.height)]),
        }
    }

    /// Viewport in physical pixels.
    pub fn viewport(&self) -> [f64; 2] {
        [f64::from(self.width), f64::from(self.height)]
    }
}

/// The eight-color palette of the scheduling experiment, as sRGB bytes.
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

/// Two-point short line matching `make_inputs.py::short_points`.
pub fn short_points(index: usize) -> Vec<[f64; 2]> {
    let x0 = ((index * 53) % 600) as f64;
    let y0 = 20.0 + ((index * 29) % 440) as f64;
    let dy = (index % 3) as f64 - 1.0;
    vec![[x0, y0], [(x0 + 24.0).min(636.0), y0 + dy * 3.0]]
}

/// Alternate points matching `make_inputs.py::alt_points`.
pub fn alt_points(points: &[[f64; 2]], index: usize) -> Vec<[f64; 2]> {
    let shift = 4.0 + (index % 5) as f64;
    points.iter().map(|[x, y]| [x + shift, y + 2.0]).collect()
}

/// Two-point cross line matching `make_inputs.py::cross_points`.
pub fn cross_points(index: usize) -> Vec<[f64; 2]> {
    let offset = 0.25 * (index % 4) as f64;
    if index % 2 == 0 {
        let y = 40.0 + 20.0 * index as f64 + offset;
        vec![[40.0, y], [600.0, y]]
    } else {
        let x = 40.0 + 20.0 * index as f64 + offset;
        vec![[x, 40.0], [x + 200.0, 240.0]]
    }
}

/// Self-overlapping polyline matching `make_inputs.py::self_points`.
pub fn self_points() -> Vec<[f64; 2]> {
    let mut points = Vec::with_capacity(256);
    for k in 0..128 {
        let x = 120.0 + (k % 16) as f64 * 24.0;
        let y = 120.0 + ((k / 16) % 2) as f64 * 80.0;
        points.push([x, y]);
        points.push([x + 12.0, y + 40.0]);
    }
    points
}

/// Dense overlapping line matching `make_inputs.py::dense_points`.
pub fn dense_points(index: usize, count: usize) -> Vec<[f64; 2]> {
    let angle = 2.0 * std::f64::consts::PI * index as f64 / count.max(1) as f64;
    let cx = 320.0 + 20.0 * angle.cos();
    let cy = 240.0 + 20.0 * angle.sin();
    let dx = 40.0 * (angle * 3.0).cos();
    let dy = 40.0 * (angle * 3.0).sin();
    vec![[cx - dx, cy - dy], [cx + dx, cy + dy]]
}

/// Fixed dash pattern used by the `dash-reject` scene.
pub fn dash_pattern() -> LineDash {
    LineDash::new(&[6.0, 3.0], 0.0, LineCap::Butt, LineJoin::Bevel, 4.0)
        .expect("the fixed dash pattern is valid")
}

/// One ordinary two-point short-line artist for the lifecycle driver.
///
/// The lifecycle driver builds its own artist list per step, so it needs a
/// constructor that does not go through a frozen `Scene`.
pub fn short_artist(index: usize, alpha: f32) -> Artist {
    base_artist(index, short_points(index), alpha)
}

fn base_artist(index: usize, base: Vec<[f64; 2]>, alpha: f32) -> Artist {
    Artist {
        zorder: index as f64,
        alt_zorder: None,
        insertion_index: index as u64,
        alt: base.clone(),
        base,
        color: palette_color(index, alpha),
        alt_color: None,
        width_points: 2.0,
        alt_width_points: None,
        cap: LineCap::Butt,
        join: LineJoin::Bevel,
        dash: None,
        clip: None,
        alt_clip: None,
    }
}

fn scene(id: &str, artists: Vec<Artist>, mode: Mode, semantic: Semantic) -> Scene {
    Scene {
        id: id.to_string(),
        artists,
        mode,
        semantic,
        width: WIDTH,
        height: HEIGHT,
        dpi: DPI,
        background: BACKGROUND,
        alt_view: None,
    }
}

fn short_scene(id: &str, n: usize, semantic: Semantic, mode: Mode) -> Scene {
    let alpha = semantic.alpha();
    let artists = (0..n)
        .map(|index| {
            let base = short_points(index);
            let mut artist = base_artist(index, base, alpha);
            if mode == Mode::Update {
                artist.alt = alt_points(&artist.base, index);
            }
            artist
        })
        .collect();
    scene(id, artists, mode, semantic)
}

fn matrix_id(n: usize, semantic: Semantic, mode: Mode) -> String {
    let mode_label = match mode {
        Mode::Static => "static",
        Mode::Update => "update",
    };
    format!("short-n{n}-{}-{mode_label}", semantic.label())
}

fn clip(x0: f64, y0: f64, x1: f64, y1: f64) -> ClipRect {
    ClipRect::from_display_pixels(x0, y0, x1, y1).expect("the fixed clip rectangle is valid")
}

/// Three bands that each place a collinear 3-point polyline between two
/// supported short lines.
///
/// Band layout at each `y`:
///
/// - short line `x 80..300`, drawn first;
/// - collinear 3-point polyline `x 250..450`, drawn second;
/// - short line `x 400..560`, drawn third.
///
/// The polyline is unsupported by the instanced slice (three points) but inside
/// the depth route, so it must become a `Legacy` command at its painter
/// position. The visible result proves the order: `x 80..250` is the first short
/// line, `x 250..300` is the polyline over the first short line, `x 300..400` is
/// the polyline alone, `x 400..450` is the third short line over the polyline,
/// and `x 450..560` is the third short line alone. Dropping the polyline would
/// leave `x 300..400` as background; merging it into a batch would put it under
/// or over both short lines.
///
/// `with_dash` appends one dash artist. The depth route has no dash pipeline, so
/// the whole frame must be rejected rather than silently dropping the artist.
fn mixed_barrier_scene(id: &str, with_dash: bool) -> Scene {
    let mut artists = Vec::with_capacity(10);
    for (band, y) in [120.0_f64, 240.0, 360.0].into_iter().enumerate() {
        let base = band * 3;
        let mut first = base_artist(base, vec![[80.0, y], [300.0, y]], 1.0);
        first.width_points = 8.0;
        artists.push(first);

        let polyline = vec![[250.0, y], [350.0, y], [450.0, y]];
        let mut middle = base_artist(base + 1, polyline, 1.0);
        middle.width_points = 8.0;
        artists.push(middle);

        let mut last = base_artist(base + 2, vec![[400.0, y], [560.0, y]], 1.0);
        last.width_points = 8.0;
        artists.push(last);
    }
    if with_dash {
        let mut dashed = base_artist(9, vec![[80.0, 440.0], [560.0, 440.0]], 1.0);
        dashed.dash = Some(dash_pattern());
        artists.push(dashed);
    }
    scene(id, artists, Mode::Static, Semantic::Opaque)
}

/// Two short lines and one polyline sharing a band.
///
/// The polyline is drawn first, then a short line crosses it, so the frame
/// mixes the instanced and per-artist encoders over overlapping pixels. This is
/// the case the frozen matrix never covered.
fn mixed_barrier_sample_scene(id: &str) -> Scene {
    let mut artists = Vec::with_capacity(4);
    let mut under = base_artist(0, vec![[120.0, 120.0], [520.0, 120.0]], 1.0);
    under.width_points = 8.0;
    artists.push(under);
    let mut polyline = base_artist(1, vec![[80.0, 240.0], [320.0, 240.0], [560.0, 240.0]], 1.0);
    polyline.width_points = 8.0;
    artists.push(polyline);
    let mut over = base_artist(2, vec![[120.0, 240.0], [520.0, 240.0]], 1.0);
    over.width_points = 8.0;
    artists.push(over);
    let mut tail = base_artist(3, vec![[120.0, 360.0], [520.0, 360.0]], 1.0);
    tail.width_points = 8.0;
    artists.push(tail);
    scene(id, artists, Mode::Static, Semantic::Opaque)
}

/// All scene ids, in run order.
pub fn scene_ids() -> &'static [&'static str] {
    &[
        "short-n500-opaque-static",
        "short-n500-opaque-update",
        "short-n500-transparent-static",
        "short-n500-transparent-update",
        "short-n2000-opaque-static",
        "short-n2000-opaque-update",
        "short-n2000-transparent-static",
        "short-n2000-transparent-update",
        "short-n5000-opaque-static",
        "short-n5000-opaque-update",
        "short-n5000-transparent-static",
        "short-n5000-transparent-update",
        "tiny-n1-opaque-static",
        "tiny-n1-transparent-static",
        "tiny-n16-opaque-static",
        "tiny-n16-transparent-static",
        "tiny-n32-opaque-static",
        "tiny-n32-transparent-static",
        "pan-scale",
        "single-artist-color",
        "single-artist-alpha",
        "single-artist-width",
        "single-artist-data",
        "reorder",
        "overlap",
        "subpixel",
        "clip-change",
        "degenerate",
        "dash-reject",
        "mixed-barrier",
        "mixed-barrier-dash",
        "lifecycle",
        "cross-n16-transparent-static",
        "denseoverlap-n32-transparent-static",
        "self-n1-transparent-static",
    ]
}

/// Build one scene by id.
pub fn build(id: &str) -> Result<Scene, String> {
    for (n, semantic, mode) in [
        (500, Semantic::Opaque, Mode::Static),
        (500, Semantic::Opaque, Mode::Update),
        (500, Semantic::Transparent, Mode::Static),
        (500, Semantic::Transparent, Mode::Update),
        (2000, Semantic::Opaque, Mode::Static),
        (2000, Semantic::Opaque, Mode::Update),
        (2000, Semantic::Transparent, Mode::Static),
        (2000, Semantic::Transparent, Mode::Update),
        (5000, Semantic::Opaque, Mode::Static),
        (5000, Semantic::Opaque, Mode::Update),
        (5000, Semantic::Transparent, Mode::Static),
        (5000, Semantic::Transparent, Mode::Update),
    ] {
        let matrix = matrix_id(n, semantic, mode);
        if matrix == id {
            return Ok(short_scene(&matrix, n, semantic, mode));
        }
    }
    for n in [1, 16, 32] {
        for semantic in [Semantic::Opaque, Semantic::Transparent] {
            let tiny = format!("tiny-n{n}-{}-static", semantic.label());
            if tiny == id {
                return Ok(short_scene(&tiny, n, semantic, Mode::Static));
            }
        }
    }
    match id {
        "pan-scale" => {
            let mut scene = short_scene(id, 64, Semantic::Transparent, Mode::Static);
            scene.alt_view = Some(([64.0, 576.0], [48.0, 432.0]));
            Ok(scene)
        }
        "single-artist-color" => {
            let mut scene = short_scene(id, 1, Semantic::Opaque, Mode::Update);
            scene.artists[0].alt_color = Some(palette_color(1, 1.0));
            Ok(scene)
        }
        "single-artist-alpha" => {
            let mut scene = short_scene(id, 1, Semantic::Transparent, Mode::Update);
            scene.artists[0].color[3] = 1.0;
            scene.artists[0].alt_color = Some(palette_color(0, 0.5));
            Ok(scene)
        }
        "single-artist-width" => {
            let mut scene = short_scene(id, 1, Semantic::Opaque, Mode::Update);
            scene.artists[0].alt_width_points = Some(6.0);
            Ok(scene)
        }
        "single-artist-data" => Ok(short_scene(id, 1, Semantic::Opaque, Mode::Update)),
        "reorder" => {
            let mut scene = short_scene(id, 8, Semantic::Transparent, Mode::Update);
            for (index, artist) in scene.artists.iter_mut().enumerate() {
                artist.alt_zorder = Some((7 - index) as f64);
            }
            Ok(scene)
        }
        "overlap" => {
            let mut scene = short_scene(id, 8, Semantic::Transparent, Mode::Static);
            for artist in &mut scene.artists {
                let points = vec![[200.0, 200.0], [440.0, 280.0]];
                artist.base = points.clone();
                artist.alt = points;
            }
            Ok(scene)
        }
        "subpixel" => {
            let mut scene = short_scene(id, 8, Semantic::Opaque, Mode::Static);
            for (index, artist) in scene.artists.iter_mut().enumerate() {
                let y = 100.0 + index as f64 * 10.25;
                let points = vec![[80.0, y], [560.0, y]];
                artist.base = points.clone();
                artist.alt = points;
                artist.width_points = 1.0;
            }
            Ok(scene)
        }
        "clip-change" => {
            let mut scene = short_scene(id, 8, Semantic::Transparent, Mode::Update);
            let left = clip(0.0, 0.0, 320.0, 480.0);
            let right = clip(320.0, 0.0, 640.0, 480.0);
            for artist in &mut scene.artists {
                artist.clip = Some(left);
                artist.alt_clip = Some(Some(right));
            }
            Ok(scene)
        }
        "degenerate" => {
            let mut artists = Vec::with_capacity(20);
            for index in 0..4 {
                let base = vec![
                    [60.0 + index as f64 * 40.0, 60.0],
                    [100.0 + index as f64 * 40.0, 120.0],
                    [140.0 + index as f64 * 40.0, 60.0],
                ];
                artists.push(base_artist(index, base, 1.0));
            }
            for index in 0..4 {
                let base = short_points(index + 4);
                let mut artist = base_artist(index + 4, base, 1.0);
                artist.cap = LineCap::Square;
                artists.push(artist);
            }
            for index in 0..4 {
                let base = short_points(index + 8);
                let mut artist = base_artist(index + 8, base, 1.0);
                artist.cap = LineCap::Round;
                artists.push(artist);
            }
            for index in 0..4 {
                let x = 100.0 + index as f64 * 120.0;
                let base = vec![[x, 300.0], [x, 300.0]];
                artists.push(base_artist(index + 12, base, 1.0));
            }
            for index in 0..4 {
                let base = short_points(index + 16);
                artists.push(base_artist(index + 16, base, 1.0));
            }
            Ok(scene(id, artists, Mode::Static, Semantic::Opaque))
        }
        "dash-reject" => {
            let mut scene = short_scene(id, 4, Semantic::Transparent, Mode::Static);
            for artist in &mut scene.artists {
                artist.dash = Some(dash_pattern());
            }
            Ok(scene)
        }
        "lifecycle" => Ok(short_scene(id, 16, Semantic::Transparent, Mode::Update)),
        "mixed-barrier" => Ok(mixed_barrier_scene(id, false)),
        "mixed-barrier-sample" => Ok(mixed_barrier_sample_scene(id)),
        "mixed-barrier-dash" => Ok(mixed_barrier_scene(id, true)),
        "cross-n16-transparent-static" => {
            let artists = (0..16)
                .map(|index| base_artist(index, cross_points(index), 0.5))
                .collect();
            Ok(scene(id, artists, Mode::Static, Semantic::Transparent))
        }
        "denseoverlap-n32-transparent-static" => {
            let artists = (0..32)
                .map(|index| base_artist(index, dense_points(index, 32), 0.5))
                .collect();
            Ok(scene(id, artists, Mode::Static, Semantic::Transparent))
        }
        "self-n1-transparent-static" => {
            let artists = vec![base_artist(0, self_points(), 0.5)];
            Ok(scene(id, artists, Mode::Static, Semantic::Transparent))
        }
        other => Err(format!("unknown scene `{other}`")),
    }
}

#[cfg(test)]
mod tests {
    use super::{build, scene_ids};

    #[test]
    fn every_listed_scene_builds() {
        for id in scene_ids() {
            let scene = build(id).unwrap_or_else(|error| panic!("{id}: {error}"));
            assert_eq!(scene.id, *id);
            assert!(!scene.artists.is_empty(), "{id} has no artists");
        }
    }

    #[test]
    fn main_matrix_matches_the_generator_formulas() {
        let scene = build("short-n500-transparent-update").expect("scene builds");
        assert_eq!(scene.artists.len(), 500);
        assert_eq!(scene.artists[0].base, vec![[0.0, 20.0], [24.0, 17.0]]);
        assert_eq!(scene.artists[1].base, vec![[53.0, 49.0], [77.0, 49.0]]);
        assert_eq!(scene.artists[2].base, vec![[106.0, 78.0], [130.0, 81.0]]);
        assert_eq!(scene.artists[0].alt, vec![[4.0, 22.0], [28.0, 19.0]]);
        assert_eq!(scene.artists[1].color[3], 0.5);
    }

    #[test]
    fn static_mode_commits_identical_alternate_input() {
        let scene = build("short-n500-opaque-static").expect("scene builds");
        for artist in &scene.artists {
            assert_eq!(artist.base, artist.alt);
            assert!(artist.alt_color.is_none());
            assert!(artist.alt_width_points.is_none());
            assert!(artist.alt_zorder.is_none());
            assert!(artist.alt_clip.is_none());
        }
    }
}
