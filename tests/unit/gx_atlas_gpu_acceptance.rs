//! GPU acceptance for growth, retained glyphs, and a bounded failure/recovery.

use super::*;
use matplotlib_gx_core::render::primitives::text::resident::{AtlasError, OverlayError};

const W: usize = 1200;
const H: usize = 280;

fn target(max: u32) -> OffscreenRenderer {
    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: W as u32,
        height: H as u32,
        background_srgb8: [255; 4],
        antialiasing: Antialiasing::None,
        ..RendererConfig::default()
    })
    .expect("GPU target");
    renderer.init_resident_text(16, 32, max, 16).expect("atlas");
    renderer
}

fn snap(
    renderer: &mut OffscreenRenderer,
    service: &mut TextService,
    labels: &[OverlayLabel],
    name: &str,
) -> Vec<u8> {
    renderer
        .draw_frame_with_resident_text(&[], labels, service)
        .expect(name);
    let overlay = renderer.resident_text().expect("overlay");
    assert!(overlay.device_state_valid(), "{name}: upload must publish");
    println!("atlas {name}: {:?}", overlay.stats());
    let rgba = renderer.readback().expect("readback").rgba;
    if let Some(dir) = std::env::var_os("GX_TEXT_ACCEPTANCE_OUT") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).expect("evidence directory");
        let mut ppm = format!("P6\n{W} {H}\n255\n").into_bytes();
        ppm.extend(rgba.chunks_exact(4).flat_map(|p| p[..3].iter().copied()));
        std::fs::write(dir.join(format!("atlas-{name}.ppm")), ppm).expect("evidence image");
    }
    rgba
}

#[test]
fn mixed_real_glyphs_survive_growth_reuse_and_capacity_failure() {
    if !gpu_enabled() {
        eprintln!("gx-gpu-tests=off: Atlas pixel acceptance not run");
        return;
    }
    let mut service = service();
    let mut make = |id, text: &str, px: f64| {
        let mut l = label(&mut service, id, 0, text, 12.0, [0, 0, 0, 255]);
        l.shaped = service
            .measure(
                text,
                TextStyle {
                    font_size_pt: px * 72.0 / 100.0,
                    ..style()
                },
            )
            .expect("measure at target size")
            .shaped;
        l.baseline_y = if id == 0 {
            254.0
        } else if id == 1 {
            205.0
        } else {
            100.0
        };
        assert_eq!(l.shaped.glyph_count(), text.chars().count(), "{text}");
        assert!(
            l.shaped
                .glyphs
                .iter()
                .all(|g| g.glyph_id != 0 && g.ink.is_some()),
            "{text}: missing glyph"
        );
        if id >= 2 {
            assert!(l.shaped.used_fallback, "{text}: Han font must be used");
        }
        l
    };
    let keep = make(0, "Atlas", 12.0);
    let digits = make(1, "0123456789", 24.0);
    let han = make(2, "数学可视化窗口", 48.0);
    let large = make(2, "坐标函数曲线图像", 96.0);
    let alone = std::slice::from_ref(&keep);
    let mixed = [keep.clone(), digits.clone(), han];
    let big = [keep.clone(), digits, large];
    let mut renderer = target(1024);
    let before = snap(&mut renderer, &mut service, alone, "before");
    let initial_edge = renderer.resident_text().unwrap().atlas_size();
    assert!(before[..45 * W * 4].chunks_exact(4).any(|p| p[0] < 255));
    let mid = snap(&mut renderer, &mut service, &mixed, "mixed");
    let grown = snap(&mut renderer, &mut service, &big, "grown");
    let steady = renderer.resident_text().unwrap().stats();
    assert!(
        steady.atlas_size > initial_edge,
        "positive control: atlas must grow"
    );
    let preserved = 45 * W * 4;
    assert_eq!(
        &mid[..preserved],
        &before[..preserved],
        "first label during growth"
    );
    assert_eq!(
        &grown[..preserved],
        &before[..preserved],
        "first label after growth"
    );
    assert_ne!(
        &mid[preserved..],
        &grown[preserved..],
        "new Han content must change the image"
    );
    // Compare against a fresh atlas that has never seen the earlier labels.
    let mut fresh = target(1024);
    fresh.init_resident_text(16, 1024, 1024, 16).unwrap();
    assert_eq!(grown, snap(&mut fresh, &mut service, &big, "fresh"));
    for step in 0..12 {
        let (labels, image) = match step % 3 {
            0 => (alone, &before),
            1 => (mixed.as_slice(), &mid),
            _ => (big.as_slice(), &grown),
        };
        assert_eq!(
            &snap(
                &mut renderer,
                &mut service,
                labels,
                &format!("reuse-{step:02}")
            ),
            image
        );
        let stats = renderer.resident_text().unwrap().stats();
        assert_eq!(
            stats.mask_uploads, steady.mask_uploads,
            "warm glyphs must stay resident"
        );
        assert_eq!(stats.atlas_size, steady.atlas_size);
        assert_eq!(stats.atlas_resident_bytes, steady.atlas_resident_bytes);
        assert!(stats.atlas_resident_bytes <= stats.atlas_budget);
    }

    let mut bounded = target(64);
    assert_eq!(
        snap(&mut bounded, &mut service, alone, "bounded-before"),
        before
    );
    let error = bounded
        .prepare_resident_text(&mut service, &big)
        .expect_err("96 px Han exceeds a 64 px atlas");
    println!("atlas bounded rejection: {error:?}");
    assert!(matches!(
        error,
        OverlayError::Atlas(AtlasError::GlyphTooLarge { .. } | AtlasError::AllPinned { .. })
    ));
    assert!(!bounded.resident_text().unwrap().has_open_frame());
    assert_eq!(
        snap(&mut bounded, &mut service, alone, "bounded-recovered"),
        before
    );
    assert!(bounded.resident_text().unwrap().atlas_size() <= 64);
}
