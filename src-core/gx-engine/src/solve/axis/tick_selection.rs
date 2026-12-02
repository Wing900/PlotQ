//! Standard tick filtering over already transformed declarations.

/// Number of unique raw major positions, matching numpy.unique's NaN collapse.
pub fn unique_location_count(locations: &[f64]) -> usize {
    let mut sorted = locations.to_vec();
    let has_nan = sorted.iter().any(|x| x.is_nan());
    sorted.retain(|x| !x.is_nan());
    sorted.sort_by(f64::total_cmp);
    sorted.dedup_by(|a, b| a == b);
    sorted.len() + usize::from(has_nan)
}

/// Expand the directed transformed interval by Matplotlib's relative tolerance.
/// NaN and infinite endpoints retain ordinary IEEE comparison behavior.
pub fn contains_close(mut interval: [f64; 2], value: f64) -> bool {
    if interval[0] > interval[1] {
        interval.swap(0, 1);
    }
    let tolerance = (interval[1] - interval[0]) * 1e-10;
    interval[0] - tolerance <= value && value <= interval[1] + tolerance
}

/// Keep minor locations that do not overlap any transformed major location.
/// Infinite identical locations match, as in numpy.isclose(equal_nan=False).
/// Iteration uses constant auxiliary memory instead of a pairwise matrix.
pub fn distinct_minor_indices(minor: &[f64], major: &[f64], mut view: [f64; 2]) -> Vec<usize> {
    if view[0] > view[1] {
        view.swap(0, 1);
    }
    let tolerance = (view[1] - view[0]) * 1e-5;
    minor
        .iter()
        .enumerate()
        .filter_map(|(index, &value)| {
            let duplicate = major.iter().any(|&other| {
                value == other || (other.is_finite() && (value - other).abs() <= tolerance)
            });
            (!duplicate).then_some(index)
        })
        .collect()
}

/// Standard 3D automargin adjustment before scale transformation.
pub fn draw_interval(mut view: [f64; 2], automargin3d: bool) -> [f64; 2] {
    if view[0] > view[1] {
        view.swap(0, 1);
    }
    if automargin3d {
        let delta = view[1] - view[0];
        view[1] -= delta * 0.019965277777777776;
        view[0] += delta * 0.019965277777777776;
    }
    view
}
