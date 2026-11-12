//! C04 coverage/composite contracts. Compilation requires `--features gpu`.
//!
//! These cases exercise the device-free protocol and the CPU reference models
//! only: coverage targets, sample-mask union, alpha resolution, clip agreement,
//! reuse and cost accounting. Shader execution, MSAA resolve on a real device
//! and image correctness require a separate explicit GPU run authorization;
//! nothing here proves that a rendered frame matches Agg.
//!
//! The scenes these cases describe are listed in `tmp/c04-alpha-fix/` and are
//! not wired into the renderer yet: `LineRenderer` still rejects transparency
//! with `LineError::UnsupportedTransparency`.

use matplotlib_gx_core::draw::clip::{
    ClipOutcome, ClipRect, ClipRequest, ClipTarget, ScissorAction, resolve_clip,
};
use matplotlib_gx_core::render::composite::{
    ArtistLayer, Background, BlendSpace, CompositePlan, CompositeStats, CompositeUniforms,
    GeometryKind, Paint, SkipReason, Srgba8, composite_parts_once, composite_parts_repeated,
    composite_sample, demultiply_encoded_row, linear_premultiplied_trap, union_coverage_masks,
    union_masks,
};
use matplotlib_gx_core::render::coverage::{
    AcquireOutcome, CoverageFormat, CoveragePassCounters, CoveragePassDesc, CoveragePool,
    CoverageTargetSpec,
};

const RED: Srgba8 = Srgba8 {
    r: 214,
    g: 39,
    b: 40,
    a: 255,
};
const BLUE: Srgba8 = Srgba8 {
    r: 31,
    g: 119,
    b: 180,
    a: 255,
};

fn target(width: u32, height: u32) -> Result<CoverageTargetSpec, Box<dyn std::error::Error>> {
    Ok(CoverageTargetSpec::new(
        width,
        height,
        4,
        CoverageFormat::R8Unorm,
    )?)
}

fn layer(slot: u32, color: Srgba8, alpha: Option<f32>) -> ArtistLayer {
    ArtistLayer {
        slot,
        paint: Paint::Color(color),
        alpha,
        geometry: GeometryKind::Line,
    }
}

fn clip_target(width: u32, height: u32) -> Result<ClipTarget, Box<dyn std::error::Error>> {
    Ok(ClipTarget::new(width, height)?)
}

fn src_over_sequence(
    colors: &[(Srgba8, f32)],
    alpha: f32,
) -> Result<Srgba8, Box<dyn std::error::Error>> {
    let mut pixel = Srgba8::WHITE;
    for (color, coverage) in colors {
        pixel = composite_sample(BlendSpace::DEFAULT, pixel, *color, alpha, *coverage);
    }
    Ok(pixel)
}

#[test]
fn explicit_alpha_overrides_color_alpha_and_none_inherits() -> Result<(), Box<dyn std::error::Error>>
{
    let translucent = Srgba8 {
        r: 214,
        g: 39,
        b: 40,
        a: 128,
    };
    // Matplotlib to_rgba(color, alpha) forces alpha when it is not None.
    assert!((layer(1, translucent, Some(0.5)).resolved_source_alpha() - 0.5).abs() < 1e-6);
    // None inherits the color alpha (128 / 255).
    assert!((layer(1, translucent, None).resolved_source_alpha() - 128.0 / 255.0).abs() < 1e-6);
    // "none" ignores the artist alpha entirely.
    let none = ArtistLayer {
        slot: 2,
        paint: Paint::None,
        alpha: Some(1.0),
        geometry: GeometryKind::Curve,
    };
    assert_eq!(none.resolved_source_alpha(), 0.0);
    assert!(!none.is_visible());
    Ok(())
}

#[test]
fn source_alpha_is_resolved_before_coverage_is_applied() -> Result<(), Box<dyn std::error::Error>> {
    // Explicit 0.5 on a color whose alpha is 0.5 must resolve to 0.5, not 0.25.
    let translucent = Srgba8 {
        r: 214,
        g: 39,
        b: 40,
        a: 128,
    };
    let resolved = layer(1, translucent, Some(0.5));
    let once = composite_sample(
        BlendSpace::DEFAULT,
        Srgba8::WHITE,
        resolved.source_color().unwrap_or(Srgba8::BLACK),
        resolved.resolved_source_alpha(),
        1.0,
    );
    let expected = composite_sample(BlendSpace::DEFAULT, Srgba8::WHITE, translucent, 0.5, 1.0);
    assert_eq!(once, expected);
    // A double multiply would have used 0.25 and kept the pixel much lighter.
    let double_multiplied =
        composite_sample(BlendSpace::DEFAULT, Srgba8::WHITE, translucent, 0.25, 1.0);
    assert!(double_multiplied.g > once.g);
    Ok(())
}

#[test]
fn body_join_and_cap_overlap_apply_alpha_once() -> Result<(), Box<dyn std::error::Error>> {
    // Three primitives fully cover one pixel: the union is full coverage, so
    // the result equals a single full-coverage blend.
    let masks = [0b1111_u8, 0b1111, 0b1111];
    let once = composite_parts_once(BlendSpace::DEFAULT, Srgba8::WHITE, RED, 0.5, &masks, 4);
    let single = composite_sample(BlendSpace::DEFAULT, Srgba8::WHITE, RED, 0.5, 1.0);
    assert_eq!(once, single);
    // Exact Agg-path bytes for 50 percent red over white.
    assert_eq!(
        once,
        Srgba8 {
            r: 234,
            g: 146,
            b: 147,
            a: 255,
        }
    );
    Ok(())
}

#[test]
fn repeated_blending_is_detectably_darker() -> Result<(), Box<dyn std::error::Error>> {
    let masks = [0b1111_u8, 0b1111, 0b1111];
    let once = composite_parts_once(BlendSpace::DEFAULT, Srgba8::WHITE, RED, 0.5, &masks, 4);
    let repeated =
        composite_parts_repeated(BlendSpace::DEFAULT, Srgba8::WHITE, RED, 0.5, &masks, 4);
    assert!(
        once.g > repeated.g + 40,
        "once={once:?} repeated={repeated:?}"
    );
    assert!(
        once.r > repeated.r + 10,
        "once={once:?} repeated={repeated:?}"
    );
    assert_eq!(repeated.a, 255);
    Ok(())
}

#[test]
fn complementary_masks_union_to_one() {
    let masks = [0b0011_u8, 0b1100];
    assert_eq!(union_masks(&masks), 0b1111);
    assert_eq!(union_coverage_masks(&masks, 4), 1.0);
    // The scalar maximum the first draft used reports 0.5 for the same input.
    let scalar_max = masks
        .iter()
        .map(|mask| mask.count_ones() as f32 / 4.0)
        .fold(0.0_f32, f32::max);
    assert_eq!(scalar_max, 0.5);
}

#[test]
fn identical_masks_do_not_double_coverage_and_partial_overlap_ors() {
    assert_eq!(union_coverage_masks(&[0b0101_u8, 0b0101], 4), 0.5);
    assert_eq!(union_coverage_masks(&[0b0011_u8, 0b0110], 4), 0.75);
    assert_eq!(union_masks(&[0b0011_u8, 0b0110]), 0b0111);
}

#[test]
fn crossing_lines_follow_submission_order() -> Result<(), Box<dyn std::error::Error>> {
    let ab = src_over_sequence(&[(RED, 1.0), (BLUE, 1.0)], 0.6)?;
    let ba = src_over_sequence(&[(BLUE, 1.0), (RED, 1.0)], 0.6)?;
    assert_ne!(ab, ba, "order must change the crossing pixel");
    // Blue last means blue dominates: its red channel is lower.
    assert!(ab.r < ba.r);
    Ok(())
}

#[test]
fn round_dash_and_curve_entries_share_one_composite_path() -> Result<(), Box<dyn std::error::Error>>
{
    let mut plan = CompositePlan::new(Background::WHITE);
    for (slot, geometry) in [
        (1, GeometryKind::Line),
        (2, GeometryKind::Dash),
        (3, GeometryKind::Curve),
    ] {
        plan.push(
            ArtistLayer {
                slot,
                paint: Paint::Color(RED),
                alpha: Some(0.5),
                geometry,
            },
            ClipOutcome::Unclipped,
        )?;
    }
    let spec = target(64, 64)?;
    let clip = clip_target(64, 64)?;
    let mut stats = CompositeStats::default();
    for entry in plan.entries() {
        CompositePlan::drawable(entry, clip).map_err(|reason| format!("{reason:?}"))?;
        stats.record_drawn(spec, entry.layer.geometry, 1, 64 * 64);
    }
    assert_eq!(stats.layers_drawn, 3);
    assert_eq!(stats.lines_drawn, 1);
    assert_eq!(stats.dash_drawn, 1);
    assert_eq!(stats.curves_drawn, 1);
    assert_eq!(stats.composite_passes, 3);
    Ok(())
}

#[test]
fn clip_is_resolved_once_and_shared_by_coverage_and_composite()
-> Result<(), Box<dyn std::error::Error>> {
    let target = clip_target(160, 120)?;
    let rect = ClipRect::from_display_pixels(20.5, 20.5, 100.5, 90.5)?;
    let plan = resolve_clip(
        target,
        &[7],
        &[ClipRequest {
            slot: 7,
            rect: Some(rect),
        }],
    )?;
    let outcome = plan.outcome(0).ok_or("missing outcome")?;
    let scissor = CoveragePassDesc::for_clip(outcome)
        .scissor(target)
        .ok_or("missing scissor")?;
    // Agg-style nearest rounding after the y flip: left 21, top 30, right 101,
    // bottom 100.
    assert_eq!(scissor.as_wgpu_tuple(), (21, 30, 80, 70));

    let uniforms = CompositeUniforms::new(RED, 0.5, scissor);
    assert_eq!(uniforms.clip, [21, 30, 101, 100]);
    // The shader tests the same half-open indices the scissor covers.
    let inside = |x: u32| x >= uniforms.clip[0] && x < uniforms.clip[2];
    assert!(!inside(20));
    assert!(inside(21));
    assert!(inside(100));
    assert!(!inside(101));
    Ok(())
}

#[test]
fn clip_outside_the_target_skips_the_layer() -> Result<(), Box<dyn std::error::Error>> {
    let target = clip_target(64, 64)?;
    let rect = ClipRect::from_display_pixels(100.0, 100.0, 120.0, 120.0)?;
    let plan = resolve_clip(
        target,
        &[4],
        &[ClipRequest {
            slot: 4,
            rect: Some(rect),
        }],
    )?;
    assert_eq!(plan.outcome(0), Some(ClipOutcome::Empty));
    assert_eq!(
        plan.action(0, target)?,
        ScissorAction::SkipDraw,
        "empty clip must not become a zero-sized scissor"
    );
    let mut composite = CompositePlan::new(Background::WHITE);
    composite.push(layer(4, RED, Some(0.5)), ClipOutcome::Empty)?;
    assert_eq!(
        CompositePlan::drawable(&composite.entries()[0], target),
        Err(SkipReason::EmptyClip)
    );
    Ok(())
}

#[test]
fn alpha_zero_is_free_and_alpha_one_still_blends() -> Result<(), Box<dyn std::error::Error>> {
    let target = clip_target(128, 128)?;
    let mut plan = CompositePlan::new(Background::BLACK);
    plan.push(layer(1, RED, Some(0.0)), ClipOutcome::Unclipped)?;
    assert_eq!(
        CompositePlan::drawable(&plan.entries()[0], target),
        Err(SkipReason::ZeroAlpha)
    );
    let mut stats = CompositeStats::default();
    stats.record_skipped();
    assert_eq!(stats.layers_skipped, 1);
    assert_eq!(stats.total_bytes(), 0);

    // Alpha one still goes through Source-over: a 25 percent covered edge is
    // not an opaque copy.
    let edge = composite_sample(BlendSpace::DEFAULT, Srgba8::BLACK, Srgba8::WHITE, 1.0, 0.25);
    assert_eq!(edge.r, 63);
    assert_ne!(edge.r, 255);
    let interior = composite_sample(BlendSpace::DEFAULT, Srgba8::BLACK, Srgba8::WHITE, 1.0, 1.0);
    assert_eq!(interior.r, 255);
    Ok(())
}

#[test]
fn transparent_background_stores_premultiplied_and_demultiplies_on_readback()
-> Result<(), Box<dyn std::error::Error>> {
    let background = Background {
        color: Srgba8 {
            r: 0,
            g: 0,
            b: 255,
            a: 128,
        },
    };
    assert!(background.is_transparent());
    let clear = background.clear_value();
    assert!((clear[2] - 128.0 / 255.0).abs() < 1e-6);
    assert!((clear[3] - 128.0 / 255.0).abs() < 1e-6);
    assert_eq!(clear[0], 0.0);

    let stored = background.color.premultiplied(background.color.alpha());
    let mut row = [stored.r, stored.g, stored.b, stored.a];
    demultiply_encoded_row(&mut row);
    assert_eq!(row[3], 128);
    assert_eq!(
        row[2], 255,
        "encoded divide is the inverse of encoded premultiply"
    );
    Ok(())
}

#[test]
fn resize_reuses_then_recreates_the_pair_once() -> Result<(), Box<dyn std::error::Error>> {
    let mut pool = CoveragePool::with_default_budget();
    let first = pool.acquire(target(64, 64)?)?;
    let second = pool.acquire(target(64, 64)?)?;
    let third = pool.acquire(target(128, 64)?)?;
    assert_eq!(
        (first.outcome, second.outcome, third.outcome),
        (
            AcquireOutcome::Created,
            AcquireOutcome::Reused,
            AcquireOutcome::Recreated,
        )
    );
    assert_eq!(second.generation, first.generation);
    assert!(third.generation > second.generation);
    assert_eq!(pool.stats().hits, 1);
    assert_eq!(pool.stats().recreations, 1);
    Ok(())
}

#[test]
fn oversized_target_is_rejected_instead_of_growing() -> Result<(), Box<dyn std::error::Error>> {
    let mut pool = CoveragePool::new(1024);
    assert!(pool.acquire(target(640, 480)?).is_err());
    assert_eq!(pool.stats().resident_bytes, 0);
    assert_eq!(pool.stats().peak_bytes, 0);
    Ok(())
}

#[test]
fn self_overlap_and_multiple_runs_reduce_to_one_union() -> Result<(), Box<dyn std::error::Error>> {
    // A self-intersection and several runs both reduce to "the union of the
    // primitives this artist rasterized".
    let crossing = [0b1111_u8, 0b1111, 0b1111, 0b1111];
    let runs = [0b1000_u8, 0b0100, 0b0010, 0b0001];
    let once_crossing =
        composite_parts_once(BlendSpace::DEFAULT, Srgba8::WHITE, RED, 0.5, &crossing, 4);
    let once_runs = composite_parts_once(BlendSpace::DEFAULT, Srgba8::WHITE, RED, 0.5, &runs, 4);
    assert_eq!(union_coverage_masks(&crossing, 4), 1.0);
    assert_eq!(union_coverage_masks(&runs, 4), 1.0);
    assert_eq!(once_crossing, once_runs);
    Ok(())
}

#[test]
fn cost_is_two_passes_and_one_resolve_per_artist() -> Result<(), Box<dyn std::error::Error>> {
    let spec = target(320, 240)?;
    let mut stats = CompositeStats::default();
    stats.record_drawn(spec, GeometryKind::Line, 4, 1_000);
    stats.record_drawn(spec, GeometryKind::Curve, 2, 2_000);
    assert_eq!(stats.coverage.passes, 2);
    assert_eq!(stats.coverage.draws, 6);
    assert_eq!(stats.coverage.resolves, 2);
    assert_eq!(stats.composite_passes, 2);
    assert_eq!(stats.composite_draws, 2);
    assert_eq!(stats.uniform_bytes, 64);
    assert_eq!(stats.color_read_bytes, 12_000);
    Ok(())
}

#[test]
fn coverage_counters_match_the_documented_budget() {
    let spec = CoverageTargetSpec::new(1920, 1080, 4, CoverageFormat::R8Unorm)
        .unwrap_or_else(|error| panic!("{error}"));
    let mut counters = CoveragePassCounters::default();
    counters.record(spec, 1, false);
    assert_eq!(counters.clear_bytes, 8_294_400);
    assert_eq!(counters.resolve_write_bytes, 2_073_600);
    assert_eq!(counters.total_bytes(), 10_368_000);
    assert_eq!(counters.msaa_store_bytes, 0);
}

#[test]
fn encoded_and_linear_spaces_disagree_below_alpha_one() {
    let grey = Srgba8 {
        r: 128,
        g: 128,
        b: 128,
        a: 255,
    };
    let encoded = composite_sample(BlendSpace::SrgbEncodedByte, Srgba8::WHITE, grey, 0.5, 1.0);
    let linear = composite_sample(BlendSpace::Linear, Srgba8::WHITE, grey, 0.5, 1.0);
    assert_eq!(encoded.r, 191);
    assert_eq!(linear.r, 205);
    assert!(linear.r > encoded.r);
    assert_eq!(BlendSpace::DEFAULT, BlendSpace::SrgbEncodedByte);
}

#[test]
fn linear_premultiplied_readback_must_not_divide_encoded_bytes() {
    let (stored, naive, correct) = linear_premultiplied_trap();
    assert_eq!(stored, 137);
    assert_eq!(naive, 255);
    assert_eq!(correct, 188);
}
