use plotq_core::{
    model::{Line2D, LineData, LineId, LineStyle, Path2D, PathCommand, PathData, PathId},
    render::{
        CurveRenderRequest, LineAppearance, LineRenderRequest, LineView, OffscreenRenderer,
        RendererConfig,
        primitives::{
            stroke::{CurveLimits, CurveTolerance, LineCap, LineDash, LineJoin},
            text::{TextLabelId, resident::OverlayLabel},
        },
    },
    text::{FontFaceRecord, FontManifest, FontRole, TextLimits, TextService, TextStyle, TextWrap},
};
use serde_json::Value;
use std::{error::Error, path::PathBuf};
type Result<T> = std::result::Result<T, Box<dyn Error>>;
fn num(v: &Value) -> f64 {
    v.as_f64().unwrap()
}
fn color(v: &Value) -> [u8; 4] {
    let n = u32::from_str_radix(v.as_str().unwrap().trim_start_matches('#'), 16).unwrap();
    [(n >> 16) as u8, (n >> 8) as u8, n as u8, 255]
}
fn main() -> Result<()> {
    let root = PathBuf::from(std::env::args().nth(1).ok_or("output root required")?);
    let scene: Value = serde_json::from_slice(&std::fs::read(root.join("scene.json"))?)?;
    let font: Value = serde_json::from_slice(&std::fs::read(root.join("font.json"))?)?;
    let manifest = FontManifest::new().with_face(FontFaceRecord {
        role: FontRole::Primary,
        family: "DejaVu Sans".into(),
        path: root.join("font.ttf"),
        sha256: font["sha256"].as_str().unwrap().into(),
        face_index: 0,
        weight: 400,
        license: "DejaVu license in source plotq/assets".into(),
        covers_han: false,
    })?;
    for phase in 0..4 {
        let dx = phase as f64 * 0.25;
        let mut renderer = OffscreenRenderer::new(RendererConfig::new(1920, 1080, [255; 4]))?;
        std::fs::write(
            root.join(format!("gx-phase{phase}-adapter.txt")),
            format!("{:?}", renderer.info()),
        )?;
        let view = LineView::from_ranges([0., 1920.], [1080., 0.], [1920., 1080.], 72.)?;
        let mut lines = Vec::new();
        let mut paths = Vec::new();
        let mut dashes = Vec::new();
        for (i, p) in scene["paths"].as_array().unwrap().iter().enumerate() {
            let rgba = color(&p["color"]);
            let style = LineStyle {
                width_points: num(&p["width"]),
                color: rgba.map(|v| v as f32 / 255.),
                visible: true,
            };
            let commands = p["commands"].as_array().unwrap();
            let curved = commands
                .iter()
                .any(|c| matches!(c[0].as_str(), Some("C" | "Q")));
            if curved {
                let mut data = Vec::new();
                for c in commands {
                    data.push(match c[0].as_str().unwrap() {
                        "M" => PathCommand::MoveTo([num(&c[1]) + dx, num(&c[2])]),
                        "L" => PathCommand::LineTo([num(&c[1]) + dx, num(&c[2])]),
                        "Q" => PathCommand::QuadTo {
                            control: [num(&c[1]) + dx, num(&c[2])],
                            to: [num(&c[3]) + dx, num(&c[4])],
                        },
                        "C" => PathCommand::CubicTo {
                            control1: [num(&c[1]) + dx, num(&c[2])],
                            control2: [num(&c[3]) + dx, num(&c[4])],
                            to: [num(&c[5]) + dx, num(&c[6])],
                        },
                        _ => return Err("unsupported path command".into()),
                    });
                }
                paths.push(Path2D::new(
                    PathId::new(i as u64 + 1),
                    PathData::new(data)?,
                    style,
                )?);
            } else {
                let data = commands
                    .iter()
                    .map(|c| [num(&c[1]) + dx, num(&c[2])])
                    .collect();
                lines.push(Line2D::new(
                    LineId::new(i as u64 + 1),
                    LineData::from_points(data),
                    style,
                )?);
                let dash = if let Some(a) = p["dash"].as_array() {
                    Some(LineDash::new(
                        &a.iter().map(num).collect::<Vec<_>>(),
                        0.,
                        LineCap::Butt,
                        LineJoin::Miter,
                        4.,
                    )?)
                } else {
                    None
                };
                dashes.push(dash);
            }
        }
        let requests = lines
            .iter()
            .zip(dashes.iter())
            .map(|(line, dash)| LineRenderRequest {
                line,
                view,
                appearance: LineAppearance::default(),
                dash: *dash,
            })
            .collect::<Vec<_>>();
        let curves = paths
            .iter()
            .map(|path| CurveRenderRequest {
                path,
                view,
                appearance: LineAppearance::default(),
                tolerance: CurveTolerance::default(),
                limits: CurveLimits::default(),
                dash: None,
            })
            .collect::<Vec<_>>();
        renderer.draw_frame_with_paths(&requests, &curves)?;
        let mut service = TextService::new(&manifest, TextLimits::default())?;
        let mut labels = Vec::new();
        for (i, t) in scene["texts"].as_array().unwrap().iter().enumerate() {
            let shaped = service
                .measure(
                    t["text"].as_str().unwrap(),
                    TextStyle {
                        font_size_pt: num(&t["size"]),
                        dpi: 72.,
                        weight: 400,
                        italic: false,
                        wrap: TextWrap::None,
                    },
                )?
                .shaped;
            labels.push(OverlayLabel {
                id: TextLabelId::new(i as u32, 0),
                shaped,
                pen_x: num(&t["x"]) + dx,
                baseline_y: 1080. - num(&t["y"]),
                color: color(&t["color"]),
                clip: None,
                painter_rank: i as u32,
                turn: 0,
            });
        }
        renderer.init_resident_text(labels.len() as u32, 512, 2048, 256)?;
        renderer.prepare_resident_text(&mut service, &labels)?;
        let mut encoder = renderer
            .device()
            .create_command_encoder(&Default::default());
        let outcome = renderer.encode_resident_frame(&mut encoder);
        if !outcome.is_encoded() {
            return Err(format!("text upload refused: {outcome:?}").into());
        }
        renderer.submit(encoder)?;
        renderer.finish_resident_text();
        let image = renderer.readback()?;
        std::fs::write(root.join(format!("gx-phase{phase}.rgba")), image.rgba)?;
    }
    Ok(())
}
