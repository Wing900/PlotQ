use super::*;
struct Case {
    text: &'static str,
    angle: f64,
    ha: &'static str,
    va: &'static str,
    malign: &'static str,
    mode: &'static str,
    spacing: Option<f64>,
    font: [f64; 3],
    lines: &'static [[f64; 3]],
    bbox: [f64; 4],
    output: &'static [[f64; 5]],
    corner: [f64; 2],
    size: [f64; 2],
}
include!("../../../../../tests/fixtures/plain-text-layout-oracle/cases.rs");
fn ha(v: &str) -> HorizontalAlignment {
    match v {
        "left" => HorizontalAlignment::Left,
        "right" => HorizontalAlignment::Right,
        _ => HorizontalAlignment::Center,
    }
}
#[test]
fn multiline_quarter_turn_boxes_match_official_text_layout() {
    for (index, c) in CASES.iter().enumerate() {
        let options = LineLayoutOptions {
            angle: c.angle,
            horizontal: ha(c.ha),
            multiline: ha(c.malign),
            vertical: match c.va {
                "top" => VerticalAlignment::Top,
                "bottom" => VerticalAlignment::Bottom,
                "baseline" => VerticalAlignment::Baseline,
                "center_baseline" => VerticalAlignment::CenterBaseline,
                _ => VerticalAlignment::Center,
            },
            rotation_mode: match c.mode {
                "anchor" => RotationMode::Anchor,
                "xtick" => RotationMode::XTick,
                "ytick" => RotationMode::YTick,
                _ => RotationMode::Default,
            },
            spacing: c.spacing.map_or(LineSpacing::Normal, LineSpacing::Multiple),
        };
        let font = FontHeight {
            ascent: c.font[0],
            descent: c.font[1],
            gap: c.font[2],
        };
        let measured: Vec<_> = c
            .lines
            .iter()
            .map(|m| LineMeasurement {
                width: m[0],
                height: m[1],
                descent: m[2],
            })
            .collect();
        let actual = compose_lines(&measured, font, options).unwrap();
        let close = |a: f64, b: f64| {
            assert!(
                (a - b).abs() <= 2e-12,
                "case {index} {:?} {a} != {b}",
                c.text
            )
        };
        for (&a, &b) in actual
            .bounds
            .iter()
            .zip(&c.bbox)
            .chain(actual.box_corner.iter().zip(&c.corner))
            .chain(actual.unrotated_size.iter().zip(&c.size))
        {
            close(a, b);
        }
        assert_eq!(actual.lines.len(), c.output.len());
        for (line, expected) in actual.lines.iter().zip(c.output) {
            for (a, b) in [
                line.width,
                line.ascent,
                line.descent,
                line.origin[0],
                line.origin[1],
            ]
            .into_iter()
            .zip(expected)
            {
                close(a, *b);
            }
        }
    }
}

#[test]
fn plain_layout_reuses_line_shapes_and_font_resource_metrics() {
    use crate::text::{
        FontFaceRecord, FontManifest, FontRole, TextLimits, TextService, TextStyle, TextWrap,
    };
    let manifest = FontManifest::new()
        .with_face(FontFaceRecord {
            role: FontRole::Primary,
            family: "DejaVu Sans".into(),
            path: std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/gx-t1-text/DejaVuSans.ttf"),
            sha256: "3fdf69cabf06049ea70a00b5919340e2ce1e6d02b0cc3c4b44fb6801bd1e0d22".into(),
            face_index: 0,
            weight: 400,
            license: "DejaVu".into(),
            covers_han: false,
        })
        .unwrap();
    let mut service = TextService::new(&manifest, TextLimits::default()).unwrap();
    let style = TextStyle {
        font_size_pt: 10.1,
        dpi: 123.4,
        weight: 400,
        italic: false,
        wrap: TextWrap::None,
    };
    let options = LineLayoutOptions {
        angle: 90.,
        horizontal: HorizontalAlignment::Right,
        vertical: VerticalAlignment::Baseline,
        multiline: HorizontalAlignment::Center,
        rotation_mode: RotationMode::Anchor,
        spacing: LineSpacing::Normal,
    };
    let first = service
        .layout_plain("Wide\n\ng\nWide", style, options)
        .unwrap();
    let calls = service.shaping_calls();
    let second = service
        .layout_plain("Wide\n\ng\nWide", style, options)
        .unwrap();
    assert_eq!(service.shaping_calls(), calls);
    assert_eq!(first.geometry, second.geometry);
    for (a, b) in first.shapes.iter().zip(&second.shapes) {
        match (a, b) {
            (Some(a), Some(b)) => assert!(std::sync::Arc::ptr_eq(a, b)),
            (None, None) => {}
            _ => panic!("line product changed"),
        }
    }
    assert!(std::sync::Arc::ptr_eq(
        first.shapes[0].as_ref().unwrap(),
        first.shapes[3].as_ref().unwrap()
    ));
    let font = service.font_height_metrics(style).unwrap();
    let scale = 1. / 2048. * 10.1 * 123.4 / 72.;
    assert_eq!(
        font,
        FontHeight {
            ascent: 1556. * scale,
            descent: 492. * scale,
            gap: 410. * scale
        }
    );
}
