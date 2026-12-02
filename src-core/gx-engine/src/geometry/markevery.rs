//! Native Line2D marker selection, including display-distance sampling.

/// Sampling declaration, independent of Python containers and object identity.
#[derive(Debug, Clone, Copy)]
pub enum MarkEvery<'a> {
    /// Every finite source vertex.
    All,
    /// Python slice semantics, including negative steps and omitted endpoints.
    Slice {
        /// Inclusive start; None selects the direction-dependent default.
        start: Option<i64>,
        /// Exclusive stop; None selects the direction-dependent default.
        stop: Option<i64>,
        /// Nonzero signed stride.
        step: i64,
    },
    /// Explicit indices; negative indices count from the end, repeats survive.
    Indices(&'a [i64]),
    /// Boolean selection with exactly one entry per source vertex.
    Mask(&'a [bool]),
    /// Distance along the finite path in multiples of the Axes diagonal.
    Distance {
        /// First theoretical marker offset, which may be negative.
        start: f64,
        /// Positive spacing in Axes-diagonal units.
        step: f64,
    },
}

/// Invalid sampling input or unrepresentable geometry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkerSelectionError {
    /// A slice stride is zero, or distance parameters are invalid.
    Step,
    /// Explicit index is outside the source array.
    Index,
    /// Boolean mask length differs from the source length.
    MaskLength,
    /// Display transform/diagonal or cumulative distance is nonfinite.
    Display,
    /// Candidate/result allocation cannot be represented or reserved.
    Allocation,
}

impl std::fmt::Display for MarkerSelectionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "native marker selection: {self:?}")
    }
}
impl std::error::Error for MarkerSelectionError {}

/// Return source indices in the same order as the supported Line2D adapter.
/// `points` are native scale-transformed coordinates before the final affine;
/// `affine` is `[a,b,c,d,e,f]` for `(a*x+c*y+e, b*x+d*y+f)`.
/// Only distance sampling depends on the current display transform/viewport.
pub fn select_markers(
    points: &[[f64; 2]],
    selection: MarkEvery<'_>,
    affine: [f64; 6],
    axes_size: [f64; 2],
) -> Result<Vec<usize>, MarkerSelectionError> {
    if let MarkEvery::Distance { start, step } = selection {
        return distance_selection(points, start, step, affine, axes_size);
    }
    let mut result = Vec::new();
    let capacity = match selection {
        MarkEvery::Indices(indices) => indices.len(),
        _ => points.len(),
    };
    result
        .try_reserve(capacity)
        .map_err(|_| MarkerSelectionError::Allocation)?;
    let finite = |index: usize| points[index].into_iter().all(f64::is_finite);
    match selection {
        MarkEvery::All => result.extend((0..points.len()).filter(|&index| finite(index))),
        MarkEvery::Mask(mask) => {
            if mask.len() != points.len() {
                return Err(MarkerSelectionError::MaskLength);
            }
            result.extend(
                mask.iter()
                    .enumerate()
                    .filter_map(|(index, &keep)| (keep && finite(index)).then_some(index)),
            );
        }
        MarkEvery::Indices(indices) => {
            for &index in indices {
                let index = if index < 0 {
                    points.len() as i128 + i128::from(index)
                } else {
                    i128::from(index)
                };
                if index < 0 || index >= points.len() as i128 {
                    return Err(MarkerSelectionError::Index);
                }
                if finite(index as usize) {
                    result.push(index as usize);
                }
            }
        }
        MarkEvery::Slice { start, stop, step } => {
            if step == 0 {
                return Err(MarkerSelectionError::Step);
            }
            let size = points.len() as i128;
            let backwards = step < 0;
            let normalize = |value: i64| {
                let value = i128::from(value);
                let value = if value < 0 { value + size } else { value };
                if backwards {
                    value.clamp(-1, size - 1)
                } else {
                    value.clamp(0, size)
                }
            };
            let mut index = start.map_or(if backwards { size - 1 } else { 0 }, normalize);
            let end = stop.map_or(if backwards { -1 } else { size }, normalize);
            while if backwards { index > end } else { index < end } {
                if finite(index as usize) {
                    result.push(index as usize);
                }
                index += i128::from(step);
            }
        }
        MarkEvery::Distance { start, step } => {
            return distance_selection(points, start, step, affine, axes_size);
        }
    }
    Ok(result)
}

fn distance_selection(
    points: &[[f64; 2]],
    start: f64,
    step: f64,
    affine: [f64; 6],
    axes_size: [f64; 2],
) -> Result<Vec<usize>, MarkerSelectionError> {
    if !start.is_finite() || !step.is_finite() || step <= 0.0 {
        return Err(MarkerSelectionError::Step);
    }
    if !affine.into_iter().chain(axes_size).all(f64::is_finite) {
        return Err(MarkerSelectionError::Display);
    }
    let scale = axes_size[0].hypot(axes_size[1]);
    let first = start * scale;
    let spacing = step * scale;
    if !first.is_finite() || !spacing.is_finite() || spacing <= 0.0 {
        return Err(MarkerSelectionError::Display);
    }
    let mut source = Vec::new();
    let mut distances = Vec::new();
    source
        .try_reserve(points.len())
        .map_err(|_| MarkerSelectionError::Allocation)?;
    distances
        .try_reserve(points.len())
        .map_err(|_| MarkerSelectionError::Allocation)?;
    let mut previous: Option<[f64; 2]> = None;
    let mut total = 0.0;
    let [a, b, c, d, e, f] = affine;
    for (index, &[x, y]) in points.iter().enumerate() {
        if !x.is_finite() || !y.is_finite() {
            continue;
        }
        let display = [a * x + c * y + e, b * x + d * y + f];
        if !display.into_iter().all(f64::is_finite) {
            return Err(MarkerSelectionError::Display);
        }
        if let Some(prior) = previous {
            total += (display[0] - prior[0]).hypot(display[1] - prior[1]);
        }
        if !total.is_finite() {
            return Err(MarkerSelectionError::Display);
        }
        previous = Some(display);
        source.push(index);
        distances.push(total);
    }
    // Upstream's finite path has no usable distance when empty or all coincident.
    if total == 0.0 {
        return Ok(Vec::new());
    }
    let mut candidates = Vec::new();
    candidates
        .try_reserve(
            source
                .len()
                .checked_mul(2)
                .ok_or(MarkerSelectionError::Allocation)?,
        )
        .map_err(|_| MarkerSelectionError::Allocation)?;
    for &distance in &distances {
        let before = distance - (distance - first).rem_euclid(spacing);
        for candidate in [before, before + spacing] {
            if candidate >= first && candidate < total {
                candidates.push(candidate);
            }
        }
    }
    candidates.sort_unstable_by(f64::total_cmp);
    candidates.dedup();
    let mut selected = Vec::new();
    selected
        .try_reserve(source.len())
        .map_err(|_| MarkerSelectionError::Allocation)?;
    for candidate in candidates {
        let right = distances
            .partition_point(|&distance| distance < candidate)
            .min(distances.len() - 1);
        let left = right.saturating_sub(1);
        let closest = if (distances[right] - candidate).abs() < (candidate - distances[left]).abs()
        {
            right
        } else {
            left
        };
        let earliest = distances.partition_point(|&distance| distance < distances[closest]);
        let index = source[earliest];
        if selected.last() != Some(&index) {
            selected.push(index);
        }
    }
    Ok(selected)
}

#[cfg(test)]
mod tests;
