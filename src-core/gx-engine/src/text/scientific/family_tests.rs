use super::ScientificFamily;
use crate::text::{FontFaceRecord, FontManifest, FontRole, TextLimits, TextService};

struct FamilyCase {
    family: &'static str,
    policy: &'static str,
    default: &'static str,
    metric_face: &'static str,
    text: &'static str,
    size: f64,
    dpi: f64,
    width: f64,
    height: f64,
    depth: f64,
    glyphs: &'static [(u32, u16, f64, f64, f64)],
}
include!("../../../../../tests/fixtures/scientific-family-oracle/cases.rs");

#[test]
fn builtin_families_match_independent_vector_oracle() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
    let mut manifest = FontManifest::new();
    for (role, family, path, sha256) in [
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
                sha256: sha256.into(),
                face_index: 0,
                weight: 400,
                license: "Bitstream Vera / DejaVu".into(),
                covers_han: false,
            })
            .unwrap();
    }
    assert_eq!(manifest.family_order().0, vec!["DejaVu Sans"]);
    let mut service = TextService::new(&manifest, TextLimits::default()).unwrap();
    for (index, case) in FAMILY_CASES.iter().enumerate() {
        let family: ScientificFamily = case.family.parse().unwrap();
        let quad = match case.metric_face {
            "DejaVuSans-Oblique.ttf" => Some(1),
            "DejaVuSerif-Italic.ttf" => Some(2),
            "" => None,
            other => panic!("undeclared metric face {other}"),
        };
        let actual = service
            .layout_scientific_family(
                case.text,
                super::tests::style(case.size, case.dpi),
                family,
                quad,
            )
            .unwrap();
        assert_eq!(
            (actual.width, actual.height, actual.depth),
            (case.width, case.height, case.depth),
            "case {index} {} {} {} {}",
            case.family,
            case.policy,
            case.default,
            case.text
        );
        assert_eq!(actual.glyphs.len(), case.glyphs.len());
        for (g, e) in actual.glyphs.iter().zip(case.glyphs) {
            assert_eq!((g.character as u32, g.glyph_id), (e.0, e.1));
            for (value, expected) in [(g.font_size_pt, e.2), (g.x, e.3), (g.y, e.4)] {
                assert!(
                    (value - expected).abs() <= 2e-12,
                    "case {index} {} {} {} {:?} expected {:?}",
                    case.family,
                    case.text,
                    case.default,
                    g,
                    e
                );
            }
        }
    }
    assert_eq!(service.shaping_calls(), 0);
}
