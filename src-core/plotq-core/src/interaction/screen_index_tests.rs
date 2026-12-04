use super::*;

fn point(id: u64, x: f64, y: f64, rank: u32) -> ScreenPoint {
    ScreenPoint {
        id,
        pixel: [x, y],
        rank,
    }
}

#[test]
fn tile_edges_and_radius_match_scan() {
    let points = vec![
        point(90, -1., 32., 3),
        point(12, 32., 32., 1),
        point(8, 33., 32., 0),
        point(1, 65., 63., 2),
    ];
    let index = ScreenIndex::build(points.clone(), [64, 64], 2., 32, 4096).unwrap();
    for pixel in [[31., 32.], [1., 32.], [63., 63.], [66., 63.], [0., 0.]] {
        assert_eq!(index.query(pixel).unwrap(), linear_pick(&points, pixel, 2.));
    }
    assert_eq!(index.query([31., 32.]).unwrap(), [8, 12]);
    assert_eq!(index.query([f64::NAN, 0.]), Err(PickError::Invalid));
}

#[test]
fn rejects_invalid_duplicate_and_budget() {
    let a = point(1, 1., 1., 0);
    for (size, radius, cell) in [
        ([0, 1], 1., 32),
        ([1, 1], 1., 0),
        ([1, 1], f64::INFINITY, 32),
    ] {
        assert_eq!(
            ScreenIndex::build(vec![a], size, radius, cell, 4096).err(),
            Some(PickError::Invalid)
        );
    }
    assert_eq!(
        ScreenIndex::build(vec![point(1, f64::INFINITY, 0., 0)], [1, 1], 1., 32, 4096).err(),
        Some(PickError::Invalid)
    );
    assert_eq!(
        ScreenIndex::build(vec![a, a], [1, 1], 1., 32, 4096).err(),
        Some(PickError::DuplicateId)
    );
    assert_eq!(
        ScreenIndex::build(vec![a], [1, 1], 1., 32, 1).err(),
        Some(PickError::Budget)
    );
}

#[test]
fn seeded_grid_queries_and_dense_overlap() {
    let mut seed = 42_u64;
    let mut sample = || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        ((seed >> 32) % 1024) as f64 - 32.
    };
    let points: Vec<_> = (0..4096)
        .map(|i| point(9999 - u64::from(i), sample(), sample(), i))
        .collect();
    for cell in [32, 64] {
        let index = ScreenIndex::build(points.clone(), [960, 720], 14., cell, 1 << 20).unwrap();
        for _ in 0..128 {
            let q = [sample(), sample()];
            assert_eq!(index.query(q).unwrap(), linear_pick(&points, q, 14.));
        }
    }
    let overlap: Vec<_> = (0..100_000)
        .rev()
        .map(|i| point(u64::from(i), 32., 32., i))
        .collect();
    let index = ScreenIndex::build(overlap, [960, 720], 14., 32, 16 << 20).unwrap();
    let hits = index.query([32., 32.]).unwrap();
    assert!(hits.iter().copied().eq(0..100_000));
    let mut candidates = Candidates::new(&hits);
    assert_eq!(candidates.selected(), Some(99_999));
    assert_eq!(candidates.cycle(), Some(99_998));
}
