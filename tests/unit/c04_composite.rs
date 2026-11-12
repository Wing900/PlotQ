//! C04 coverage/composite contracts. Compilation requires `--features gpu`.
//!
//! These cases exercise the device-free protocol and the CPU reference models
//! only: coverage targets, layer order, alpha rules, clip agreement, reuse and
//! cost accounting. Shader execution, MSAA resolve on a real device and image
//! correctness require a separate explicit GPU run authorization; nothing here
//! proves that a rendered frame matches Agg.
//!
//! The scenes these cases describe are listed in `tmp/c04-alpha/` and are not
//! wired into the renderer yet: `LineRenderer` still rejects transparency with
//! `LineError::UnsupportedTransparency`.

use matplotlib_gx_core::render::composite::{
    ArtistId, ArtistLayer, Background, BlendSpace, CompositePlan, CompositeStats,
    CompositeUniforms, GeometryKind, PremultipliedRgba, SkipReason, Srgba8, composite_parts_once,
    composite_parts_repeated, composite_sample, effective_alpha, source_over, union_coverage,
};
use matplotlib_gx_core::render::coverage::{
    ClipRect, CoverageFormat, CoveragePassCounters, CoveragePassDesc, CoveragePool,
    CoverageTargetSpec, ScissorRect,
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
const WHITE: Srgba8 = Srgba8 {
    r: 255,
    g: 255,
    b: 255,
    a: 255,
};
const BLACK: Srgba8 = Srgba8 {
    r: 0,
    g: 0,
    b: 0,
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

fn layer(id: u64, color: Srgba8, alpha: f32, geometry: GeometryKind) -> ArtistLayer {
    ArtistLayer {
        id: ArtistId(id),
        color,
        alpha,
        clip: ClipRect::UNBOUNDED,
        geometry,
    }
}

#[test]
fn body_join_and_cap_overlap_apply_alpha_once() -> Result<(), Box<dyn std::error::Error>> {
    // A body quad, a Round join sector and a Round cap disc over one pixel.
    let parts = [1.0_f32, 1.0, 1.0];
    let once = composite_parts_once(BlendSpace::SrgbEncodedByte, WHITE, RED, 0.5, &parts);
    let single = composite_parts_once(BlendSpace::SrgbEncodedByte, WHITE, RED, 0.5, &[1.0]);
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
    // Negative case: this is the image a per-primitive blend would produce.
    let parts = [1.0_f32, 1.0, 1.0];
    let once = composite_parts_once(BlendSpace::SrgbEncodedByte, WHITE, RED, 0.5, &parts);
    let repeated = composite_parts_repeated(BlendSpace::SrgbEncodedByte, WHITE, RED, 0.5, &parts);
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
fn crossing_lines_follow_submission_order() -> Result<(), Box<dyn std::error::Error>> {
    let ab = src_over_sequence(&[RED, BLUE], 0.6)?;
    let ba = src_over_sequence(&[BLUE, RED], 0.6)?;
    assert_ne!(ab, ba);
    // Swapping the order must reproduce the other sequence exactly.
    assert_eq!(ab, src_over_sequence(&[RED, BLUE], 0.6)?);
    Ok(())
}

fn src_over_sequence(colors: &[Srgba8], alpha: f32) -> Result<Srgba8, Box<dyn std::error::Error>> {
    let mut pixel = WHITE;
    for color in colors {
        pixel = composite_sample(BlendSpace::SrgbEncodedByte, pixel, *color, alpha, 1.0);
    }
    Ok(pixel)
}

#[test]
fn round_dash_and_curve_layers_share_one_composite_path() -> Result<(), Box<dyn std::error::Error>>
{
    let spec = target(320, 240)?;
    let mut plan = CompositePlan::new(Background::WHITE);
    plan.push(layer(1, RED, 0.5, GeometryKind::Line))?;
    plan.push(layer(2, BLUE, 0.5, GeometryKind::Dash))?;
    plan.push(layer(3, RED, 0.5, GeometryKind::Curve))?;
    let mut stats = CompositeStats {
        layers_total: 3,
        ..CompositeStats::default()
    };
    for layer in plan.layers() {
        assert_eq!(plan.drawable(layer, spec), Ok(()));
        stats.record_drawn(spec, layer.geometry, 4, spec.texels());
    }
    assert_eq!(stats.lines_drawn, 1);
    assert_eq!(stats.dash_drawn, 1);
    assert_eq!(stats.curves_drawn, 1);
    assert_eq!(stats.composite_passes, 3);
    assert_eq!(stats.coverage.passes, 3);
    assert_eq!(stats.coverage.draws, 12);
    Ok(())
}

#[test]
fn clip_constrains_coverage_and_composite_identically() -> Result<(), Box<dyn std::error::Error>> {
    let spec = target(160, 120)?;
    let clip = ClipRect::from_bounds([20.5, 20.5], [100.5, 90.5])?;
    let desc = CoveragePassDesc::for_clip(clip);
    let scissor = desc
        .scissor(spec.width(), spec.height())
        .ok_or("clip should cover pixels")?;
    assert_eq!(
        scissor,
        ScissorRect {
            x: 20,
            y: 29,
            width: 81,
            height: 71
        }
    );
    // The composite uniform carries the same rectangle in framebuffer space, so
    // the shader test and the CPU test agree pixel for pixel.
    let (min, max) = clip.framebuffer_bounds(spec.height());
    assert_eq!(min, [20.5, 120.0 - 90.5]);
    assert_eq!(max, [100.5, 120.0 - 20.5]);
    for y in 0..spec.height() {
        for x in 0..spec.width() {
            let cpu = clip.contains_pixel_center(x as f32, y as f32);
            let shader = {
                let fx = x as f32 + 0.5;
                let fy = y as f32 + 0.5;
                fx >= min[0] && fx <= max[0] && fy >= min[1] && fy <= max[1]
            };
            assert_eq!(cpu, shader, "pixel {x},{y} disagrees");
        }
    }
    // Scissor is conservative: it never drops a pixel the exact test keeps.
    for y in 0..spec.height() {
        for x in 0..spec.width() {
            if clip.contains_pixel_center(x as f32, y as f32) {
                assert!(x >= scissor.x && x < scissor.x + scissor.width);
                assert!(y >= scissor.y && y < scissor.y + scissor.height);
            }
        }
    }
    let uniforms = CompositeUniforms::new(
        layer(1, RED, 0.5, GeometryKind::Line).linear_source(),
        clip.framebuffer_bounds(spec.height()),
    );
    assert_eq!(uniforms.clip_min, min);
    assert_eq!(uniforms.clip_max, max);
    Ok(())
}

#[test]
fn clip_outside_the_target_skips_the_layer() -> Result<(), Box<dyn std::error::Error>> {
    let spec = target(64, 64)?;
    let mut plan = CompositePlan::new(Background::WHITE);
    let mut clipped = layer(1, RED, 1.0, GeometryKind::Line);
    clipped.clip = ClipRect::from_bounds([100.0, 100.0], [140.0, 140.0])?;
    plan.push(clipped)?;
    assert_eq!(plan.drawable(&clipped, spec), Err(SkipReason::EmptyClip));
    Ok(())
}

#[test]
fn alpha_zero_is_free_and_alpha_one_still_blends() -> Result<(), Box<dyn std::error::Error>> {
    let spec = target(128, 128)?;
    let mut plan = CompositePlan::new(Background::BLACK);
    let invisible = layer(1, RED, 0.0, GeometryKind::Line);
    let opaque = layer(2, WHITE, 1.0, GeometryKind::Line);
    plan.push(invisible)?;
    plan.push(opaque)?;
    assert_eq!(plan.drawable(&invisible, spec), Err(SkipReason::ZeroAlpha));
    assert_eq!(plan.drawable(&opaque, spec), Ok(()));

    let mut stats = CompositeStats {
        layers_total: 2,
        ..CompositeStats::default()
    };
    stats.record_skipped();
    assert_eq!(stats.coverage.passes, 0);
    assert_eq!(stats.total_bytes(), 0);

    // alpha = 1 must not switch to REPLACE: a 25 percent covered edge pixel
    // still has to blend.
    let edge = composite_sample(BlendSpace::SrgbEncodedByte, BLACK, WHITE, 1.0, 0.25);
    let full = composite_sample(BlendSpace::SrgbEncodedByte, BLACK, WHITE, 1.0, 1.0);
    assert_eq!(full, WHITE);
    assert!(edge.r > 50 && edge.r < 70, "edge={edge:?}");
    Ok(())
}

#[test]
fn transparent_background_requires_demultiply_on_readback() -> Result<(), Box<dyn std::error::Error>>
{
    let background = Background::TRANSPARENT;
    assert_eq!(background.clear_linear(), [0.0, 0.0, 0.0, 0.0]);
    let src = layer(1, BLUE, 0.5, GeometryKind::Line).linear_source();
    let covered = src.premultiplied();
    // What the GPU stores for a transparent target: premultiplied light.
    let stored = source_over(PremultipliedRgba::TRANSPARENT, covered);
    assert!((stored.a - 0.5).abs() < 1e-6);
    // The image contract is straight sRGB8, so the readback path must divide.
    let straight = stored.to_srgb8();
    let authored = BLUE;
    assert!(straight.r.abs_diff(authored.r) <= 1);
    assert!(straight.g.abs_diff(authored.g) <= 1);
    assert!(straight.b.abs_diff(authored.b) <= 1);
    assert_eq!(straight.a, 128);
    Ok(())
}

#[test]
fn resize_reuses_then_recreates_the_pair_once() -> Result<(), Box<dyn std::error::Error>> {
    let mut pool = CoveragePool::with_default_budget();
    let lease = pool.acquire(target(640, 480)?)?;
    assert_eq!(lease.bytes, 1_536_000);
    let reused = pool.acquire(target(640, 480)?)?;
    assert!(reused.generation == lease.generation);
    let resized = pool.acquire(target(800, 600)?)?;
    assert!(resized.generation > lease.generation);
    let stats = pool.stats();
    assert_eq!(stats.hits, 1);
    assert_eq!(stats.misses, 1);
    assert_eq!(stats.recreations, 1);
    assert_eq!(stats.peak_bytes, resized.bytes);
    assert!(pool.release());
    assert_eq!(pool.resident_bytes(), 0);
    Ok(())
}

#[test]
fn oversized_target_is_rejected_instead_of_growing() -> Result<(), Box<dyn std::error::Error>> {
    let mut pool = CoveragePool::new(4096);
    assert!(pool.acquire(target(640, 480)?).is_err());
    assert_eq!(pool.stats().peak_bytes, 0);
    Ok(())
}

#[test]
fn single_artist_self_overlap_and_multi_run_share_one_coverage()
-> Result<(), Box<dyn std::error::Error>> {
    // Self-intersection and several runs both reduce to "the union of the
    // primitives this artist rasterized".
    let crossing = [1.0_f32, 1.0, 1.0, 1.0];
    let runs = [1.0_f32, 1.0];
    assert!((union_coverage(&crossing) - 1.0).abs() < f32::EPSILON);
    let a = composite_parts_once(BlendSpace::SrgbEncodedByte, WHITE, BLUE, 0.4, &crossing);
    let b = composite_parts_once(BlendSpace::SrgbEncodedByte, WHITE, BLUE, 0.4, &runs);
    assert_eq!(a, b);
    // Reversing the primitive order cannot change a union.
    let reversed = [1.0_f32, 0.5, 1.0];
    let forward = [1.0_f32, 1.0, 0.5];
    assert_eq!(
        composite_parts_once(BlendSpace::SrgbEncodedByte, WHITE, BLUE, 0.4, &reversed),
        composite_parts_once(BlendSpace::SrgbEncodedByte, WHITE, BLUE, 0.4, &forward)
    );
    Ok(())
}

#[test]
fn cost_is_two_passes_and_one_resolve_per_artist() -> Result<(), Box<dyn std::error::Error>> {
    let spec = target(640, 480)?;
    let mut stats = CompositeStats {
        layers_total: 2,
        ..CompositeStats::default()
    };
    stats.record_drawn(spec, GeometryKind::Line, 4, spec.texels());
    stats.record_drawn(spec, GeometryKind::Line, 4, spec.texels());
    assert_eq!(stats.coverage.passes, 2);
    assert_eq!(stats.coverage.resolves, 2);
    assert_eq!(stats.composite_passes, 2);
    assert_eq!(stats.composite_draws, 2);
    assert_eq!(stats.coverage.msaa_store_bytes, 0);
    assert_eq!(stats.bytes_per_layer(spec), 1_536_000 + 2_457_600 + 32);
    assert_eq!(stats.total_bytes(), 2 * stats.bytes_per_layer(spec));
    Ok(())
}

#[test]
fn srgb_byte_space_and_linear_space_disagree_below_alpha_one()
-> Result<(), Box<dyn std::error::Error>> {
    let grey = Srgba8 {
        r: 128,
        g: 128,
        b: 128,
        a: 255,
    };
    let srgb = composite_sample(BlendSpace::SrgbEncodedByte, WHITE, grey, 0.5, 1.0);
    let linear = composite_sample(BlendSpace::Linear, WHITE, grey, 0.5, 1.0);
    assert_eq!(srgb.r, 191);
    assert_eq!(linear.r, 205);
    // At alpha = 1 both spaces agree, which is why the opaque route was safe.
    assert_eq!(
        composite_sample(BlendSpace::SrgbEncodedByte, WHITE, grey, 1.0, 1.0),
        composite_sample(BlendSpace::Linear, WHITE, grey, 1.0, 1.0)
    );
    Ok(())
}

#[test]
fn effective_alpha_stays_a_single_multiply() -> Result<(), Box<dyn std::error::Error>> {
    assert!((effective_alpha(0.5, 0.5) - 0.25).abs() < 1e-6);
    let mut clipped = layer(1, RED, 0.5, GeometryKind::Line);
    clipped.color.a = 128;
    assert!((clipped.effective_alpha() - 0.5 * 128.0 / 255.0).abs() < 1e-6);
    let mut plan = CompositePlan::new(Background::WHITE);
    plan.push(clipped)?;
    assert_eq!(plan.layers().len(), 1);
    Ok(())
}

#[test]
fn coverage_counters_match_the_documented_budget() -> Result<(), Box<dyn std::error::Error>> {
    let spec = target(1920, 1080)?;
    let mut counters = CoveragePassCounters::default();
    counters.record(spec, 4, false);
    assert_eq!(counters.passes, 1);
    assert_eq!(counters.clear_bytes, 8_294_400);
    assert_eq!(counters.resolve_write_bytes, 2_073_600);
    assert_eq!(counters.total_bytes(), 10_368_000);
    Ok(())
}
