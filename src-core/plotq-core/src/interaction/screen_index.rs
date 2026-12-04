//! Physical-pixel hit testing. Rank is supplied by the renderer's draw order.
use std::mem::size_of;

/// Projected scatter marker center and actual draw rank.
#[derive(Debug, Clone, Copy)]
pub struct ScreenPoint {
    /// Stable owner identity.
    pub id: u64,
    /// Center in physical pixels, potentially outside the viewport.
    pub pixel: [f64; 2],
    /// Back-to-front draw rank; equal ranks are ordered by ID.
    pub rank: u32,
}

/// Invalid or over-budget screen index operation.
#[derive(Debug, PartialEq, Eq)]
pub enum PickError {
    /// Invalid viewport, cell size, radius or coordinates.
    Invalid,
    /// A stable ID appears more than once.
    DuplicateId,
    /// Index and worst-case query payload exceed the declared budget.
    Budget,
}

/// Flat uniform grid. Exterior points go in edge cells and still use exact hit tests.
pub struct ScreenIndex {
    points: Vec<ScreenPoint>,
    offsets: Vec<usize>,
    dims: [usize; 2],
    cell: f64,
    radius: f64,
}

fn cell_of(pixel: [f64; 2], dims: [usize; 2], cell: f64) -> [usize; 2] {
    std::array::from_fn(|i| ((pixel[i] / cell) as usize).min(dims[i] - 1))
}

fn hit(p: ScreenPoint, q: [f64; 2], radius: f64) -> bool {
    (p.pixel[0] - q[0]).hypot(p.pixel[1] - q[1]) <= radius
}

fn ordered_ids(mut hits: Vec<(u32, u64)>) -> Vec<u64> {
    hits.sort_unstable();
    hits.into_iter().map(|(_, id)| id).collect()
}

/// Scan baseline for finite inputs and nonnegative radius; returns back-to-front IDs.
pub fn linear_pick(points: &[ScreenPoint], pixel: [f64; 2], radius: f64) -> Vec<u64> {
    ordered_ids(
        points
            .iter()
            .copied()
            .filter(|&p| hit(p, pixel, radius))
            .map(|p| (p.rank, p.id))
            .collect(),
    )
}

impl ScreenIndex {
    /// Build under a payload budget that includes owned point capacity, tile
    /// offsets, and worst-case scratch and result capacities for one query.
    /// Allocator overhead and storage retained by callers are excluded.
    pub fn build(
        mut points: Vec<ScreenPoint>,
        viewport: [u32; 2],
        radius: f64,
        cell_pixels: u32,
        max_bytes: usize,
    ) -> Result<Self, PickError> {
        if viewport.contains(&0) || cell_pixels == 0 || !radius.is_finite() || radius < 0. {
            return Err(PickError::Invalid);
        }
        let dims = viewport.map(|n| n.div_ceil(cell_pixels) as usize);
        let offsets_len = dims[0]
            .checked_mul(dims[1])
            .and_then(|n| n.checked_add(1))
            .ok_or(PickError::Budget)?;
        let payload = points
            .capacity()
            .checked_mul(size_of::<ScreenPoint>())
            .and_then(|a| {
                a.checked_add(
                    points
                        .len()
                        .checked_mul(size_of::<(u32, u64)>() + size_of::<u64>())?,
                )
            })
            .and_then(|a| a.checked_add(offsets_len.checked_mul(size_of::<usize>())?));
        if payload.is_none_or(|bytes| bytes > max_bytes || bytes > isize::MAX as usize) {
            return Err(PickError::Budget);
        }
        if points
            .iter()
            .any(|p| p.pixel.iter().any(|v| !v.is_finite()))
        {
            return Err(PickError::Invalid);
        }
        points.sort_unstable_by_key(|p| p.id);
        if points.windows(2).any(|p| p[0].id == p[1].id) {
            return Err(PickError::DuplicateId);
        }
        let cell = f64::from(cell_pixels);
        let ordinal = |p: &ScreenPoint| {
            let [x, y] = cell_of(p.pixel, dims, cell);
            y * dims[0] + x
        };
        points.sort_unstable_by_key(ordinal);
        let mut offsets = vec![0; offsets_len];
        for p in &points {
            offsets[ordinal(p) + 1] += 1;
        }
        for i in 1..offsets_len {
            offsets[i] += offsets[i - 1];
        }
        Ok(Self {
            points,
            offsets,
            dims,
            cell,
            radius,
        })
    }

    /// Exact circle hits in back-to-front order for a finite physical-pixel position.
    pub fn query(&self, pixel: [f64; 2]) -> Result<Vec<u64>, PickError> {
        if pixel.iter().any(|v| !v.is_finite()) {
            return Err(PickError::Invalid);
        }
        // Widen the bounds by one cell to cover subtraction rounding at exact edges.
        let [x0, y0] = cell_of(pixel.map(|v| v - self.radius), self.dims, self.cell)
            .map(|v| v.saturating_sub(1));
        let [x1, y1] = cell_of(pixel.map(|v| v + self.radius), self.dims, self.cell);
        let end_x = (x1 + 1).min(self.dims[0] - 1);
        let slices = || {
            (y0..=(y1 + 1).min(self.dims[1] - 1)).map(|y| {
                let row = y * self.dims[0];
                &self.points[self.offsets[row + x0]..self.offsets[row + end_x + 1]]
            })
        };
        let mut hits = Vec::new();
        for p in slices()
            .flatten()
            .copied()
            .filter(|&p| hit(p, pixel, self.radius))
        {
            // Prevent doubling from exceeding the admitted worst-case capacity.
            if hits.len() == hits.capacity() {
                let extra = (hits.capacity().max(4)).min(self.points.len() - hits.len());
                hits.reserve_exact(extra);
            }
            hits.push((p.rank, p.id));
        }
        Ok(ordered_ids(hits))
    }
}
