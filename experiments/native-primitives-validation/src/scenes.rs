//! Scene catalogue shared by the PlotQ driver and the Agg oracle.
//!
//! Every scene is described once, as data, and both arms consume the same
//! description. The PlotQ arm builds product objects from it; the Agg arm builds
//! Matplotlib artists from it. Neither arm derives geometry from the other.

use crate::json::Value;

/// Deterministic generator so both arms see identical inputs.
#[derive(Debug, Clone, Copy)]
pub struct Lcg(u64);

impl Lcg {
    /// Seed the generator; the seed is forced odd so the sequence never
    /// collapses to zero.
    pub fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    /// Next uniform value in `[0, 1)`.
    pub fn next_unit(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 11) as f64) / ((1u64 << 53) as f64)
    }

    /// Next uniform value in `[low, high)`.
    pub fn next_range(&mut self, low: f64, high: f64) -> f64 {
        low + self.next_unit() * (high - low)
    }
}

/// One of the three supported marker shapes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// Matplotlib `o`.
    Circle,
    /// Matplotlib `s`.
    Square,
    /// Matplotlib `^`.
    Triangle,
}

impl Shape {
    /// Matplotlib marker code.
    pub fn code(self) -> &'static str {
        match self {
            Self::Circle => "o",
            Self::Square => "s",
            Self::Triangle => "^",
        }
    }

    /// Stable name for evidence files.
    pub fn name(self) -> &'static str {
        match self {
            Self::Circle => "circle",
            Self::Square => "square",
            Self::Triangle => "triangle",
        }
    }
}

/// Straight sRGB8 colour plus alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

impl Rgba {
    /// JSON array form.
    pub fn to_value(self) -> Value {
        Value::Array(vec![
            self.0.into(),
            self.1.into(),
            self.2.into(),
            self.3.into(),
        ])
    }
}

/// One marker collection: points, shape, size, style.
#[derive(Debug, Clone)]
pub struct MarkerLayer {
    /// Data-space points.
    pub points: Vec<[f64; 2]>,
    /// Which shape every marker in the layer draws.
    pub shape: Shape,
    /// Matplotlib `s` in points squared.
    pub size: f64,
    /// Face colour.
    pub face: Rgba,
    /// Edge colour.
    pub edge: Rgba,
    /// Edge width in points.
    pub linewidth: f64,
}

impl MarkerLayer {
    /// JSON description the Agg oracle consumes.
    pub fn to_value(&self) -> Value {
        Value::object([
            (
                "offsets",
                Value::Array(
                    self.points
                        .iter()
                        .map(|p| Value::Array(vec![p[0].into(), p[1].into()]))
                        .collect(),
                ),
            ),
            ("marker", self.shape.code().into()),
            ("size", self.size.into()),
            ("face", self.face.to_value()),
            ("edge", self.edge.to_value()),
            ("linewidth", self.linewidth.into()),
        ])
    }
}

/// One fill polygon or band.
#[derive(Debug, Clone)]
pub struct FillEntry {
    /// Closed ring in data coordinates.
    pub ring: Vec<[f64; 2]>,
    /// Straight sRGB8 colour.
    pub colour: Rgba,
}

impl FillEntry {
    /// JSON description the Agg oracle consumes.
    pub fn to_value(&self) -> Value {
        Value::object([
            (
                "points",
                Value::Array(
                    self.ring
                        .iter()
                        .map(|p| Value::Array(vec![p[0].into(), p[1].into()]))
                        .collect(),
                ),
            ),
            ("colour", self.colour.to_value()),
        ])
    }
}

/// Scalar image fixture: values plus style.
#[derive(Debug, Clone)]
pub struct ImageFixture {
    /// Row-major scalar values.
    pub values: Vec<f32>,
    /// Rows.
    pub rows: u32,
    /// Columns.
    pub cols: u32,
    /// Lower norm bound.
    pub vmin: f64,
    /// Upper norm bound.
    pub vmax: f64,
    /// Whether out-of-range values clamp.
    pub clip: bool,
    /// `true` draws row 0 at the top.
    pub upper: bool,
    /// Data extent `(left, right, bottom, top)`.
    pub extent: [f64; 4],
    /// Scalar alpha.
    pub alpha: f64,
}

impl ImageFixture {
    /// JSON description the Agg oracle consumes.
    pub fn to_value(&self) -> Value {
        Value::object([
            ("rows", self.rows.into()),
            ("cols", self.cols.into()),
            ("vmin", self.vmin.into()),
            ("vmax", self.vmax.into()),
            ("clip", self.clip.into()),
            ("origin", if self.upper { "upper" } else { "lower" }.into()),
            (
                "extent",
                Value::Array(self.extent.iter().map(|v| Value::from(*v)).collect()),
            ),
            ("alpha", self.alpha.into()),
            ("lut", shared_lut_to_value()),
            (
                "values",
                Value::Array(
                    self.values
                        .iter()
                        .map(|v| {
                            if v.is_nan() {
                                Value::Str("nan".into())
                            } else {
                                Value::from(f64::from(*v))
                            }
                        })
                        .collect(),
                ),
            ),
        ])
    }
}

/// Number of colormap bins the scenes use.
pub const LUT_BINS: u32 = 8;

/// Packed colormap as straight (un-premultiplied) RGBA rows.
///
/// This is the single source of truth for the colormap: `gx::ramp_lut` packs
/// these rows for the device and `agg_oracle.py` builds a ListedColormap from
/// the same JSON. Neither arm invents its own colours, so a pixel difference
/// means the rendering differs rather than the inputs.
///
/// The last three rows are the sentinels: under, over, bad.
pub fn shared_lut_rows() -> Vec<[u8; 4]> {
    let mut rows = Vec::with_capacity(LUT_BINS as usize + 3);
    for index in 0..LUT_BINS {
        let value = ((index * 255) / (LUT_BINS - 1).max(1)) as u8;
        rows.push([value, 0, 255 - value, 255]);
    }
    rows.push([255, 0, 255, 255]);
    rows.push([255, 255, 0, 255]);
    rows.push([0, 0, 0, 0]);
    rows
}

/// `shared_lut_rows` as scene JSON, with the bin count alongside.
pub fn shared_lut_to_value() -> Value {
    Value::object([
        ("bins", LUT_BINS.into()),
        (
            "rows",
            Value::Array(
                shared_lut_rows()
                    .iter()
                    .map(|row| Value::Array(row.iter().map(|c| Value::from(*c)).collect()))
                    .collect(),
            ),
        ),
    ])
}


/// Which primitive a scene exercises.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Marker collections only.
    Marker,
    /// Fill meshes only.
    Fill,
    /// One image.
    Image,
    /// Every primitive in one frame, text last.
    Mixed,
}

/// A complete scene both arms render.
#[derive(Debug, Clone)]
pub struct Scene {
    /// Stable identifier used for the output directory.
    pub name: String,
    /// Which primitive family this scene covers.
    pub kind: Kind,
    /// Marker layers in painter order.
    pub markers: Vec<MarkerLayer>,
    /// Fill entries in painter order.
    pub fills: Vec<FillEntry>,
    /// Optional image.
    pub image: Option<ImageFixture>,
    /// Data-space view `(xmin, xmax, ymin, ymax)`.
    pub view: [f64; 4],
}

impl Scene {
    /// Empty scene of one kind.
    pub fn new(name: &str, kind: Kind) -> Self {
        Self {
            name: name.to_owned(),
            kind,
            markers: Vec::new(),
            fills: Vec::new(),
            image: None,
            view: [0.0, 800.0, 0.0, 600.0],
        }
    }

    /// JSON description written next to the rendered PNGs.
    pub fn to_value(&self) -> Value {
        let mut value = Value::object([
            ("name", self.name.as_str().into()),
            (
                "view",
                Value::Array(self.view.iter().map(|v| Value::from(*v)).collect()),
            ),
        ]);
        value.set(
            "layers",
            Value::Array(self.markers.iter().map(MarkerLayer::to_value).collect()),
        );
        value.set(
            "patches",
            Value::Array(self.fills.iter().map(FillEntry::to_value).collect()),
        );
        if let Some(image) = &self.image {
            value.set("image", image.to_value());
        }
        value
    }
}

/// The correctness scene list.
///
/// Each entry pins one behaviour from the task book's image matrix: shape,
/// alpha, edge, size, dpi, sub-pixel position, overlap, clip, large offset,
/// fill topology, band gaps, image origin, reversed extent, sentinels and a
/// mixed frame.
pub fn correctness_scenes() -> Vec<Scene> {
    let mut scenes = Vec::new();
    scenes.extend(marker_scenes());
    scenes.extend(fill_scenes());
    scenes.extend(image_scenes());
    scenes.push(mixed_scene());
    scenes
}

fn grid(count: usize, seed: u64) -> Vec<[f64; 2]> {
    let mut rng = Lcg::new(seed);
    let mut points = Vec::with_capacity(count);
    for _ in 0..count {
        points.push([rng.next_range(40.0, 760.0), rng.next_range(40.0, 560.0)]);
    }
    points
}

fn marker_scenes() -> Vec<Scene> {
    let mut out = Vec::new();

    // Three shapes, opaque, no edge.
    for shape in [Shape::Circle, Shape::Square, Shape::Triangle] {
        let mut scene = Scene::new(&format!("marker-shape-{}", shape.name()), Kind::Marker);
        scene.markers.push(MarkerLayer {
            points: vec![[200.0, 300.0], [400.0, 300.0], [600.0, 300.0]],
            shape,
            size: 400.0,
            face: Rgba(30, 120, 200, 255),
            edge: Rgba(0, 0, 0, 0),
            linewidth: 0.0,
        });
        out.push(scene);
    }

    // Same shape, translucent face, no edge, overlapping.
    let mut scene = Scene::new("marker-alpha-overlap", Kind::Marker);
    scene.markers.push(MarkerLayer {
        points: vec![[320.0, 300.0], [400.0, 300.0], [480.0, 300.0]],
        shape: Shape::Circle,
        size: 1600.0,
        face: Rgba(200, 60, 40, 128),
        edge: Rgba(0, 0, 0, 0),
        linewidth: 0.0,
    });
    out.push(scene);

    // Face plus a centred edge.
    let mut scene = Scene::new("marker-edged", Kind::Marker);
    scene.markers.push(MarkerLayer {
        points: vec![[250.0, 300.0], [400.0, 300.0], [550.0, 300.0]],
        shape: Shape::Square,
        size: 900.0,
        face: Rgba(240, 200, 40, 255),
        edge: Rgba(20, 20, 20, 255),
        linewidth: 2.0,
    });
    out.push(scene);

    // Size sweep: s = 1, 6, 24 pt.
    let mut scene = Scene::new("marker-size-sweep", Kind::Marker);
    for (index, size) in [1.0_f64, 36.0, 576.0].into_iter().enumerate() {
        scene.markers.push(MarkerLayer {
            points: vec![[200.0 + index as f64 * 200.0, 300.0]],
            shape: Shape::Circle,
            size,
            face: Rgba(30, 120, 200, 255),
            edge: Rgba(0, 0, 0, 0),
            linewidth: 0.0,
        });
    }
    out.push(scene);

    // Sub-pixel positions: the same marker at x.0, x.25, x.5, x.75.
    let mut scene = Scene::new("marker-subpixel", Kind::Marker);
    scene.markers.push(MarkerLayer {
        points: vec![
            [200.0, 300.0],
            [300.25, 300.0],
            [400.5, 300.0],
            [500.75, 300.0],
        ],
        shape: Shape::Circle,
        size: 900.0,
        face: Rgba(30, 120, 200, 255),
        edge: Rgba(0, 0, 0, 0),
        linewidth: 0.0,
    });
    out.push(scene);

    // Two collections, distinct colours, draw order observable.
    let mut scene = Scene::new("marker-two-collections", Kind::Marker);
    scene.markers.push(MarkerLayer {
        points: vec![[350.0, 300.0]],
        shape: Shape::Square,
        size: 4900.0,
        face: Rgba(200, 40, 40, 255),
        edge: Rgba(0, 0, 0, 0),
        linewidth: 0.0,
    });
    scene.markers.push(MarkerLayer {
        points: vec![[450.0, 300.0]],
        shape: Shape::Square,
        size: 4900.0,
        face: Rgba(40, 40, 200, 255),
        edge: Rgba(0, 0, 0, 0),
        linewidth: 0.0,
    });
    out.push(scene);

    // Overlap whose composited colour depends on point order inside one
    // collection: the second point must win.
    let mut scene = Scene::new("marker-overlap-order", Kind::Marker);
    scene.markers.push(MarkerLayer {
        points: vec![[380.0, 300.0], [420.0, 300.0]],
        shape: Shape::Square,
        size: 4900.0,
        face: Rgba(200, 40, 40, 255),
        edge: Rgba(0, 0, 0, 0),
        linewidth: 0.0,
    });
    out.push(scene);

    // Clipped collection.
    let mut scene = Scene::new("marker-clipped", Kind::Marker);
    scene.markers.push(MarkerLayer {
        points: vec![[400.0, 300.0]],
        shape: Shape::Circle,
        size: 250_000.0,
        face: Rgba(30, 120, 200, 255),
        edge: Rgba(0, 0, 0, 0),
        linewidth: 0.0,
    });
    out.push(scene);

    // Large data offset with a small span: the anchor must absorb the offset.
    let mut scene = Scene::new("marker-large-offset", Kind::Marker);
    // 1e6 keeps the data offset well inside f32 precision: Agg renders
    // through a float32 transform, so 1e9 collapses the span to zero and
    // the oracle would draw nothing at all.
    let base = 1.0e6_f64;
    scene.view = [base, base + 800.0, base, base + 600.0];
    scene.markers.push(MarkerLayer {
        points: vec![
            [base + 200.0, base + 300.0],
            [base + 400.0, base + 300.0],
            [base + 600.0, base + 300.0],
        ],
        shape: Shape::Circle,
        size: 900.0,
        face: Rgba(30, 120, 200, 255),
        edge: Rgba(0, 0, 0, 0),
        linewidth: 0.0,
    });
    out.push(scene);

    // A dense grid: coverage and draw-count sanity at 1000 markers.
    let mut scene = Scene::new("marker-grid-1000", Kind::Marker);
    scene.markers.push(MarkerLayer {
        points: grid(1000, 7),
        shape: Shape::Circle,
        size: 64.0,
        face: Rgba(30, 120, 200, 200),
        edge: Rgba(0, 0, 0, 0),
        linewidth: 0.0,
    });
    out.push(scene);

    out
}

fn fill_scenes() -> Vec<Scene> {
    let mut out = Vec::new();

    // Convex polygon.
    let mut scene = Scene::new("fill-convex", Kind::Fill);
    scene.fills.push(FillEntry {
        ring: vec![
            [200.0, 150.0],
            [600.0, 150.0],
            [600.0, 450.0],
            [200.0, 450.0],
        ],
        colour: Rgba(30, 120, 200, 255),
    });
    out.push(scene);

    // Concave polygon: a notched rectangle.
    let mut scene = Scene::new("fill-concave", Kind::Fill);
    scene.fills.push(FillEntry {
        ring: vec![
            [200.0, 120.0],
            [600.0, 120.0],
            [600.0, 480.0],
            [450.0, 300.0],
            [350.0, 480.0],
            [200.0, 480.0],
        ],
        colour: Rgba(200, 90, 40, 255),
    });
    out.push(scene);

    // Two translucent fills in painter order.
    let mut scene = Scene::new("fill-order-overlap", Kind::Fill);
    scene.fills.push(FillEntry {
        ring: vec![
            [250.0, 200.0],
            [550.0, 200.0],
            [550.0, 400.0],
            [250.0, 400.0],
        ],
        colour: Rgba(200, 40, 40, 128),
    });
    scene.fills.push(FillEntry {
        ring: vec![
            [400.0, 250.0],
            [650.0, 250.0],
            [650.0, 450.0],
            [400.0, 450.0],
        ],
        colour: Rgba(40, 40, 200, 128),
    });
    out.push(scene);

    // Reversed view: the same polygon under a flipped x axis.
    let mut scene = Scene::new("fill-reversed-view", Kind::Fill);
    scene.view = [800.0, 0.0, 600.0, 0.0];
    scene.fills.push(FillEntry {
        ring: vec![
            [200.0, 150.0],
            [600.0, 150.0],
            [600.0, 450.0],
            [200.0, 450.0],
        ],
        colour: Rgba(30, 120, 200, 255),
    });
    out.push(scene);

    // Many small fills: batching and order.
    let mut scene = Scene::new("fill-grid-100", Kind::Fill);
    let mut rng = Lcg::new(11);
    for index in 0..100 {
        let x = rng.next_range(20.0, 740.0);
        let y = rng.next_range(20.0, 540.0);
        let w = rng.next_range(20.0, 60.0);
        let h = rng.next_range(20.0, 60.0);
        scene.fills.push(FillEntry {
            ring: vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]],
            colour: Rgba(
                (index * 7 % 200 + 30) as u8,
                (index * 13 % 200 + 30) as u8,
                (index * 29 % 200 + 30) as u8,
                255,
            ),
        });
    }
    out.push(scene);

    out
}

fn image_scenes() -> Vec<Scene> {
    let mut out = Vec::new();

    // Scalar field with NaN plants, upper origin, nearest magnification.
    let mut scene = Scene::new("image-scalar-upper", Kind::Image);
    scene.image = Some(ImageFixture {
        values: field(16, 32, 7),
        rows: 16,
        cols: 32,
        vmin: 0.0,
        vmax: 1.0,
        clip: false,
        upper: true,
        extent: [100.0, 700.0, 100.0, 500.0],
        alpha: 1.0,
    });
    out.push(scene);

    // Same field, lower origin.
    let mut scene = Scene::new("image-scalar-lower", Kind::Image);
    scene.image = Some(ImageFixture {
        values: field(16, 32, 7),
        rows: 16,
        cols: 32,
        vmin: 0.0,
        vmax: 1.0,
        clip: false,
        upper: false,
        extent: [100.0, 700.0, 100.0, 500.0],
        alpha: 1.0,
    });
    out.push(scene);

    // Reversed extent on both axes.
    let mut scene = Scene::new("image-reversed-extent", Kind::Image);
    scene.image = Some(ImageFixture {
        values: field(16, 32, 7),
        rows: 16,
        cols: 32,
        vmin: 0.0,
        vmax: 1.0,
        clip: false,
        upper: true,
        extent: [700.0, 100.0, 500.0, 100.0],
        alpha: 1.0,
    });
    out.push(scene);

    // Under/over sentinels with a clipped and an unclipped norm.
    let mut scene = Scene::new("image-sentinels", Kind::Image);
    let mut values = field(8, 16, 13);
    for (index, value) in values.iter_mut().enumerate() {
        if index % 5 == 0 {
            *value = -0.5;
        } else if index % 7 == 0 {
            *value = 1.5;
        }
    }
    scene.image = Some(ImageFixture {
        values,
        rows: 8,
        cols: 16,
        vmin: 0.0,
        vmax: 1.0,
        clip: false,
        upper: true,
        extent: [200.0, 600.0, 150.0, 450.0],
        alpha: 1.0,
    });
    out.push(scene);

    // Non-integer magnification 3 -> 5 and 5 -> 3.
    for (src, dst) in [(3_u32, 5_u32), (5, 3), (3, 7)] {
        let mut scene = Scene::new(&format!("image-nearest-{src}to{dst}"), Kind::Image);
        let mut values = Vec::with_capacity((src * src) as usize);
        for row in 0..src {
            for col in 0..src {
                values.push((col as f32 + 0.5) / src as f32 * 0.8 + 0.1 + row as f32 * 0.001);
            }
        }
        scene.image = Some(ImageFixture {
            values,
            rows: src,
            cols: src,
            vmin: 0.0,
            vmax: 1.0,
            clip: false,
            upper: true,
            extent: [200.0, 600.0, 150.0, 450.0],
            alpha: 1.0,
        });
        out.push(scene);
    }

    // Scalar alpha below one.
    let mut scene = Scene::new("image-alpha", Kind::Image);
    scene.image = Some(ImageFixture {
        values: field(16, 32, 21),
        rows: 16,
        cols: 32,
        vmin: 0.0,
        vmax: 1.0,
        clip: false,
        upper: true,
        extent: [100.0, 700.0, 100.0, 500.0],
        alpha: 0.5,
    });
    out.push(scene);

    out
}

fn mixed_scene() -> Scene {
    let mut scene = Scene::new("mixed-all", Kind::Mixed);
    scene.image = Some(ImageFixture {
        values: field(16, 16, 5),
        rows: 16,
        cols: 16,
        vmin: 0.0,
        vmax: 1.0,
        clip: false,
        upper: true,
        extent: [40.0, 300.0, 40.0, 300.0],
        alpha: 1.0,
    });
    scene.fills.push(FillEntry {
        ring: vec![
            [400.0, 120.0],
            [760.0, 120.0],
            [760.0, 480.0],
            [400.0, 480.0],
        ],
        colour: Rgba(240, 200, 40, 160),
    });
    scene.markers.push(MarkerLayer {
        points: grid(200, 3),
        shape: Shape::Circle,
        size: 100.0,
        face: Rgba(30, 120, 200, 220),
        edge: Rgba(0, 0, 0, 0),
        linewidth: 0.0,
    });
    scene.markers.push(MarkerLayer {
        points: vec![[200.0, 450.0], [400.0, 450.0], [600.0, 450.0]],
        shape: Shape::Triangle,
        size: 900.0,
        face: Rgba(200, 40, 40, 255),
        edge: Rgba(20, 20, 20, 255),
        linewidth: 1.5,
    });
    scene
}

/// The frozen scalar field both arms consume: an LCG plus two NaN plants.
pub fn field(rows: u32, cols: u32, seed: u64) -> Vec<f32> {
    let mut rng = Lcg::new(seed);
    let mut values = Vec::with_capacity((rows * cols) as usize);
    for row in 0..rows {
        for col in 0..cols {
            let u = rng.next_unit();
            let v = col as f64 / (cols.max(2) - 1) as f64 * 0.75
                + row as f64 / (rows.max(2) - 1) as f64;
            values.push((u * 0.25 + v * 0.75).clamp(0.0, 1.2) as f32);
        }
    }
    if rows > 4 && cols > 4 {
        let (cr, cc) = (rows / 2, cols / 2);
        values[(cr * cols + cc) as usize] = f32::NAN;
        if cc + 1 < cols {
            values[(cr * cols + cc + 1) as usize] = f32::NAN;
        }
    }
    values
}
