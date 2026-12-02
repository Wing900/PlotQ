//! Exact segment predicates with an X-interval broad phase for large rings.
//! This changes candidate enumeration only; no tolerance or geometry changes.
use super::mesh::intersects;

pub(super) fn is_simple(ring: &[[f64; 2]]) -> bool {
    let n = ring.len();
    let adjacent = |i: usize, j: usize| (i + 1) % n == j || (j + 1) % n == i;
    if n <= 8 {
        return (0..n).all(|i| {
            (i + 1..n).all(|j| {
                adjacent(i, j)
                    || !intersects(ring[i], ring[(i + 1) % n], ring[j], ring[(j + 1) % n])
            })
        });
    }
    let mut edges: Vec<_> = (0..n)
        .map(|i| {
            let a = ring[i];
            let b = ring[(i + 1) % n];
            (
                a[0].min(b[0]),
                a[0].max(b[0]),
                a[1].min(b[1]),
                a[1].max(b[1]),
                i,
            )
        })
        .collect();
    edges.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.4.cmp(&b.4)));
    for (index, a) in edges.iter().enumerate() {
        for b in &edges[index + 1..] {
            if b.0 > a.1 {
                break;
            }
            if b.2 > a.3 || a.2 > b.3 || adjacent(a.4, b.4) {
                continue;
            }
            if intersects(
                ring[a.4],
                ring[(a.4 + 1) % n],
                ring[b.4],
                ring[(b.4 + 1) % n],
            ) {
                return false;
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interval_candidates_match_exhaustive_predicates() {
        // Deterministic arbitrary walks include crossings, repeated points,
        // collinear edges, and both source orders. No random dependency.
        for seed in 0..200_u64 {
            let mut state = seed + 1;
            let ring: Vec<_> = (0..32)
                .map(|_| {
                    state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
                    [(state % 17) as f64, ((state >> 32) % 19) as f64]
                })
                .collect();
            let n = ring.len();
            let exhaustive = (0..n).all(|i| {
                (i + 1..n).all(|j| {
                    j == i + 1
                        || (i == 0 && j + 1 == n)
                        || !intersects(ring[i], ring[(i + 1) % n], ring[j], ring[(j + 1) % n])
                })
            });
            assert_eq!(is_simple(&ring), exhaustive, "seed {seed}");
        }
    }

    #[test]
    fn long_monotone_band_and_nonadjacent_touch() {
        let mut ring: Vec<_> = (0..1024).map(|x| [f64::from(x), 0.]).collect();
        ring.extend((0..1024).rev().map(|x| [f64::from(x), 1.]));
        assert!(is_simple(&ring));
        ring[1025] = ring[3];
        assert!(!is_simple(&ring));
    }
}
