//! CPU screen-space strategy comparison. Excludes projection, renderer and GPU.
use matplotlib_gx_core::interaction::{ScreenIndex, ScreenPoint, linear_pick};
use std::{hint::black_box, time::Instant};

#[path = "c10_interaction_probe/cold.rs"]
mod cold;

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--cold-overlap") {
        cold::run();
        return;
    }
    let mut seed = 42_u64;
    let mut sample = || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        f64::from((seed >> 32) as u32) / f64::from(u32::MAX)
    };
    println!("points,batch,cell,build_ms,query_p50_ms,query_p95_ms");
    for n in [2, 10_000, 100_000, 1_000_000] {
        let points: Vec<_> = (0..n)
            .map(|rank| ScreenPoint {
                id: 3 * u64::from(rank) + 17,
                rank,
                pixel: [960. * sample(), 720. * sample()],
            })
            .collect();
        let queries: Vec<_> = (0..132)
            .map(|_| [960. * sample(), 720. * sample()])
            .collect();
        let expected: Vec<_> = queries
            .iter()
            .map(|&q| linear_pick(&points, q, 14.))
            .collect();
        for batch in 1..=3 {
            for cell in [0, 32, 64] {
                let (index, build) = if cell == 0 {
                    (None, 0.)
                } else {
                    let input = points.clone();
                    let start = Instant::now();
                    let index = ScreenIndex::build(input, [960, 720], 14., cell, 128 << 20)
                        .unwrap_or_else(|err| panic!("invalid probe fixture: {err:?}"));
                    (Some(index), start.elapsed().as_secs_f64() * 1000.)
                };
                let mut samples = Vec::with_capacity(120);
                for (i, (&q, expected)) in queries.iter().zip(&expected).enumerate() {
                    let start = Instant::now();
                    let hits = match &index {
                        Some(index) => index
                            .query(black_box(q))
                            .unwrap_or_else(|err| panic!("invalid probe query {q:?}: {err:?}")),
                        None => linear_pick(&points, black_box(q), 14.),
                    };
                    let ms = start.elapsed().as_secs_f64() * 1000.;
                    assert_eq!(&hits, expected);
                    if i >= 12 {
                        samples.push(ms);
                    }
                }
                samples.sort_unstable_by(f64::total_cmp);
                println!(
                    "{n},{batch},{cell},{build:.6},{:.6},{:.6}",
                    samples[59], samples[113]
                );
            }
        }
    }
}
