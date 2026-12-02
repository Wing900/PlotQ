use crate::text::{FontFaceRecord, FontManifest, FontRole, TextLimits, TextService};
struct NumericCase {
    text: &'static str,
    family: &'static str,
    size: f64,
    dpi: f64,
    dimensions: [f64; 3],
    glyphs: &'static [(u32, u16, f64, f64, f64)],
    rules: &'static [[f64; 4]],
}
include!("../../../../../tests/fixtures/scientific-extended-oracle/numeric.rs");

#[test]
fn extended_numeric_vectors_match_all_official_families() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
    let mut manifest = FontManifest::new();
    for (role, family, path, sha) in [
        (
            FontRole::Primary,
            "DejaVu Sans",
            "gx-t1-text/DejaVuSans.ttf",
            "3fdf69cabf06049ea70a00b5919340e2ce1e6d02b0cc3c4b44fb6801bd1e0d22",
        ),
        (
            FontRole::Metrics,
            "DejaVu Sans",
            "scientific-family-oracle/DejaVuSans-Oblique.ttf",
            "ccdf74b350f11fd3dd5774de50e5e6346a1a5da1f5b7d5fb83590665e97a5213",
        ),
        (
            FontRole::Metrics,
            "DejaVu Serif",
            "scientific-family-oracle/DejaVuSerif-Italic.ttf",
            "3e7994fbc54fa10ce3352a42d548fadd7d9cadb69cb1109bc9d960f6dac57f04",
        ),
    ] {
        manifest = manifest
            .with_face(FontFaceRecord {
                role,
                family: family.into(),
                path: root.join(path),
                sha256: sha.into(),
                face_index: 0,
                weight: 400,
                license: "Bitstream Vera / DejaVu".into(),
                covers_han: false,
            })
            .unwrap();
    }
    let mut service = TextService::new(&manifest, TextLimits::default()).unwrap();
    for (index, case) in NUMERIC_CASES.iter().enumerate() {
        let quad = match case.family {
            "dejavusans" | "custom" => Some(1),
            "dejavuserif" => Some(2),
            _ => None,
        };
        let output = service
            .layout_scientific_family(
                case.text,
                super::tests::style(case.size, case.dpi),
                case.family.parse().unwrap(),
                quad,
            )
            .unwrap_or_else(|error| panic!("case {index}: {} {error}", case.text));
        assert_eq!(
            [output.width, output.height, output.depth],
            case.dimensions,
            "case {index} {}",
            case.text
        );
        assert_eq!(output.glyphs.len(), case.glyphs.len(), "case {index}");
        for (actual, expected) in output.glyphs.iter().zip(case.glyphs) {
            assert_eq!(
                (actual.character as u32, actual.glyph_id),
                (expected.0, expected.1),
                "case {index}"
            );
            for (a, b) in [
                (actual.font_size_pt, expected.2),
                (actual.x, expected.3),
                (actual.y, expected.4),
            ] {
                assert!((a - b).abs() < 2e-12, "case {index}: {a} != {b}");
            }
        }
        assert_eq!(output.rules.len(), case.rules.len(), "case {index}");
        for (actual, expected) in output.rules.iter().zip(case.rules) {
            for (a, b) in actual.iter().zip(expected) {
                assert!((a - b).abs() < 2e-12, "case {index}: {a} != {b}");
            }
        }
    }
}
