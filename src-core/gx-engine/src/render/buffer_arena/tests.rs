//! 5000-Artist churn regression for the shared arena.
//!
//! The 120-line churn in `gx-arena-checks` proves the recycle path works at
//! small scale. This test drives the same protocol at the scale the product
//! targets: 5000 solid lines created, drawn, updated, removed and rebuilt for
//! several rounds, with the arena's capacity and live/retired/free bookkeeping
//! sampled after every step. A normal frame drawn after the churn must then
//! match a control renderer that never churned.
//!
//! Every case is `#[ignore]` because it creates a DX12 device.

use crate::model::{Line2D, LineData, LineId, LineStyle, LineUpdate};
use crate::render::line::{LineAppearance, LineView};
use crate::render::{
    Antialiasing, LineRenderRequest, OffscreenRenderer, RendererConfig, StorageStrategy,
};

const WIDTH: u32 = 320;
const HEIGHT: u32 = 240;
const LINES: usize = 5000;
const ROUNDS: usize = 4;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn options(storage: StorageStrategy) -> RendererConfig {
    RendererConfig {
        width: WIDTH,
        height: HEIGHT,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::Msaa4,
        storage,
        ..RendererConfig::default()
    }
}

fn view() -> Result<LineView> {
    Ok(LineView::from_ranges(
        [0.0, 1.0],
        [0.0, 1.0],
        [f64::from(WIDTH), f64::from(HEIGHT)],
        100.0,
    )?)
}

fn appearance() -> LineAppearance {
    LineAppearance::default()
}

fn arena_stats(renderer: &OffscreenRenderer) -> super::ArenaStats {
    renderer
        .arena_stats()
        .unwrap_or_else(|| panic!("arena mode must expose arena stats"))
}

fn draw(renderer: &mut OffscreenRenderer, lines: &[Line2D]) -> Result<Vec<u8>> {
    let view = view()?;
    let appearance = appearance();
    let requests: Vec<LineRenderRequest<'_>> = lines
        .iter()
        .map(|line| LineRenderRequest {
            line,
            view,
            appearance,
            dash: None,
        })
        .collect();
    renderer.draw_frame(&requests)?;
    renderer.wait_for_last_draw(std::time::Duration::from_secs(30))?;
    Ok(renderer.readback()?.rgba)
}

/// Two points per line, one distinct row per Artist, and a second point that
/// moves when `updated` is set so the update step writes new data.
fn churn_points(index: usize, updated: bool) -> Vec<[f64; 2]> {
    let t = (index as f64 + 0.5) / LINES as f64;
    let x0 = 0.04 + 0.02 * (index % 11) as f64;
    let x1 = 0.96 - 0.02 * (index % 7) as f64;
    let shift = if updated { 0.004 } else { 0.0 };
    vec![[x0, t], [x1, t + shift]]
}

fn churn_line(id: u64, index: usize, updated: bool) -> Result<Line2D> {
    Ok(Line2D::new(
        LineId::new(id),
        LineData::from_points(churn_points(index, updated)),
        LineStyle {
            color: [
                index as f32 / LINES as f32,
                0.2,
                1.0 - index as f32 / LINES as f32,
                1.0,
            ],
            width_points: 2.0,
            visible: true,
        },
    )?)
}

/// Distinct, well-separated horizontal lines for the post-churn control frame.
fn sparse_lines(count: usize) -> Result<Vec<Line2D>> {
    (0..count)
        .map(|index| {
            let y = (index as f64 + 0.5) / count as f64;
            let x0 = 0.05 + 0.01 * (index % 4) as f64;
            Ok(Line2D::new(
                LineId::new(1_000_000 + index as u64),
                LineData::from_points(vec![[x0, y], [x0 + 0.15, y]]),
                LineStyle {
                    color: [
                        index as f32 / count as f32,
                        0.2,
                        1.0 - index as f32 / count as f32,
                        1.0,
                    ],
                    width_points: 2.0,
                    visible: true,
                },
            )?)
        })
        .collect()
}

fn inked(bytes: &[u8]) -> usize {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|pixel| pixel[0] != 255 || pixel[1] != 255 || pixel[2] != 255)
        .count()
}

#[test]
#[ignore = "requires DX12 hardware; run with --ignored"]
fn churn_5000_artists_converges_and_recovers() -> Result<()> {
    let mut control = OffscreenRenderer::new(options(StorageStrategy::PerLine))?;
    let normal = sparse_lines(40)?;
    let expected = draw(&mut control, &normal)?;
    assert!(inked(&expected) > 0, "control frame is blank");

    let mut arena = OffscreenRenderer::new(options(StorageStrategy::SharedArena))?;
    assert!(arena.uses_arena(), "subject must use the shared arena");

    let mut first_capacity: Option<(u64, u32, u32)> = None;
    let mut first_image: Option<Vec<u8>> = None;
    let mut first_updated: Option<Vec<u8>> = None;

    for round in 0..ROUNDS {
        let mut lines: Vec<Line2D> = (0..LINES)
            .map(|index| churn_line(index as u64 + 1, index, false))
            .collect::<Result<_>>()?;
        let image = draw(&mut arena, &lines)?;
        let drawn = arena_stats(&arena);
        assert_eq!(
            drawn.live_leases, LINES as u32,
            "round {round}: every line must own a lease after the first draw"
        );
        assert_eq!(
            drawn.live_point_bytes,
            drawn.live_leases as u64 * 4 * 8,
            "round {round}: effective point bytes must cover the live leases"
        );

        for line in &mut lines {
            let index = (line.id().value() - 1) as usize;
            line.commit(
                LineUpdate::new(line.revisions().commit)
                    .with_data(LineData::from_points(churn_points(index, true))),
            )?;
        }
        let updated = draw(&mut arena, &lines)?;
        let after_update = arena_stats(&arena);
        assert_eq!(
            after_update.live_leases, LINES as u32,
            "round {round}: update must keep one lease per line"
        );

        for line in &lines {
            assert!(
                arena.remove_line(line.id()),
                "round {round}: line {} must be resident before removal",
                line.id().value()
            );
        }
        let removed = arena_stats(&arena);
        assert_eq!(
            removed.live_leases, 0,
            "round {round}: remove must release every lease"
        );
        drop(lines);

        // The first empty frame submits the frame id that carried the removals;
        // the second recycles the ranges the completion callback confirmed.
        draw(&mut arena, &[])?;
        draw(&mut arena, &[])?;
        let recycled = arena_stats(&arena);
        assert_eq!(
            recycled.live_leases, 0,
            "round {round}: no live leases after recycle"
        );
        assert_eq!(
            recycled.retired_ranges, 0,
            "round {round}: confirmed ranges must leave the retired list"
        );
        assert_eq!(
            recycled.free_slots, LINES as u32,
            "round {round}: every uniform slot must be free"
        );
        assert_eq!(
            recycled.live_point_bytes, 0,
            "round {round}: no effective point bytes without live leases"
        );

        match first_capacity {
            None => {
                first_capacity = Some((
                    recycled.point_capacity,
                    recycled.uniform_slots,
                    recycled.growths,
                ));
            }
            Some((points, slots, growths)) => {
                assert_eq!(
                    (
                        recycled.point_capacity,
                        recycled.uniform_slots,
                        recycled.growths
                    ),
                    (points, slots, growths),
                    "round {round}: arena capacity must converge"
                );
            }
        }

        match first_image.as_ref() {
            None => first_image = Some(image),
            Some(first) => assert_eq!(first, &image, "round {round}: churn image changed"),
        }
        match first_updated.as_ref() {
            None => first_updated = Some(updated),
            Some(first) => assert_eq!(first, &updated, "round {round}: updated image changed"),
        }

        println!(
            "churn round {round}: capacity={}x{} growths={} live={} retired={} free_ranges={} free_slots={} live_point_bytes={} live_uniform_bytes={}",
            recycled.point_capacity,
            recycled.uniform_slots,
            recycled.growths,
            recycled.live_leases,
            recycled.retired_ranges,
            recycled.free_ranges,
            recycled.free_slots,
            recycled.live_point_bytes,
            recycled.live_uniform_bytes,
        );
    }

    let actual = draw(&mut arena, &normal)?;
    assert_eq!(
        actual.len(),
        expected.len(),
        "normal draw after churn: byte length"
    );
    let differing = actual
        .iter()
        .zip(&expected)
        .filter(|(left, right)| left != right)
        .count();
    assert_eq!(
        differing, 0,
        "normal draw after churn: {differing} bytes differ"
    );
    assert!(inked(&actual) > 0, "normal draw after churn is blank");
    let final_stats = arena_stats(&arena);
    println!(
        "churn final: live={} retired={} free_ranges={} free_slots={} capacity={}x{} growths={} total_capacity_bytes={}",
        final_stats.live_leases,
        final_stats.retired_ranges,
        final_stats.free_ranges,
        final_stats.free_slots,
        final_stats.point_capacity,
        final_stats.uniform_slots,
        final_stats.growths,
        final_stats.total_capacity_bytes,
    );
    Ok(())
}

/// The per-frame uniform write record is what a bulk copy needs to fill a gap.
///
/// Device-free: a slot reports its bytes only for the frame that wrote it, and
/// `begin_frame` clears the record so a later frame cannot mistake an older
/// slot for its own.
#[test]
fn uniform_writes_are_frame_scoped() {
    let mut writes = super::UniformWrites::default();
    writes.note(0, &[7; 80]);
    writes.note(2, &[9; 80]);
    assert_eq!(writes.get(0), Some(&[7_u8; 80][..]));
    assert_eq!(writes.get(1), None);
    assert_eq!(writes.get(2), Some(&[9_u8; 80][..]));
    assert_eq!(writes.get(3), None);

    writes.begin_frame();
    assert_eq!(writes.get(0), None);
    assert_eq!(writes.get(2), None);

    // A second write to the same slot in one frame keeps the last bytes, which
    // matches the last-write-wins behaviour of the upload itself.
    writes.note(1, &[1; 80]);
    writes.note(1, &[2; 80]);
    assert_eq!(writes.get(1), Some(&[2_u8; 80][..]));
}
