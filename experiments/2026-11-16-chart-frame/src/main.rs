//! Complete chart through the product layout and ordered frame APIs.
use matplotlib_gx_core::{
    draw::frame::{FrameSlot, FrameTarget},
    model::{Line2D, LineData, LineId, LineStyle},
    render::chart::{ChartTextAdapter, ChartTextStyle, ChartTextStyles},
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
use std::{fs::File, io::BufWriter, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = std::env::args()
        .nth(1)
        .ok_or("supply a new output PNG path")?;
    let offset = std::env::args().any(|arg| arg == "--offset");
    let manifest = FontManifest::new().with_face(FontFaceRecord {
        role: FontRole::Primary,
        family: "DejaVu Sans".into(),
        path: root.join("tests/fixtures/gx-t1-text/DejaVuSans.ttf"),
        sha256: "3fdf69cabf06049ea70a00b5919340e2ce1e6d02b0cc3c4b44fb6801bd1e0d22".into(),
        face_index: 0,
        weight: 400,
        license: "DejaVu Fonts License".into(),
        covers_han: false,
    })?;
    let mut service = TextService::new(&manifest, TextLimits::default())?;
    let style = TextStyle {
        font_size_pt: 10.0,
        dpi: 100.0,
        weight: 400,
        italic: false,
        wrap: TextWrap::None,
    };
    let config = AxisConfig {
        nbins: 5,
        tick: TickStyle {
            length_pt: 3.5,
            width_pt: 0.8,
            pad_pt: 3.5,
            direction: TickDirection::Out,
        },
        label: LabelStyle {
            font_size_pt: 10.0,
            unicode_minus: true,
            offset_mode: OffsetMode::Auto,
            scientific: true,
            power_limits: (-5, 6),
            offset_threshold: 4,
        },
    };
    let base_x = if offset { 1_000_000.0 } else { 0.0 };
    let axes = AxesRequest::new(
        Canvas::new(800, 600, 100.0)?,
        AxesRect::new(100.0, 80.0, 600.0, 420.0)?,
        AxisRange::new(base_x, base_x + 10.0)?,
        AxisRange::new(-1.0, 1.0)?,
        config,
        config,
    )?;
    let request = ChartRequest::new(
        axes,
        AxisText {
            axis_name: "Time".into(),
            title: "GX product chart".into(),
        },
        AxisText {
            axis_name: "Amplitude".into(),
            title: "".into(),
        },
        YLabelSide::Left,
    );
    let layout = ChartLayoutSolver::new().layout(
        &request,
        &mut ServiceMeasurer::new(&mut service, style),
        TickStepHint::NONE,
    )?;
    let text_style = ChartTextStyle {
        text: style,
        color: [0, 0, 0, 255],
    };
    let text = ChartTextAdapter::new().prepare(
        &layout,
        &mut service,
        ChartTextStyles {
            tick: text_style,
            axis_name: text_style,
            title: text_style,
        },
        800,
        600,
    )?;
    let mut points = Vec::new();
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
    let (left, bottom, width, height) = layout.plot_rect();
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
    let scene = serde_json::json!({
        "plot_rect": [left, bottom, width, height], "base_x": base_x,
        "x_ticks": layout.x_axis().drawable_ticks().map(|t| serde_json::json!({"value": t.identity().value(), "label": t.label()})).collect::<Vec<_>>(),
        "y_ticks": layout.y_axis().drawable_ticks().map(|t| serde_json::json!({"value": t.identity().value(), "label": t.label()})).collect::<Vec<_>>(),
        "points": points,
    });
    let scene_file = File::options()
        .write(true)
        .create_new(true)
        .open(PathBuf::from(&output).with_extension("json"))?;
    serde_json::to_writer_pretty(scene_file, &scene)?;
    let lines = points
        .into_iter()
        .enumerate()
        .map(|(i, p)| {
            Line2D::new(
                LineId::new(i as u64 + 1),
                LineData::from_points(p),
                LineStyle {
                    color: [0.1, 0.3, 0.8, 1.0],
                    width_points: 1.0,
                    visible: true,
                },
            )
        })
        .collect::<Result<Vec<_>, _>>()?;
    let view = LineView::from_ranges([0.0, 800.0], [0.0, 600.0], [800.0, 600.0], 100.0)?;
    let requests = lines
        .iter()
        .map(|line| LineRenderRequest {
            line,
            view,
            appearance: LineAppearance::default(),
            dash: None,
        })
        .collect::<Vec<_>>();
    let slots = (0..lines.len())
        .map(|i| FrameSlot {
            slot: i as u32,
            target: FrameTarget::Line(i as u32),
            zorder: i as f64,
            insertion_index: i as u64,
            clip: None,
        })
        .collect::<Vec<_>>();
    let mut renderer = OffscreenRenderer::new(RendererConfig::new(800, 600, [255; 4]))?;
    let force_t3 = std::env::args().any(|arg| arg == "--t3");
    let draw = |renderer: &mut OffscreenRenderer, service: &mut TextService, text| {
        if force_t3 {
            renderer.init_depth_text()?;
            let transaction = renderer.prepare_depth_text_batch(service, text)?;
            renderer
                .draw_frame_depth_with_text_batch(&requests, &[], &slots, transaction)
                .map(|(report, _)| (report, false))
        } else {
            renderer
                .draw_frame_depth_with_text_request(&requests, &[], &slots, text, service)
                .map(|(report, receipt)| (report, receipt.is_some_and(|receipt| receipt.published)))
        }
    };
    if std::env::args().any(|arg| arg == "--bench") {
        let mut samples = Vec::new();
        for i in 0..120 {
            let start = std::time::Instant::now();
            draw(&mut renderer, &mut service, text.clone())?;
            let cpu_ns = start.elapsed().as_nanos();
            renderer.wait_for_last_draw(std::time::Duration::from_secs(10))?;
            if i >= 20 {
                samples.push(serde_json::json!({"cpu_ns":cpu_ns, "completion_ns":start.elapsed().as_nanos()}));
            }
        }
        let file = File::options()
            .write(true)
            .create_new(true)
            .open(PathBuf::from(&output).with_extension("bench.json"))?;
        serde_json::to_writer_pretty(file, &samples)?;
    }
    let (report, resident) = draw(&mut renderer, &mut service, text)?;
    let image = renderer.readback_depth_straight()?;
    let file = File::options().write(true).create_new(true).open(output)?;
    let mut encoder = png::Encoder::new(BufWriter::new(file), image.width, image.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(&image.rgba)?;
    println!(
        "submits={} text={}",
        report.submits,
        if resident { "resident" } else { "t3" }
    );
    Ok(())
}
