//! Interactive thin-lens bench. All optical calculations live in this example.
//! Run: cargo run --manifest-path playground/Cargo.toml --example optics --release
use plotq::*;
use sha2::{Digest, Sha256};

const BACKGROUND: Color = Color::rgba(252, 249, 246, 255);
const PANEL: Color = Color::rgba(244, 237, 247, 255);
const GRID: Color = Color::rgba(233, 227, 233, 255);
const MUTED: Color = Color::rgba(125, 118, 140, 255);
const INK: Color = Color::rgba(79, 70, 91, 255);
const CORAL: Color = Color::rgba(217, 119, 132, 255);
const CYAN: Color = Color::rgba(98, 165, 167, 255);
const GOLD: Color = Color::rgba(185, 139, 76, 255);
const APERTURE: f64 = 2.35;
const RAYS: usize = 9;

#[derive(Clone, Copy, PartialEq)]
struct Optics {
    object: [f64; 2],
    lens: f64,
    focal: f64,
}
impl Default for Optics {
    fn default() -> Self {
        Self {
            object: [-5.5, 1.75],
            lens: 0.,
            focal: 2.3,
        }
    }
}
impl Optics {
    fn image(self) -> Option<[f64; 2]> {
        let u = self.lens - self.object[0];
        let reciprocal = 1. / self.focal - 1. / u;
        if reciprocal.abs() < 1e-6 {
            return None;
        }
        let v = 1. / reciprocal;
        Some([self.lens + v, -self.object[1] * v / u])
    }
    fn hit(self, index: usize) -> f64 {
        match index {
            0 => self.object[1],
            1 => 0.,
            _ => -1.9 + (index - 2) as f64 * 3.8 / (RAYS - 3) as f64,
        }
    }
    fn ray(self, index: usize) -> [[f64; 2]; 3] {
        let hit = self.hit(index);
        let slope_in = (hit - self.object[1]) / (self.lens - self.object[0]);
        let slope_out = slope_in - hit / self.focal;
        [
            self.object,
            [self.lens, hit],
            [12., hit + slope_out * (12. - self.lens)],
        ]
    }
    fn lens_shape(self) -> Vec<[f64; 2]> {
        let mut points = Vec::with_capacity(98);
        for side in [-1., 1.] {
            for index in 0..=48 {
                let t = if side < 0. {
                    index as f64 / 48.
                } else {
                    1. - index as f64 / 48.
                };
                let y = (2. * t - 1.) * APERTURE;
                let q = (y / APERTURE).powi(2);
                let half_width = 0.075 + 0.24 * if self.focal > 0. { 1. - q } else { q };
                points.push([self.lens + side * half_width, y]);
            }
        }
        points
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Drag {
    None,
    Object,
    Lens,
    Focus,
}

struct Bench {
    model: Optics,
    previous: Option<Optics>,
    size: [f64; 2],
    drag: Drag,
    held: bool,
    keys: [bool; 3],
    extensions: bool,
    previous_extensions: bool,
    clipped: Vec<ObjectId>,
    rays: Vec<(LineId, LineId)>,
    lens_fill: FillId,
    lens_edge: LineId,
    object: LineId,
    object_head: FillId,
    image: LineId,
    image_head: FillId,
    grab: ScatterId,
    foci: ScatterId,
    focus_labels: [TextId; 2],
    object_label: TextId,
    image_label: TextId,
    panels: [FillId; 2],
    mode: TextId,
    readout: TextId,
    status: TextId,
    controls: TextId,
}

fn stroke(
    ctx: &mut InitCtx<'_>,
    points: impl AsRef<[[f64; 2]]>,
    style: LineStyle,
    z: i32,
) -> Result<LineId, AppError> {
    let id = ctx.add_line(points, style)?;
    ctx.set_z_index(id, z)?;
    Ok(id)
}
fn label(
    ctx: &mut InitCtx<'_>,
    text: &str,
    position: [f64; 2],
    size: f64,
    color: Color,
    screen: bool,
) -> Result<TextId, AppError> {
    let id = ctx.add_text(text, position, TextStyle { size, color })?;
    ctx.set_z_index(id, if screen { 110 } else { 65 })?;
    if screen {
        ctx.set_space(id, Space::Screen)?;
    }
    Ok(id)
}
fn rectangle(left: f64, top: f64, right: f64, bottom: f64) -> [[f64; 2]; 4] {
    [[left, top], [right, top], [right, bottom], [left, bottom]]
}
fn arrow_head(tip: [f64; 2]) -> [[f64; 2]; 3] {
    let base = tip[1] - tip[1].signum() * 0.25;
    [tip, [tip[0] - 0.13, base], [tip[0] + 0.13, base]]
}

impl Bench {
    fn setup(ctx: &mut InitCtx<'_>) -> Result<Self, AppError> {
        let model = Optics::default();
        let mut clipped = Vec::new();
        for x in -12..=12 {
            clipped.push(
                stroke(
                    ctx,
                    [[x as f64, -6.], [x as f64, 6.]],
                    LineStyle::new().color(GRID).width(0.7),
                    -20,
                )?
                .into(),
            );
        }
        for y in -5..=5 {
            clipped.push(
                stroke(
                    ctx,
                    [[-14., y as f64], [14., y as f64]],
                    LineStyle::new().color(GRID).width(0.7),
                    -20,
                )?
                .into(),
            );
        }
        clipped.push(
            stroke(
                ctx,
                [[-14., 0.], [14., 0.]],
                LineStyle::new().color(MUTED).width(1.),
                -10,
            )?
            .into(),
        );
        let shape = model.lens_shape();
        let lens_fill = ctx.add_fill(
            &shape,
            FillStyle {
                color: Color::rgba(176, 215, 213, 130),
            },
        )?;
        ctx.set_z_index(lens_fill, 10)?;
        let mut outline = shape.clone();
        outline.push(shape[0]);
        let lens_edge = stroke(ctx, outline, LineStyle::new().color(CYAN).width(1.5), 40)?;
        clipped.extend::<[ObjectId; 2]>([lens_fill.into(), lens_edge.into()]);
        let mut rays = Vec::new();
        for index in 0..RAYS {
            let color = match index {
                0 => GOLD,
                1 => CYAN,
                _ => Color::rgba(157, 164, 198, 255),
            };
            let ray = stroke(
                ctx,
                model.ray(index),
                LineStyle::new()
                    .color(color)
                    .width(if index < 2 { 1.8 } else { 0.9 }),
                20,
            )?;
            let extension = stroke(
                ctx,
                [[0., 0.]],
                LineStyle::new().color(color).width(0.9).dashed(&[5., 5.])?,
                15,
            )?;
            rays.push((ray, extension));
            clipped.extend::<[ObjectId; 2]>([ray.into(), extension.into()]);
        }
        let object = stroke(
            ctx,
            [[model.object[0], 0.], model.object],
            LineStyle::new().color(CORAL).width(2.5),
            60,
        )?;
        let object_head = ctx.add_fill(arrow_head(model.object), FillStyle { color: CORAL })?;
        ctx.set_z_index(object_head, 60)?;
        let initial_image = model
            .image()
            .ok_or_else(|| AppError::new("invalid initial optics"))?;
        let image = stroke(
            ctx,
            [[initial_image[0], 0.], initial_image],
            LineStyle::new().color(CYAN).width(2.5),
            55,
        )?;
        let image_head = ctx.add_fill(arrow_head(initial_image), FillStyle { color: CYAN })?;
        ctx.set_z_index(image_head, 55)?;
        let grab = ctx.add_scatter([model.object], ScatterStyle::new().size(11.).color(CORAL))?;
        let foci = ctx.add_scatter(
            [
                [model.lens - model.focal, 0.],
                [model.lens + model.focal, 0.],
            ],
            ScatterStyle::new().size(7.).color(GOLD),
        )?;
        ctx.set_z_index(grab, 70)?;
        ctx.set_z_index(foci, 45)?;
        let focus_labels = [
            label(ctx, "F", [-2.3, -0.4], 14., GOLD, false)?,
            label(ctx, "F'", [2.3, -0.4], 14., GOLD, false)?,
        ];
        let object_label = label(ctx, "物体", [-5.5, 2.1], 12., CORAL, false)?;
        let image_label = label(ctx, "像", [4., -1.8], 12., CYAN, false)?;
        clipped.extend::<[ObjectId; 10]>([
            object.into(),
            object_head.into(),
            image.into(),
            image_head.into(),
            grab.into(),
            foci.into(),
            focus_labels[0].into(),
            focus_labels[1].into(),
            object_label.into(),
            image_label.into(),
        ]);
        let top = ctx.add_fill(rectangle(0., 0., 1., 1.), FillStyle { color: PANEL })?;
        let bottom = ctx.add_fill(rectangle(0., 0., 1., 1.), FillStyle { color: PANEL })?;
        for panel in [top, bottom] {
            ctx.set_space(panel, Space::Screen)?;
            ctx.set_z_index(panel, 100)?;
        }
        label(ctx, "光学实验台", [30., 46.], 27., INK, true)?;
        label(
            ctx,
            "拖动物体、透镜或焦点；拖动空白处平移，滚轮缩放。",
            [30., 78.],
            13.,
            MUTED,
            true,
        )?;
        let mode = label(ctx, "凸透镜 · 会聚", [900., 46.], 14., CYAN, true)?;
        let readout = label(ctx, "", [30., 700.], 17., INK, true)?;
        let status = label(ctx, "", [30., 730.], 13., MUTED, true)?;
        let controls = label(
            ctx,
            "C 切换透镜    +/- 调焦    V 虚线开关    R 复位",
            [30., 760.],
            13.,
            MUTED,
            true,
        )?;
        Ok(Self {
            model,
            previous: None,
            size: [0., 0.],
            drag: Drag::None,
            held: false,
            keys: [false; 3],
            extensions: true,
            previous_extensions: false,
            clipped,
            rays,
            lens_fill,
            lens_edge,
            object,
            object_head,
            image,
            image_head,
            grab,
            foci,
            focus_labels,
            object_label,
            image_label,
            panels: [top, bottom],
            mode,
            readout,
            status,
            controls,
        })
    }
    fn input(&mut self, ctx: &mut FrameCtx<'_>) -> Result<(), AppError> {
        let keys = [
            ctx.key_down(KeyCode::KeyC),
            ctx.key_down(KeyCode::KeyV),
            ctx.key_down(KeyCode::KeyR),
        ];
        if keys[0] && !self.keys[0] {
            self.model.focal = -self.model.focal;
        }
        if keys[1] && !self.keys[1] {
            self.extensions = !self.extensions;
        }
        if keys[2] && !self.keys[2] {
            self.model = Optics::default();
            ctx.set_view([0., 0.], 12.)?;
            self.drag = Drag::None;
        }
        self.keys = keys;
        let direction = f64::from(u8::from(ctx.key_down(KeyCode::Equal)))
            - f64::from(u8::from(ctx.key_down(KeyCode::Minus)));
        self.model.focal = self.model.focal.signum()
            * (self.model.focal.abs() + direction * f64::from(ctx.dt()).min(0.1) * 1.5)
                .clamp(0.7, 4.5);
        let down = ctx.mouse_down(MouseButton::Left);
        if down && !self.held {
            if let Some(p) = ctx.mouse_pos(Space::World) {
                let near = |a: [f64; 2]| (p[0] - a[0]).hypot(p[1] - a[1]) < 0.45;
                self.drag = if near(self.model.object) {
                    Drag::Object
                } else if near([self.model.lens + self.model.focal, 0.]) {
                    Drag::Focus
                } else if (p[0] - self.model.lens).abs() < 0.4 && p[1].abs() < APERTURE {
                    Drag::Lens
                } else {
                    Drag::None
                };
            }
        }
        if !down {
            self.drag = Drag::None;
        }
        self.held = down;
        if down {
            if let Some(p) = ctx.mouse_pos(Space::World) {
                match self.drag {
                    Drag::Object => {
                        self.model.object = [
                            p[0].clamp(-10., self.model.lens - 0.8),
                            p[1].clamp(0.35, 2.1),
                        ]
                    }
                    Drag::Lens => {
                        self.model.lens = p[0].clamp((self.model.object[0] + 0.8).max(-3.), 3.)
                    }
                    Drag::Focus => {
                        self.model.focal = self.model.focal.signum()
                            * (p[0] - self.model.lens).abs().clamp(0.7, 4.5)
                    }
                    Drag::None => {}
                }
            }
        }
        if self.drag == Drag::None {
            ctx.default_pan_zoom()?;
        }
        Ok(())
    }
    fn layout(&mut self, ctx: &mut FrameCtx<'_>) -> Result<(), AppError> {
        let size = ctx.viewport_size();
        if size == self.size {
            return Ok(());
        }
        self.size = size;
        let [w, h] = size;
        let clip = ClipRect::new(20., 112., (w - 20.).max(20.), (h - 140.).max(112.))?;
        for id in &self.clipped {
            ctx.set_clip(*id, Some(clip))?;
        }
        ctx.set_fill(self.panels[0], &rectangle(0., 0., w, 100.))?;
        ctx.set_fill(self.panels[1], &rectangle(0., (h - 128.).max(0.), w, h))?;
        ctx.set_position(self.mode, [(w - 260.).max(330.), 46.])?;
        ctx.set_position(self.readout, [30., h - 93.])?;
        ctx.set_position(self.status, [30., h - 65.])?;
        ctx.set_position(self.controls, [30., h - 32.])?;
        Ok(())
    }
    fn redraw(&mut self, ctx: &mut FrameCtx<'_>) -> Result<(), AppError> {
        self.input(ctx)?;
        self.layout(ctx)?;
        if self.previous == Some(self.model) && self.previous_extensions == self.extensions {
            return Ok(());
        }
        let p = self.model;
        let image = p.image();
        let virtual_image = image.is_some_and(|point| point[0] < p.lens);
        for (index, &(ray, extension)) in self.rays.iter().enumerate() {
            let points = p.ray(index);
            ctx.set_line(ray, &points)?;
            ctx.set_visible(extension, virtual_image && self.extensions)?;
            if let Some(point) = image.filter(|_| virtual_image && self.extensions) {
                let x = point[0].max(-12.);
                let slope = (points[2][1] - points[1][1]) / (points[2][0] - points[1][0]);
                ctx.set_line(
                    extension,
                    &[points[1], [x, points[1][1] + slope * (x - p.lens)]],
                )?;
            }
        }
        if self
            .previous
            .is_none_or(|old| old.lens != p.lens || old.focal.signum() != p.focal.signum())
        {
            let shape = p.lens_shape();
            ctx.set_fill(self.lens_fill, &shape)?;
            let mut outline = shape;
            outline.push(outline[0]);
            ctx.set_line(self.lens_edge, &outline)?;
        }
        ctx.set_line(self.object, &[[p.object[0], 0.], p.object])?;
        ctx.set_fill(self.object_head, &arrow_head(p.object))?;
        ctx.set_scatter(self.grab, &[p.object])?;
        ctx.set_scatter(self.foci, &[[p.lens - p.focal, 0.], [p.lens + p.focal, 0.]])?;
        ctx.set_position(self.focus_labels[0], [p.lens - p.focal - 0.05, -0.4])?;
        ctx.set_position(self.focus_labels[1], [p.lens + p.focal - 0.05, -0.4])?;
        ctx.set_position(self.object_label, [p.object[0] - 0.3, p.object[1] + 0.42])?;
        let visible = image.is_some_and(|point| point[0].abs() < 12. && point[1].abs() < 5.);
        ctx.set_visible(self.image, visible)?;
        ctx.set_visible(self.image_head, visible)?;
        ctx.set_visible(self.image_label, visible)?;
        if let Some(point) = image.filter(|_| visible) {
            let color = if virtual_image { GOLD } else { CYAN };
            ctx.set_line(self.image, &[[point[0], 0.], point])?;
            ctx.set_fill(self.image_head, &arrow_head(point))?;
            ctx.set_color(self.image, color)?;
            ctx.set_color(self.image_head, color)?;
            ctx.set_color(self.image_label, color)?;
            ctx.set_text(
                self.image_label,
                if virtual_image { "虚像" } else { "实像" },
            )?;
            ctx.set_position(
                self.image_label,
                [
                    point[0] - 0.3,
                    point[1] + if point[1] < 0. { -0.4 } else { 0.4 },
                ],
            )?;
        }
        let u = p.lens - p.object[0];
        let mode = if p.focal > 0. {
            "凸透镜 · 会聚"
        } else {
            "凹透镜 · 发散"
        };
        ctx.set_text(self.mode, mode)?;
        let readout = match image {
            Some(point) => format!(
                "物距 u  {u:.2}    焦距 f  {:+.2}    像距 v  {:+.2}    放大率  {:+.2}",
                p.focal,
                point[0] - p.lens,
                -(point[0] - p.lens) / u
            ),
            None => format!("物距 u  {u:.2}    焦距 f  {:+.2}    像位于无穷远", p.focal),
        };
        ctx.set_text(self.readout, &readout)?;
        let description = if image.is_none() {
            "出射光线平行"
        } else if virtual_image {
            "虚像 · 正立 | 虚线为光线的反向延长线"
        } else {
            "实像 · 倒立 | 出射光线在右侧会聚"
        };
        ctx.set_text(self.status, &format!("{description} | 薄透镜近轴模型"))?;
        self.previous = Some(p);
        self.previous_extensions = self.extensions;
        Ok(())
    }
}

// Read the installed font; no proprietary font file is bundled with the example.
fn chinese_fonts() -> Result<FontManifest, AppError> {
    let windows =
        std::env::var_os("WINDIR").ok_or_else(|| AppError::new("需要 Windows 系统字体目录"))?;
    let path = std::path::PathBuf::from(windows).join("Fonts/msyh.ttc");
    let bytes = std::fs::read(&path)
        .map_err(|error| AppError::new(format!("无法读取微软雅黑：{error}")))?;
    FontManifest::new()
        .with_face(FontFaceRecord {
            role: FontRole::Primary,
            family: "Microsoft YaHei".into(),
            path,
            sha256: format!("{:x}", Sha256::digest(&bytes)),
            face_index: 0,
            weight: 400,
            license: "Microsoft Windows system font; loaded from local installation".into(),
            covers_han: true,
        })
        .map_err(|error| AppError::new(error.to_string()))
}

fn main() -> Result<(), AppError> {
    App::new(
        "PlotQ 光学实验台 | C 切换透镜 | +/- 调焦 | V 虚线 | R 复位",
        1440,
        900,
    )
    .fonts(chinese_fonts()?)
    .background(BACKGROUND)
    .view_world([0., 0.], 12.)
    .run(Bench::setup, Bench::redraw)
}
