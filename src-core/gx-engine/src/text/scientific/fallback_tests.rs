use crate::text::{
    FontFaceRecord, FontManifest, FontRole, ScientificFamily, TextLimits, TextService,
};

struct FallbackCase {
    fallback: &'static str,
    default: &'static str,
    text: &'static str,
    metric_face: &'static str,
    metric_char: u32,
    size: f64,
    dpi: f64,
    width: f64,
    height: f64,
    depth: f64,
    glyphs: &'static [(u32, u16, f64, f64, f64)],
}
include!("../../../../../tests/fixtures/scientific-fallback-oracle/cases.rs");

#[test]
fn custom_missing_metric_glyph_matches_upstream_fallback() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
    let mut manifest = FontManifest::new()
        .with_face(FontFaceRecord {
            role: FontRole::Primary,
            family: "DejaVu Sans".into(),
            path: root.join("gx-t1-text/DejaVuSans.ttf"),
            sha256: "3fdf69cabf06049ea70a00b5919340e2ce1e6d02b0cc3c4b44fb6801bd1e0d22".into(),
            face_index: 0,
            weight: 400,
            license: "DejaVu".into(),
            covers_han: false,
        })
        .unwrap();
    for &(name, family, sha256) in FALLBACK_FONTS {
        manifest = manifest
            .with_face(FontFaceRecord {
                role: FontRole::Metrics,
                family: family.into(),
                path: root.join("scientific-fallback-oracle").join(name),
                sha256: sha256.into(),
                face_index: 0,
                weight: 400,
                license: "Matplotlib distributed fonts".into(),
                covers_han: false,
            })
            .unwrap();
    }
    let mut service = TextService::new(&manifest, TextLimits::default()).unwrap();
    for (index, case) in FALLBACK_CASES.iter().enumerate() {
        let resolved = FALLBACK_FONTS
            .iter()
            .position(|f| f.0 == case.metric_face)
            .unwrap()
            + 1;
        let actual = service
            .layout_scientific_candidates(
                case.text,
                super::tests::style(case.size, case.dpi),
                ScientificFamily::Custom,
                &[
                    (1, 'm'),
                    (resolved, char::from_u32(case.metric_char).unwrap()),
                ],
            )
            .unwrap();
        assert_eq!(
            (actual.width, actual.height, actual.depth),
            (case.width, case.height, case.depth),
            "case {index} {} {}",
            case.fallback,
            case.default
        );
        assert_eq!(actual.glyphs.len(), case.glyphs.len());
        for (g, e) in actual.glyphs.iter().zip(case.glyphs) {
            assert_eq!((g.character as u32, g.glyph_id), (e.0, e.1));
            for (v, w) in [(g.font_size_pt, e.2), (g.x, e.3), (g.y, e.4)] {
                assert!(
                    (v - w).abs() <= 2e-12,
                    "case {index} {} {} {:?} {:?}",
                    case.fallback,
                    case.default,
                    g,
                    e
                );
            }
        }
    }
}
