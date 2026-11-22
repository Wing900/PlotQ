//! Group 4 image matrix: the chart frame under the conditions the review
//! listed as uncovered.
//!
//! Each case renders the same chart through the product path and writes a PNG
//! plus a JSON record of what the case exercised. Cases that need a device
//! print `gx-gpu-tests=off` and write nothing unless `GX_GPU_TESTS=1` is set.
//!
//! The matrix is evidence, not an acceptance verdict: a case names the
//! condition and the observable it pins, and the JSON carries the numbers a
//! reader needs to check the claim.
use matplotlib_gx_core::{
    draw::clip::ClipRect,
    draw::frame::{FrameSlot, FrameTarget},
    model::{Line2D, LineData, LineId, LineStyle},
    render::chart::{ChartTextAdapter, ChartTextStyle, ChartTextStyles},
    render::primitives::image::{
        ImageData, ImageDraw, ImageHandle, ImageScene, ImageStyle, InterpMode, LutSpec, Origin,
    },
    render::primitives::stroke::{LineAppearance, LineRenderRequest, LineView},
    render::{OffscreenRenderer, RendererConfig},
    solve::axes::layout::{
        ServiceMeasurer,
        assembly::{ChartLayoutSolver, ChartRequest, TickStepHint},
        axis_work::AxisText,
    },
    solve::axes::*,
    solve::{AxisRange, OffsetMode},
    text::*,
};
use std::path::{Path, PathBuf};
use std::sync::Arc;

type Fallible<T> = Result<T, Box<dyn std::error::Error>>;

const WIDTH: u32 = 800;
const HEIGHT: u32 = 600;
const DPI: f64 = 100.0;

fn gpu_enabled() -> bool {
    std::env::var("GX_GPU_TESTS").is_ok_and(|value| value == "1")
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn manifest() -> Fallible<FontManifest> {
    Ok(FontManifest::new()
        .with_face(FontFaceRecord {
            role: FontRole::Primary,
            family: "DejaVu Sans".into(),
            path: root().join("tests/fixtures/gx-t1-text/DejaVuSans.ttf"),
            sha256: "3fdf69cabf06049ea70a00b5919340e2ce1e6d02b0cc3c4b44fb6801bd1e0d22".into(),
            face_index: 0,
            weight: 400,
            license: "DejaVu Fonts License".into(),
            covers_han: false,
        })?
        .with_face(FontFaceRecord {
            role: FontRole::Fallback,
            family: "SimHei".into(),
            path: root().join("tests/fixtures/gx-t1-text/SimHei.ttf"),
            sha256: "aa4560dd8fe5645745fed3ffa301c3ca4d6c03cbd738145b613303961ba733b8".into(),
            face_index: 0,
            weight: 400,
            license: "Proprietary Microsoft Windows system font; test fixture only".into(),
            covers_han: true,
        })?)
}

fn axis_config(font_size_pt: f64) -> AxisConfig {
    AxisConfig {
        nbins: 5,
        tick: TickStyle {
            length_pt: 3.5,
            width_pt: 0.8,
            pad_pt: 3.5,
            direction: TickDirection::Out,
        },
        label: LabelStyle {
            font_size_pt,
            unicode_minus: true,
            offset_mode: OffsetMode::Auto,
            scientific: true,
            power_limits: (-5, 6),
            offset_threshold: 4,
        },
    }
}

/// Everything one case varies. Defaults reproduce the base chart.
#[derive(Clone)]
struct Case {
    name: &'static str,
    condition: &'static str,
    width: u32,
    height: u32,
    dpi: f64,
    font_size_pt: f64,
    x_limits: [f64; 2],
    y_limits: [f64; 2],
    x_name: &'static str,
    y_name: &'static str,
    title: &'static str,
    alpha: f32,
    clip: Option<[f64; 4]>,
    reverse_image_extent: bool,
}

impl Case {
    fn new(name: &'static str, condition: &'static str) -> Self {
        Self {
            name,
            condition,
            width: WIDTH,
            height: HEIGHT,
            dpi: DPI,
            font_size_pt: 10.0,
            x_limits: [0.0, 10.0],
            y_limits: [-1.0, 1.0],
            x_name: "Time",
            y_name: "Amplitude",
            title: "GX product chart",
            alpha: 1.0,
            clip: None,
            reverse_image_extent: false,
        }
    }
}

fn solve(case: &Case, service: &mut TextService) -> Fallible<Arc<ChartLayout>> {
    let style = TextStyle {
        font_size_pt: case.font_size_pt,
        dpi: case.dpi,
        weight: 400,
        italic: false,
        wrap: TextWrap::None,
    };
    // The axes rect is a fixed fraction of the canvas, so a shrink leaves the
    // same chart with less room rather than a rect that no longer fits.
    let axes = AxesRequest::new(
        Canvas::new(case.width, case.height, case.dpi)?,
        AxesRect::new(
            case.width as f64 * 0.125,
            case.height as f64 * 0.1333,
            case.width as f64 * 0.75,
            case.height as f64 * 0.75,
        )?,
        AxisRange::new(case.x_limits[0], case.x_limits[1])?,
        AxisRange::new(case.y_limits[0], case.y_limits[1])?,
        axis_config(case.font_size_pt),
        axis_config(case.font_size_pt),
    )?;
    let request = ChartRequest::new(
        axes,
        AxisText {
            axis_name: case.x_name.into(),
            title: case.title.into(),
        },
        AxisText {
            axis_name: case.y_name.into(),
            title: String::new().into(),
        },
        YLabelSide::Left,
    );
    Ok(ChartLayoutSolver::new().layout(
        &request,
        &mut ServiceMeasurer::new(service, style),
        TickStepHint::NONE,
    )?)
}

/// A 16x16 checker image, so a reverse or a clip is visible without a LUT.
fn checker() -> ImageData {
    let mut pixels = Vec::with_capacity(16 * 16 * 4);
    for y in 0..16 {
        for x in 0..16 {
            let on = (x / 4 + y / 4) % 2 == 0;
            pixels.extend_from_slice(if on {
                &[30, 90, 200, 255]
            } else {
                &[220, 60, 40, 255]
            });
        }
    }
    ImageData::Rgba8(pixels)
}

fn image_style() -> ImageStyle {
    ImageStyle {
        vmin: 0.0,
        vmax: 1.0,
        clip: false,
        interp: InterpMode::Nearest,
        origin: Origin::Upper,
        lut: LutSpec::from_packed(
            2,
            vec![
                0, 0, 0, 255, 255, 255, 255, 255, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
        )
        .expect("two-bin lut"),
    }
}

struct Outcome {
    png: PathBuf,
    json: PathBuf,
}

fn render(case: &Case, folder: &Path, force_t3: bool) -> Fallible<Option<Outcome>> {
    let mut service = TextService::new(&manifest()?, TextLimits::default())?;
    let layout = solve(case, &mut service)?;
    let text_style = ChartTextStyle {
        text: TextStyle {
            font_size_pt: case.font_size_pt,
            dpi: case.dpi,
            weight: 400,
            italic: false,
            wrap: TextWrap::None,
        },
        color: [0, 0, 0, 255],
    };
    let batch = ChartTextAdapter::new().prepare(
        &layout,
        &mut service,
        ChartTextStyles {
            tick: text_style,
            axis_name: text_style,
            title: text_style,
        },
        case.width,
        case.height,
    )?;

    let mut scene = ImageScene::new();
    let handle: ImageHandle = scene.insert((16, 16), checker(), image_style())?;
    let (left, bottom, width, height) = layout.plot_rect();
    let extent = if case.reverse_image_extent {
        [left + width, left, bottom + height, bottom]
    } else {
        [left, left + width, bottom, bottom + height]
    };
    let mut draw = ImageDraw::new(extent);
    draw.alpha = case.alpha;
    draw.clip = case
        .clip
        .map(|rect| ClipRect::from_display_pixels(rect[0], rect[1], rect[2], rect[3]))
        .transpose()?;
    let handles = [handle];
    let draws = [draw];

    let mut points: Vec<Vec<[f64; 2]>> = Vec::new();
    for side in [
        SpineSide::Bottom,
        SpineSide::Top,
        SpineSide::Left,
        SpineSide::Right,
    ] {
        let segment = match side {
            SpineSide::Bottom => layout.spines().bottom(),
            SpineSide::Top => layout.spines().top(),
            SpineSide::Left => layout.spines().left(),
            SpineSide::Right => layout.spines().right(),
        };
        let segment = segment.segment();
        points.push(vec![
            [segment.start().x_px(), segment.start().y_px()],
            [segment.end().x_px(), segment.end().y_px()],
        ]);
    }
    for axis in [layout.x_axis(), layout.y_axis()] {
        for tick in axis.ticks() {
            if let Some(s) = tick.segment() {
                points.push(vec![
                    [s.start().x_px(), s.start().y_px()],
                    [s.end().x_px(), s.end().y_px()],
                ]);
            }
        }
    }
    points.push(
        (0..1024)
            .map(|i| {
                let t = i as f64 / 1023.0;
                [
                    left + t * width,
                    bottom + (0.5 + 0.4 * (t * 10.0).sin()) * height,
                ]
            })
            .collect(),
    );

    let lines = points
        .iter()
        .enumerate()
        .map(|(i, p)| {
            Line2D::new(
                LineId::new(i as u64 + 1),
                LineData::from_points(p.clone()),
                LineStyle {
                    color: [0.1, 0.3, 0.8, 1.0],
                    width_points: 1.0,
                    visible: true,
                },
            )
        })
        .collect::<Result<Vec<_>, _>>()?;
    let view = LineView::from_ranges(
        [0.0, case.width as f64],
        [0.0, case.height as f64],
        [case.width as f64, case.height as f64],
        case.dpi,
    )?;
    let requests = lines
        .iter()
        .map(|line| LineRenderRequest {
            line,
            view,
            appearance: LineAppearance::default(),
            dash: None,
        })
        .collect::<Vec<_>>();
    let mut order = (0..lines.len())
        .map(|i| matplotlib_gx_core::render::SceneItem::Stroke(i as u32))
        .collect::<Vec<_>>();
    order.insert(0, matplotlib_gx_core::render::SceneItem::Image(0));
    let slots = (0..lines.len())
        .map(|i| FrameSlot {
            slot: i as u32,
            target: FrameTarget::Line(i as u32),
            zorder: i as f64 + 1.0,
            insertion_index: i as u64,
            clip: None,
        })
        .collect::<Vec<_>>();

    let mut renderer =
        OffscreenRenderer::new(RendererConfig::new(case.width, case.height, [255; 4]))?;

    // The image quad is mapped in the same display-pixel space the layout
    // produced, so the transform spans the plot rect and not the data limits.
    let transform = matplotlib_gx_core::solve::LinearTransform::new(
        [left, left + width],
        [bottom, bottom + height],
        [width, height],
    )?;
    let mut frame = matplotlib_gx_core::render::SceneFrame::new(transform, &order);
    frame.lines = &requests;
    frame.stroke_slots = &slots;
    frame.images = &scene;
    frame.image_order = &handles;
    frame.image_draws = &draws;
    let (report, text_backend) = if force_t3 {
        renderer.init_depth_text()?;
        let transaction = renderer.prepare_depth_text_batch(&mut service, batch.clone())?;
        (
            renderer.draw_scene_depth_with_text_batch(frame, transaction)?,
            "t3",
        )
    } else {
        let (report, receipt) =
            renderer.draw_scene_depth_with_text_request(frame, batch.clone(), &mut service)?;
        let backend = match receipt {
            Some(receipt) if receipt.published => "resident",
            Some(_) => return Err("Resident scene text was submitted without publication".into()),
            None => "t3-fallback",
        };
        (report, backend)
    };
    let image = renderer.readback_depth()?;

    std::fs::create_dir_all(folder)?;
    let png = folder.join(format!("{}.png", case.name));
    let file = std::fs::File::create(&png)?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), image.width, image.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(&image.rgba)?;

    let labels = batch
        .labels
        .iter()
        .map(|label| {
            serde_json::json!({
                "id": [label.id.slot, label.id.generation],
                "text": label.shaped.text(),
                "left": label.placement.left,
                "top": label.placement.top,
                "glyphs": label.glyph_count(),
                "rotation": label.rotation_degrees,
            })
        })
        .collect::<Vec<_>>();
    let json = folder.join(format!("{}.json", case.name));
    serde_json::to_writer_pretty(
        std::fs::File::create(&json)?,
        &serde_json::json!({
            "case": case.name,
            "condition": case.condition,
            "canvas": [case.width, case.height, case.dpi],
            "font_size_pt": case.font_size_pt,
            "x_limits": case.x_limits,
            "y_limits": case.y_limits,
            "x_ticks": layout.x_axis().drawable_ticks().map(|t| serde_json::json!({"value": t.identity().value(), "label": t.label()})).collect::<Vec<_>>(),
            "y_ticks": layout.y_axis().drawable_ticks().map(|t| serde_json::json!({"value": t.identity().value(), "label": t.label()})).collect::<Vec<_>>(),
            "plot_rect": [left, bottom, width, height],
            "image_extent": extent,
            "image_alpha": case.alpha,
            "image_clip": case.clip,
            "image_draws": report.image.draws,
            "image_textures_created": report.image.textures_created,
            "submits": report.depth.submits,
            "text_backend": text_backend,
            "labels": labels,
        }),
    )?;
    Ok(Some(Outcome { png, json }))
}

fn cases() -> Vec<Case> {
    let mut list = Vec::new();

    let mut base = Case::new("01-base", "baseline frame at 800x600, 100 dpi");
    base.title = "GX product chart";
    list.push(base);

    let mut reversed_x = Case::new("02-reverse-x", "x limits supplied high to low");
    reversed_x.x_limits = [10.0, 0.0];
    reversed_x.title = "x reversed";
    list.push(reversed_x);

    let mut reversed_y = Case::new("03-reverse-y", "y limits supplied high to low");
    reversed_y.y_limits = [1.0, -1.0];
    reversed_y.title = "y reversed";
    list.push(reversed_y);

    let mut reverse_image = Case::new(
        "04-reverse-image-extent",
        "image extent supplied right-to-left and top-to-bottom",
    );
    reverse_image.reverse_image_extent = true;
    reverse_image.title = "image extent reversed";
    list.push(reverse_image);

    let mut dpi_150 = Case::new("05-dpi-150", "150 dpi at the same physical canvas");
    dpi_150.dpi = 150.0;
    dpi_150.width = 1200;
    dpi_150.height = 900;
    dpi_150.title = "150 dpi";
    list.push(dpi_150);

    let mut dpi_200 = Case::new("06-dpi-200", "200 dpi at the same physical canvas");
    dpi_200.dpi = 200.0;
    dpi_200.width = 1600;
    dpi_200.height = 1200;
    dpi_200.title = "200 dpi";
    list.push(dpi_200);

    let mut cjk = Case::new("07-cjk", "Han labels resolved through the SimHei fallback");
    cjk.x_name = "\u{65f6}\u{95f4}";
    cjk.y_name = "\u{5e45}\u{5ea6}";
    cjk.title = "\u{56fe}\u{8868}\u{6807}\u{9898}";
    list.push(cjk);

    let mut large = Case::new("08-font-24pt", "24 pt labels on the base canvas");
    large.font_size_pt = 24.0;
    large.title = "24 pt";
    list.push(large);

    let mut half = Case::new("09-alpha-half", "image drawn at alpha 0.5 over the curve");
    half.alpha = 0.5;
    half.title = "image alpha 0.5";
    list.push(half);

    let mut clipped = Case::new("10-clip", "image clipped to the left half of the plot rect");
    clipped.clip = Some([100.0, 80.0, 400.0, 500.0]);
    clipped.title = "image clipped";
    list.push(clipped);

    let mut small = Case::new(
        "11-small-window",
        "320x240 canvas, the smallest size the layout supports",
    );
    small.width = 320;
    small.height = 240;
    small.font_size_pt = 8.0;
    small.title = "small";
    list.push(small);

    list
}

fn main() -> Fallible<()> {
    let folder = std::env::args()
        .nth(1)
        .ok_or("supply an output folder for the matrix")?;
    let folder = PathBuf::from(folder);
    let cases = cases();
    let force_t3 = std::env::args().skip(2).any(|arg| arg == "--t3");
    let mut written = Vec::new();

    if !gpu_enabled() {
        eprintln!("gx-gpu-tests=off: the image matrix needs a device");
        for case in &cases {
            println!("{}\t{}", case.name, case.condition);
        }
        return Ok(());
    }

    for case in &cases {
        match render(case, &folder, force_t3)? {
            Some(outcome) => {
                println!("{}\t{}", case.name, outcome.png.display());
                written.push(serde_json::json!({
                    "case": case.name,
                    "condition": case.condition,
                    "png": outcome.png.display().to_string(),
                    "json": outcome.json.display().to_string(),
                }));
            }
            None => println!("{}\tskipped", case.name),
        }
    }

    // A restore round trip: shrink then render the baseline again. The
    // renderer is rebuilt, so the case pins that the restored frame matches
    // the baseline frame byte for byte.
    let restore_folder = folder.join("restore");
    let mut base = Case::new(
        "12-restore-baseline",
        "baseline rendered after the shrink, for a byte comparison",
    );
    base.title = "GX product chart";
    let _ = render(&base, &restore_folder, force_t3)?;
    let shrink = render(
        &{
            let mut small = Case::new("12-restore-shrink", "shrink to 320x240 before the restore");
            small.width = 320;
            small.height = 240;
            small.font_size_pt = 8.0;
            small
        },
        &restore_folder,
        force_t3,
    )?;
    let restored = render(
        &{
            let mut back = Case::new("12-restore-after", "rendered at 800x600 after the shrink");
            back.title = "GX product chart";
            back
        },
        &restore_folder,
        force_t3,
    )?;
    let same = match (
        &restored,
        restore_folder.join("12-restore-baseline.png").exists(),
    ) {
        (Some(_), true) => {
            let a = std::fs::read(restore_folder.join("12-restore-after.png"))?;
            let b = std::fs::read(restore_folder.join("12-restore-baseline.png"))?;
            a == b
        }
        _ => false,
    };
    serde_json::to_writer_pretty(
        std::fs::File::create(folder.join("restore.json"))?,
        &serde_json::json!({
            "shrink": shrink.map(|o| o.png.display().to_string()),
            "restored": restored.map(|o| o.png.display().to_string()),
            "restored_matches_baseline_bytes": same,
        }),
    )?;

    serde_json::to_writer_pretty(
        std::fs::File::create(folder.join("matrix.json"))?,
        &serde_json::json!({ "cases": written }),
    )?;
    println!("wrote {} cases to {}", written.len(), folder.display());
    Ok(())
}
