//! Camera-miss and complete overlap diagnostics, without a renderer.
use matplotlib_gx_core::{
    interaction::{Candidates, ScreenIndex, ScreenPoint, linear_pick},
    solve::{
        camera3d::{Camera3dRequest, Projection3d, divide_clip, solve_camera3d},
        scatter3d::DepthOrder,
    },
};
use std::time::Instant;

const SIZE: [u32; 2] = [960, 720];
const RADIUS: f64 = 14.;
const WARMUP: usize = 12;
const SAMPLES: usize = 120;

fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.
}
fn record<const N: usize>(samples: &mut [Vec<f64>; N], i: usize, times: [f64; N]) {
    if i >= WARMUP {
        for (column, time) in samples.iter_mut().zip(times) {
            column.push(time);
        }
    }
}
fn emit<const N: usize>(
    workload: &str,
    n: u32,
    cell: u32,
    phases: [&str; N],
    samples: [Vec<f64>; N],
) {
    for (phase, mut values) in phases.into_iter().zip(samples) {
        assert_eq!(values.len(), SAMPLES);
        values.sort_unstable_by(f64::total_cmp);
        println!(
            "{workload},{n},{cell},{phase},{SAMPLES},{:.6},{:.6}",
            values[SAMPLES.div_ceil(2) - 1],
            values[(SAMPLES * 95).div_ceil(100) - 1]
        );
    }
}
fn moving(n: u32) {
    let mut seed = 42_u64;
    let mut coord = || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        f64::from((seed >> 32) as u32) / f64::from(u32::MAX) * 1.8 - 0.9
    };
    let xyz: Vec<_> = (0..n).map(|_| [coord(), coord(), coord()]).collect();
    let mut shared = Default::default();
    let mut scan = Default::default();
    let mut tiles32 = Default::default();
    let mut tiles64 = Default::default();
    for i in 0..WARMUP + SAMPLES {
        let start = Instant::now();
        let camera = solve_camera3d(Camera3dRequest {
            limits: [[-2., 2.]; 3],
            box_aspect: [1.; 3],
            zoom: 2.3,
            elev_deg: 26.,
            azim_deg: -65. + i as f64 * 2.,
            roll_deg: 0.,
            distance: 10.,
            projection: Projection3d::Orthographic,
        })
        .unwrap_or_else(|err| panic!("invalid probe fixture: {err:?}"));
        let mut order = DepthOrder::new(xyz.clone())
            .unwrap_or_else(|| panic!("invalid depth fixture: {n} points"));
        assert_eq!(order.update(&camera), Some(true));
        let sorted = ms(start);
        let proj = Instant::now();
        let points: Vec<_> = order
            .indices()
            .iter()
            .enumerate()
            .map(|(rank, &slot)| {
                let [x, y, _] = divide_clip(
                    camera
                        .project_homogeneous(xyz[slot as usize])
                        .unwrap_or_else(|| panic!("invalid projected slot: {slot}")),
                    1e-5,
                )
                .unwrap_or_else(|| panic!("invalid homogeneous divide: slot {slot}"));
                ScreenPoint {
                    id: 17 + 3 * u64::from(slot),
                    rank: rank as u32,
                    pixel: [(0.5 + 4. * x) * 960., (0.5 - 4. * y) * 720.],
                }
            })
            .collect();
        let projected = ms(proj);
        let q = [480. + (i as f64 % 5.) * 7., 360.];
        let t = Instant::now();
        let expected = linear_pick(&points, q, RADIUS);
        let query = ms(t);
        record(&mut shared, i, [sorted, projected]);
        record(&mut scan, i, [query, sorted + projected + query]);
        for (cell, samples) in [(32, &mut tiles32), (64, &mut tiles64)] {
            let input = points.clone(); // independent strategy; cloning excluded
            let t = Instant::now();
            let index = ScreenIndex::build(input, SIZE, RADIUS, cell, 128 << 20)
                .unwrap_or_else(|err| panic!("invalid probe fixture: {err:?}"));
            let build = ms(t);
            let t = Instant::now();
            let hits = index
                .query(q)
                .unwrap_or_else(|err| panic!("invalid probe fixture: {err:?}"));
            let query = ms(t);
            assert_eq!(hits, expected);
            record(
                samples,
                i,
                [build, query, sorted + projected + build + query],
            );
        }
    }
    emit("moving", n, 0, ["camera_order", "project"], shared);
    emit("moving", n, 0, ["query", "cold_sum"], scan);
    emit("moving", n, 32, ["build", "query", "cold_sum"], tiles32);
    emit("moving", n, 64, ["build", "query", "cold_sum"], tiles64);
}

fn overlap(n: u32) {
    let points: Vec<_> = (0..n)
        .rev()
        .map(|rank| ScreenPoint {
            id: 17 + 3 * u64::from(rank),
            rank,
            pixel: [480., 360.],
        })
        .collect();
    let grid = ScreenIndex::build(points.clone(), SIZE, RADIUS, 32, 128 << 20)
        .unwrap_or_else(|err| panic!("invalid probe fixture: {err:?}"));
    for cell in [0, 32] {
        let mut samples = Default::default();
        for i in 0..WARMUP + SAMPLES {
            let start = Instant::now();
            let hits = if cell == 0 {
                linear_pick(&points, [480., 360.], RADIUS)
            } else {
                grid.query([480., 360.])
                    .unwrap_or_else(|err| panic!("invalid overlap query: {err:?}"))
            };
            let query = ms(start);
            assert!(
                hits.iter()
                    .copied()
                    .eq((0..n).map(|rank| 17 + 3 * u64::from(rank)))
            );
            let start = Instant::now();
            let mut candidates = Candidates::new(&hits);
            let select = ms(start);
            assert_eq!(candidates.selected(), Some(17 + 3 * u64::from(n - 1)));
            assert_eq!(candidates.cycle(), Some(17 + 3 * u64::from(n - 2)));
            record(&mut samples, i, [query, select]);
        }
        emit("overlap", n, cell, ["query", "candidates"], samples);
    }
}

pub(super) fn run() {
    println!("workload,points,cell,phase,samples,p50_ms,p95_ms");
    for n in [2, 10_000, 100_000, 1_000_000] {
        moving(n);
    }
    overlap(1_000_000);
}
