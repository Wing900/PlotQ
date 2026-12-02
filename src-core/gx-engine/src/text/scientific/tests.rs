use super::{ScientificError, ScientificExpression, ScientificParameters};
use crate::text::{
    FontFaceRecord, FontManifest, FontRole, TextLimits, TextService, TextStyle, TextWrap,
};

struct ScientificCase {
    text: &'static str,
    size: f64,
    dpi: f64,
    width: f64,
    height: f64,
    depth: f64,
    glyphs: &'static [(u32, u16, f64, f64, f64)],
}
include!("../../../../../tests/fixtures/scientific-oracle/cases.rs");

pub(super) fn style(size: f64, dpi: f64) -> TextStyle {
    TextStyle {
        font_size_pt: size,
        dpi,
        weight: 400,
        italic: false,
        wrap: TextWrap::None,
    }
}
fn service() -> TextService {
    let manifest = FontManifest::new()
        .with_face(FontFaceRecord {
            role: FontRole::Primary,
            family: "DejaVu Sans".to_owned(),
            path: std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/gx-t1-text/DejaVuSans.ttf"),
            sha256: "3fdf69cabf06049ea70a00b5919340e2ce1e6d02b0cc3c4b44fb6801bd1e0d22".to_owned(),
            face_index: 0,
            weight: 400,
            license: "Bitstream Vera / DejaVu".to_owned(),
            covers_han: false,
        })
        .unwrap();
    TextService::new(&manifest, TextLimits::default()).unwrap()
}

#[test]
fn scientific_vector_layout_matches_official_mathtext() {
    let mut service = service();
    for (index, case) in SCIENTIFIC_CASES.iter().enumerate() {
        let actual = service
            .layout_scientific(
                case.text,
                style(case.size, case.dpi),
                ScientificParameters::default(),
            )
            .unwrap();
        assert_eq!(
            (actual.width, actual.height, actual.depth),
            (case.width, case.height, case.depth),
            "case {index} {} {}pt {}dpi",
            case.text,
            case.size,
            case.dpi
        );
        assert_eq!(actual.glyphs.len(), case.glyphs.len(), "case {index}");
        for (g, e) in actual.glyphs.iter().zip(case.glyphs) {
            assert_eq!((g.character as u32, g.glyph_id), (e.0, e.1), "case {index}");
            for (value, expected) in [(g.font_size_pt, e.2), (g.x, e.3), (g.y, e.4)] {
                assert!(
                    (value - expected).abs() <= 2e-12,
                    "case {index} {} {}pt {}dpi glyph {} actual {:?} expected {e:?}",
                    case.text,
                    case.size,
                    case.dpi,
                    g.character,
                    g
                );
            }
        }
    }
    assert_eq!(
        service.shaping_calls(),
        0,
        "scientific layout must not use a general shaping fallback"
    );
}

#[test]
fn numeric_font_metrics_match_unhinted_freetype() {
    let data = include_bytes!("../../../../../tests/fixtures/gx-t1-text/DejaVuSans.ttf");
    for &(ch, size, dpi, glyph, advance, height, depth) in METRIC_CASES {
        let face = super::metrics::NumericFace::new(data, 0, style(size, dpi)).unwrap();
        let actual = face.glyph(char::from_u32(ch).unwrap()).unwrap();
        assert_eq!(
            (actual.glyph, actual.advance, actual.height, actual.depth),
            (glyph, advance, height, depth),
            "U+{ch:04x} {size}pt {dpi}dpi"
        );
    }
}

#[test]
fn grammar_refuses_general_math_without_fallback() {
    for text in [
        "10",
        r"$10$",
        r"$\mathdefault{}$",
        r"$\mathdefault{1e3}$",
        r"$\mathdefault{a}$",
        r"$\mathdefault{10_{2}}$",
        r"$\mathdefault{10^{}}$",
        r"$\mathdefault{1\times-10}$",
        r"$\mathdefault{1\times10\times2}$",
        r"$\mathdefault{10^{2}^{3}}$",
        r"$\mathdefault{\frac{1}{2}}$",
    ] {
        assert_eq!(
            ScientificExpression::parse(text),
            Err(ScientificError::UnsupportedSyntax),
            "{text}"
        );
    }
    let mut service = service();
    let mut invalid = style(10., 100.);
    invalid.italic = true;
    assert_eq!(
        service.layout_scientific(
            r"$\mathdefault{10^{2}}$",
            invalid,
            ScientificParameters::default()
        ),
        Err(ScientificError::UnsupportedFont)
    );
    assert_eq!(service.shaping_calls(), 0);
}
