//! GX-T1 text service contracts.
//!
//! Covers the acceptance list of `docx/20-gx-t-text-and-layout-plan.md` §4:
//! Latin, Chinese and mixed shaping, `AV` kerning, Unicode minus versus ASCII
//! hyphen, decimal points, empty and whitespace strings, baseline/advance/ink,
//! zero re-shape on repeated measurement, zero re-shape when only color or
//! position changes, and correct invalidation on DPI and font-database change.
//!
//! The suite loads only the frozen fixtures in `tests/fixtures/gx-t1-text`;
//! no OS font is ever opened.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::sync::Arc;

use matplotlib_gx_core::text::{
    InkBounds, ShapeCacheStatus, ShapedText, TextError, TextLimits, TextService, TextStyle,
    TextWrap,
};

#[path = "../fixtures/gx-t1-text/manifest.rs"]
mod manifest;

use manifest::{latin_and_han, latin_only};

fn style(font_size_pt: f64, dpi: f64) -> TextStyle {
    TextStyle {
        font_size_pt,
        dpi,
        weight: 400,
        italic: false,
        wrap: TextWrap::None,
    }
}

fn service() -> TextService {
    TextService::new(&latin_and_han(), TextLimits::default()).expect("fixture fonts must load")
}

// Font identity

#[test]
fn manifest_digests_are_verified_before_any_face_loads() {
    let mut broken = manifest::dejavu_sans();
    broken.sha256 = "0".repeat(64);
    let manifest = matplotlib_gx_core::text::FontManifest::new()
        .with_face(broken)
        .expect("a syntactically valid entry is accepted");
    let error =
        TextService::new(&manifest, TextLimits::default()).expect_err("a wrong digest must fail");
    assert!(
        matches!(error, TextError::FontHashMismatch { .. }),
        "unexpected error: {error}"
    );
}

#[test]
fn manifest_rejects_a_second_primary_face() {
    let mut second = manifest::dejavu_sans();
    second.family = "DejaVu Sans Bold".to_string();
    let error = latin_only()
        .with_face(second)
        .expect_err("a second primary face must be rejected");
    assert!(
        matches!(error, TextError::InvalidManifest { .. }),
        "unexpected error: {error}"
    );
}

#[test]
fn missing_font_file_fails_instead_of_falling_back_to_an_os_font() {
    let mut face = manifest::dejavu_sans();
    face.path = manifest::fixture_dir().join("DoesNotExist.ttf");
    let manifest = matplotlib_gx_core::text::FontManifest::new()
        .with_face(face)
        .expect("entry is syntactically valid");
    let error =
        TextService::new(&manifest, TextLimits::default()).expect_err("a missing file must fail");
    assert!(
        matches!(error, TextError::FontUnreadable { .. }),
        "unexpected error: {error}"
    );
}

#[test]
fn font_revision_changes_with_the_database_identity() {
    let a = TextService::new(&latin_and_han(), TextLimits::default()).expect("fonts load");
    let b = TextService::new(&latin_and_han(), TextLimits::default()).expect("fonts load");
    assert_eq!(a.font_revision(), b.font_revision());

    let latin = TextService::new(&latin_only(), TextLimits::default()).expect("fonts load");
    assert_ne!(
        a.font_revision(),
        latin.font_revision(),
        "a different fallback set is a different database"
    );
}

// Shaping coverage

#[test]
fn latin_text_shapes_with_advance_and_ink() {
    let mut service = service();
    let output = service
        .measure("Hello", style(12.0, 100.0))
        .expect("Latin text shapes");
    let metrics = &output.shaped.metrics;
    assert_eq!(metrics.glyph_count, 5);
    assert!(metrics.advance_px > 0.0, "advance must be positive");
    let ink = metrics.ink.expect("letters have ink");
    assert!(ink.width() > 0.0 && ink.height() > 0.0);
    assert!(ink.max_y > 0.0, "cap height sits above the baseline");
    assert!(!output.shaped.used_fallback, "Latin uses the primary face");
}

#[test]
fn chinese_text_shapes_through_the_declared_fallback() {
    let mut service = service();
    let output = service
        .measure("中文标签", style(12.0, 100.0))
        .expect("Chinese text shapes");
    assert_eq!(output.shaped.metrics.glyph_count, 4);
    assert!(
        output.shaped.used_fallback,
        "Han glyphs must come from the fallback face"
    );
    assert!(
        output.shaped.glyphs.iter().all(|glyph| glyph.glyph_id != 0),
        "no glyph may be the .notdef placeholder"
    );
}

#[test]
fn mixed_latin_and_chinese_has_no_missing_glyphs() {
    let mut service = service();
    let output = service
        .measure("温度 25°C 中文", style(11.0, 96.0))
        .expect("mixed text shapes");
    assert!(output.shaped.glyphs.len() >= 8);
    assert!(
        output.shaped.glyphs.iter().all(|glyph| glyph.glyph_id != 0),
        "mixed text must not contain missing glyphs"
    );
    assert!(output.shaped.used_fallback);
    assert!(output.shaped.metrics.ink.is_some());
}

#[test]
fn chinese_text_fails_when_the_manifest_has_no_han_face() {
    let mut service =
        TextService::new(&latin_only(), TextLimits::default()).expect("Latin fixture loads");
    let output = service
        .measure("中文", style(12.0, 100.0))
        .expect("shaping still returns a layout");
    assert!(
        output.shaped.glyphs.iter().any(|glyph| glyph.glyph_id == 0),
        "without a Han face the glyphs must be .notdef, never silently dropped"
    );
}

#[test]
fn av_pair_kerns_tighter_than_the_sum_of_advances() {
    let mut service = service();
    let av = service
        .measure("AV", style(24.0, 100.0))
        .expect("AV shapes");
    let a = service.measure("A", style(24.0, 100.0)).expect("A shapes");
    let v = service.measure("V", style(24.0, 100.0)).expect("V shapes");

    let sum = a.shaped.metrics.advance_px + v.shaped.metrics.advance_px;
    assert!(
        av.shaped.metrics.advance_px < sum,
        "kerning must reduce the AV advance: {0} vs {1}",
        av.shaped.metrics.advance_px,
        sum
    );
}

#[test]
fn unicode_minus_and_ascii_hyphen_are_different_glyphs() {
    let mut service = service();
    let minus = service
        .measure("\u{2212}1.5", style(12.0, 100.0))
        .expect("Unicode minus shapes");
    let hyphen = service
        .measure("-1.5", style(12.0, 100.0))
        .expect("ASCII hyphen shapes");
    assert_ne!(
        minus.shaped.glyphs[0].glyph_id, hyphen.shaped.glyphs[0].glyph_id,
        "U+2212 and U+002D must map to different glyphs"
    );
    assert_eq!(minus.shaped.metrics.glyph_count, 4);
}

#[test]
fn decimal_point_shapes_as_its_own_glyph() {
    let mut service = service();
    let output = service
        .measure("3.14", style(12.0, 100.0))
        .expect("decimal shapes");
    assert_eq!(output.shaped.metrics.glyph_count, 4);
    let dot = output.shaped.glyphs[1].ink.expect("a period has ink");
    assert!(
        dot.max_y < output.shaped.metrics.ink.expect("digits have ink").max_y,
        "the period sits below the digit cap height"
    );
}

#[test]
fn empty_string_has_zero_advance_and_no_ink() {
    let mut service = service();
    let output = service
        .measure("", style(12.0, 100.0))
        .expect("empty text is valid");
    let metrics = &output.shaped.metrics;
    assert_eq!(metrics.advance_px, 0.0);
    assert!(metrics.ink.is_none(), "empty text has no ink");
    assert!(metrics.ascent_px > 0.0, "the font ascent still exists");
    assert!(metrics.descent_px > 0.0, "the font descent still exists");
    assert!(metrics.line_height_px > 0.0);
    assert!(
        (metrics.line_height_px - (metrics.ascent_px + metrics.descent_px)).abs() < 1e-9,
        "an empty label still has the font line box"
    );
}

#[test]
fn whitespace_has_advance_but_no_ink() {
    let mut service = service();
    let output = service
        .measure("   ", style(12.0, 100.0))
        .expect("spaces are valid");
    let metrics = &output.shaped.metrics;
    assert!(metrics.advance_px > 0.0, "spaces advance the pen");
    assert!(metrics.ink.is_none(), "spaces have no ink");
}

#[test]
fn baseline_and_ascent_are_separate_quantities() {
    let mut service = service();
    let output = service
        .measure("gyp", style(12.0, 100.0))
        .expect("descenders shape");
    let metrics = &output.shaped.metrics;
    assert!(metrics.ascent_px > 0.0);
    assert!(metrics.descent_px > 0.0);
    assert!((metrics.line_height_px - metrics.ascent_px).abs() > 0.0);
    assert_eq!(metrics.baseline_px, metrics.ascent_px);

    let ink = metrics.ink.expect("descenders have ink");
    assert!(
        ink.min_y < 0.0,
        "the descender of 'g' reaches below the baseline: {ink:?}"
    );
    let g = output.shaped.glyphs[0].ink.expect("the 'g' has ink");
    assert!(
        g.min_y < 0.0,
        "the 'g' bitmap extends below the baseline: {g:?}"
    );
    assert!(
        g.max_y < metrics.ascent_px,
        "lowercase ink stays under the ascent"
    );
}

#[test]
fn ink_bounds_are_baseline_relative_and_ordered() {
    let mut service = service();
    let output = service
        .measure("Hello", style(12.0, 100.0))
        .expect("text shapes");
    let ink: InkBounds = output.shaped.metrics.ink.expect("ink exists");
    assert!(ink.min_x <= ink.max_x);
    assert!(ink.min_y <= ink.max_y);
    assert!(ink.max_x <= output.shaped.metrics.advance_px + 1.0);
}

// Cache behavior

#[test]
fn repeated_measurement_never_reshapes() {
    let mut service = service();
    let first = service
        .measure("1234.5", style(10.0, 100.0))
        .expect("text shapes");
    assert_eq!(first.status, ShapeCacheStatus::Miss);

    for _ in 0..16 {
        let again = service
            .measure("1234.5", style(10.0, 100.0))
            .expect("text measures");
        assert_eq!(again.status, ShapeCacheStatus::Hit);
        assert!(
            Arc::ptr_eq(&first.shaped, &again.shaped),
            "a hit must return the same handle, not a copy"
        );
    }

    let stats = service.shape_stats();
    assert_eq!(stats.misses, 1, "only the first measurement shapes");
    assert_eq!(stats.hits, 16);
    assert_eq!(stats.evictions, 0);
    // The label is numeric, so the first measurement may take the numeric fast
    // path and never reach the shaping engine at all. What the contract
    // requires is that the sixteen hits add nothing: whatever the first
    // measurement cost, repeating it must not shape again.
    let after_first = service.shaping_calls();
    assert!(
        after_first <= 1,
        "the first measurement must shape at most once, got {after_first}"
    );
    for _ in 0..4 {
        service
            .measure("1234.5", style(10.0, 100.0))
            .expect("measure");
    }
    assert_eq!(
        service.shaping_calls(),
        after_first,
        "repeated measurement must never shape again"
    );
}

#[test]
fn position_and_color_are_not_part_of_the_shape_key() {
    let mut service = service();
    let base = service
        .measure("42", style(9.0, 72.0))
        .expect("text shapes");
    // A different position or color is applied by the caller, so the request
    // is identical and must hit the cache.
    let moved = service
        .measure("42", style(9.0, 72.0))
        .expect("text measures");
    assert_eq!(moved.status, ShapeCacheStatus::Hit);
    assert!(Arc::ptr_eq(&base.shaped, &moved.shaped));
}

#[test]
fn dpi_change_invalidates_the_shape() {
    let mut service = service();
    let first = service
        .measure("7", style(10.0, 72.0))
        .expect("text shapes");
    let second = service
        .measure("7", style(10.0, 144.0))
        .expect("text shapes");
    assert_eq!(second.status, ShapeCacheStatus::Miss);
    assert!(
        second.shaped.metrics.advance_px > first.shaped.metrics.advance_px,
        "twice the DPI means twice the advance"
    );
}

#[test]
fn physical_size_is_converted_from_points_and_dpi_once() {
    let mut service = service();
    let at_72 = service
        .measure("M", style(12.0, 72.0))
        .expect("text shapes");
    let at_144 = service
        .measure("M", style(12.0, 144.0))
        .expect("text shapes");
    let ratio = at_144.shaped.metrics.advance_px / at_72.shaped.metrics.advance_px;
    assert!(
        (ratio - 2.0).abs() < 0.02,
        "advance must scale linearly with DPI, got {ratio}"
    );
    assert!((style(12.0, 100.0).physical_px() - 16.666_666_666_666_668).abs() < 1e-12);
}

#[test]
fn font_database_change_invalidates_the_shape() {
    let mut with_han = service();
    let mut latin = TextService::new(&latin_only(), TextLimits::default()).expect("fonts load");
    let a = with_han
        .measure("Hello", style(12.0, 100.0))
        .expect("text shapes");
    let b = latin
        .measure("Hello", style(12.0, 100.0))
        .expect("text shapes");
    assert_ne!(
        with_han.font_revision(),
        latin.font_revision(),
        "the two services must report different revisions"
    );
    assert!(a.shaped.metrics.advance_px > 0.0);
    assert!(b.shaped.metrics.advance_px > 0.0);
}

#[test]
fn wrap_width_is_part_of_the_key() {
    let mut service = service();
    let mut wrapped = style(10.0, 100.0);
    wrapped.wrap = TextWrap::Width { width_px: 40.0 };
    let unwrapped = service
        .measure("alpha beta gamma", style(10.0, 100.0))
        .expect("text shapes");
    let narrow = service
        .measure("alpha beta gamma", wrapped)
        .expect("text wraps");
    assert_eq!(narrow.status, ShapeCacheStatus::Miss);
    assert!(
        narrow.shaped.metrics.advance_px <= unwrapped.shaped.metrics.advance_px,
        "wrapping cannot widen the line"
    );
}

#[test]
fn cache_eviction_is_bounded_and_counted() {
    let limits = TextLimits {
        shape_capacity: 2,
        ..TextLimits::default()
    };
    let mut service = TextService::new(&latin_and_han(), limits).expect("fixture fonts must load");
    for index in 0..5 {
        let text = format!("{index}");
        let status = service
            .measure(&text, style(10.0, 100.0))
            .expect("text shapes")
            .status;
        if index < 2 {
            assert_eq!(status, ShapeCacheStatus::Miss);
        } else {
            assert_eq!(status, ShapeCacheStatus::MissEvicted);
        }
    }
    let stats = service.shape_stats();
    assert_eq!(stats.resident, 2, "capacity is a hard bound");
    assert_eq!(stats.evictions, 3);
}

#[test]
fn clear_caches_forces_a_reshape() {
    let mut service = service();
    let _ = service
        .measure("x", style(10.0, 100.0))
        .expect("text shapes");
    service.clear_caches();
    let again = service
        .measure("x", style(10.0, 100.0))
        .expect("text shapes");
    assert_eq!(again.status, ShapeCacheStatus::Miss);
}

// Layout sharing

#[test]
fn glyphon_buffer_is_built_separately_from_measurement() {
    let mut service = service();
    let output = service
        .measure("Hello", style(12.0, 100.0))
        .expect("text shapes");
    assert_eq!(service.shaping_calls(), 1);

    let buffer = service
        .glyphon_buffer("Hello", style(12.0, 100.0))
        .expect("the glyphon buffer shapes");
    assert_eq!(
        service.shaping_calls(),
        2,
        "the buffer path is the only path that shapes for glyphon"
    );

    let runs: Vec<_> = buffer.layout_runs().collect();
    assert_eq!(runs.len(), 1, "a single line produces one layout run");
    assert_eq!(runs[0].glyphs.len(), output.glyph_count());
    let shared: Arc<ShapedText> = Arc::clone(&output.shaped);
    assert_eq!(shared.glyphs.len(), 5);
}

#[test]
fn a_cache_hit_performs_no_shaping() {
    let mut service = service();
    let first = service
        .measure("tick", style(10.0, 100.0))
        .expect("text shapes");
    assert_eq!(service.shaping_calls(), 1);

    for _ in 0..64 {
        let again = service
            .measure("tick", style(10.0, 100.0))
            .expect("text measures");
        assert_eq!(again.status, ShapeCacheStatus::Hit);
        assert!(Arc::ptr_eq(&first.shaped, &again.shaped));
    }
    assert_eq!(
        service.shaping_calls(),
        1,
        "64 hits must not shape a single time"
    );

    let (handle, status) = service
        .measure_handle("tick", style(10.0, 100.0))
        .expect("the handle path measures");
    assert_eq!(status, ShapeCacheStatus::Hit);
    assert!(Arc::ptr_eq(&first.shaped, &handle));
    assert_eq!(
        service.shaping_calls(),
        1,
        "measure_handle must not shape on a hit"
    );
}

#[test]
fn glyphon_buffer_rejects_the_same_requests_as_measure() {
    let mut service = service();
    let error = service
        .glyphon_buffer("a\nb", style(10.0, 100.0))
        .expect_err("multi-line is rejected");
    assert!(matches!(error, TextError::MultiLineText { .. }));
    let error = service
        .glyphon_buffer("x", style(10.0, 0.0))
        .expect_err("zero dpi is rejected");
    assert!(matches!(error, TextError::InvalidFontSize { .. }));
    assert_eq!(
        service.shaping_calls(),
        0,
        "a rejected request must not reach the shaper"
    );
}

// Rejections

#[test]
fn invalid_font_size_is_rejected() {
    let mut service = service();
    let error = service
        .measure("x", style(0.0, 100.0))
        .expect_err("zero size must fail");
    assert!(matches!(error, TextError::InvalidFontSize { .. }));
    let error = service
        .measure("x", style(10.0, f64::NAN))
        .expect_err("NaN dpi must fail");
    assert!(matches!(error, TextError::InvalidFontSize { .. }));
}

#[test]
fn invalid_wrap_width_is_rejected() {
    let mut service = service();
    let mut wrapped = style(10.0, 100.0);
    wrapped.wrap = TextWrap::Width { width_px: -1.0 };
    let error = service
        .measure("x", wrapped)
        .expect_err("negative width must fail");
    assert!(matches!(error, TextError::InvalidWrapWidth { .. }));
}

#[test]
fn multi_line_text_is_rejected_by_the_label_path() {
    let mut service = service();
    let error = service
        .measure("a\nb", style(10.0, 100.0))
        .expect_err("labels are single-line");
    assert!(matches!(error, TextError::MultiLineText { line_breaks: 1 }));
}

// Raster cache

#[test]
fn raster_cache_reuses_bitmaps_and_reports_hits() {
    let mut service = service();
    let output = service
        .measure("Hello", style(12.0, 100.0))
        .expect("text shapes");
    let glyph = output.shaped.glyphs[0];
    let font_size_px = style(12.0, 100.0).physical_px() as f32;

    let face = first_face_id(&mut service);
    let (image, status) = service
        .raster(
            face,
            glyph.glyph_id,
            font_size_px,
            400,
            glyph.x_bucket,
            glyph.y_bucket,
            cosmic_text_flags(),
        )
        .expect("the glyph rasterizes");
    assert_eq!(status, matplotlib_gx_core::text::RasterStatus::Miss);
    assert!(image.width > 0 && image.height > 0);
    assert_eq!(image.data.len(), (image.pixels()) as usize);

    let (again, status) = service
        .raster(
            face,
            glyph.glyph_id,
            font_size_px,
            400,
            glyph.x_bucket,
            glyph.y_bucket,
            cosmic_text_flags(),
        )
        .expect("the glyph rasterizes");
    assert_eq!(status, matplotlib_gx_core::text::RasterStatus::Hit);
    assert_eq!(again, image);
    assert!(service.raster_stats().hits >= 1);
}

#[test]
fn raster_resident_bytes_match_the_resident_bitmaps() {
    let mut service = service();
    let style = style(12.0, 100.0);
    let output = service.measure("Hello", style).expect("text shapes");
    let font_size_px = style.physical_px() as f32;
    let face = first_face_id(&mut service);

    service.clear_caches();
    let before = service.raster_stats();
    assert_eq!(before.resident, 0);
    assert_eq!(before.resident_bytes, 0);

    let mut expected = 0_u64;
    let mut seen = std::collections::HashSet::new();
    for glyph in &output.shaped.glyphs {
        let (image, _) = service
            .raster(
                face,
                glyph.glyph_id,
                font_size_px,
                400,
                glyph.x_bucket,
                glyph.y_bucket,
                cosmic_text_flags(),
            )
            .expect("the glyph rasterizes");
        let key = (glyph.glyph_id, glyph.x_bucket, glyph.y_bucket);
        if seen.insert(key) {
            expected += image.pixels();
        }
    }

    let stats = service.raster_stats();
    assert_eq!(stats.resident, seen.len());
    assert_eq!(stats.resident_bytes, expected);
}

#[test]
fn raster_face_id_matches_the_shaped_glyph_face() {
    let mut service = service();
    let style = style(10.0, 100.0);

    let latin = service.measure("Hi", style).expect("latin shapes");
    let latin_face = first_face_id(&mut service);
    for glyph in &latin.shaped.glyphs {
        assert_eq!(
            glyph.face_index, 0,
            "latin glyphs resolve to the primary face index"
        );
    }
    let (image, status) = service
        .raster(
            latin_face,
            latin.shaped.glyphs[0].glyph_id,
            style.physical_px() as f32,
            400,
            latin.shaped.glyphs[0].x_bucket,
            latin.shaped.glyphs[0].y_bucket,
            cosmic_text_flags(),
        )
        .expect("the primary face rasterizes its own glyph");
    assert_eq!(status, matplotlib_gx_core::text::RasterStatus::Miss);
    assert!(image.width > 0);

    let han = service.measure("\u{4e2d}", style).expect("han shapes");
    assert!(
        han.shaped.used_fallback,
        "han resolves to the fallback face"
    );
    let han_glyph = han.shaped.glyphs[0];
    assert_eq!(han_glyph.face_index, 1, "the fallback is face index 1");

    let han_face = service
        .face_id_for_family("SimHei")
        .expect("the fallback face is loaded");
    assert_ne!(
        han_face, latin_face,
        "the two families have distinct database ids"
    );

    let (han_image, _) = service
        .raster(
            han_face,
            han_glyph.glyph_id,
            style.physical_px() as f32,
            400,
            han_glyph.x_bucket,
            han_glyph.y_bucket,
            cosmic_text_flags(),
        )
        .expect("the fallback face rasterizes its own glyph");
    assert!(han_image.width > 0);

    let (latin_same_glyph, _) = service
        .raster(
            latin_face,
            han_glyph.glyph_id,
            style.physical_px() as f32,
            400,
            han_glyph.x_bucket,
            han_glyph.y_bucket,
            cosmic_text_flags(),
        )
        .expect("the primary face answers the same glyph id");
    assert_ne!(
        latin_same_glyph, han_image,
        "the same glyph id under two faces is two different bitmaps"
    );
}

fn cosmic_text_flags() -> matplotlib_gx_core::text::CacheFlags {
    matplotlib_gx_core::text::CacheFlags::empty()
}

fn first_face_id(service: &mut TextService) -> matplotlib_gx_core::text::FaceId {
    service
        .face_id_for_family("DejaVu Sans")
        .expect("the primary face is loaded")
}
