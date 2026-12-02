//! Colormap table construction from declarations, independent of Python and GPU.
use super::{ColorError, ColorLut, Precision};

/// Explicit sentinel colors; absent under/over entries inherit the end stops.
#[derive(Clone, Copy, Debug, Default)]
pub struct Extremes {
    /// Invalid-data color; default is transparent black.
    pub bad: Option<[f64; 4]>,
    /// Color below the regular domain.
    pub under: Option<[f64; 4]>,
    /// Color above the regular domain.
    pub over: Option<[f64; 4]>,
}

/// Segment declarations or explicitly evaluated external callback samples.
#[derive(Clone, Debug)]
pub enum Channel {
    /// Monotone (x, left y, right y) breakpoints, including x=0 and x=1.
    Segments {
        /// Breakpoint values promoted losslessly from their declared storage.
        points: Vec<[f64; 3]>,
        /// Storage precision for segment differences and x scaling.
        precision: Precision,
    },
    /// External callable evaluated at the native gamma-adjusted sample positions.
    Samples(Vec<f64>),
}

/// NumPy linspace-equivalent sample positions, with an exact final endpoint.
pub fn sample_positions(count: usize, gamma: f64) -> Result<Vec<f64>, ColorError> {
    if count == 0 {
        return Err(ColorError::LutShape);
    }
    let mut positions = Vec::new();
    positions
        .try_reserve_exact(count)
        .map_err(|_| ColorError::Capacity)?;
    let step = if count > 1 {
        1. / (count - 1) as f64
    } else {
        0.
    };
    for i in 0..count {
        let value = if count > 1 && i + 1 == count {
            1.
        } else {
            i as f64 * step
        };
        positions.push(value.powf(gamma));
    }
    Ok(positions)
}

fn channel(count: usize, gamma: f64, channel: &Channel) -> Result<Vec<f64>, ColorError> {
    let clip = |v: f64| v.clamp(0., 1.);
    match channel {
        Channel::Samples(values) => {
            if values.len() != count && values.len() != 1 {
                return Err(ColorError::LutShape);
            }
            Ok((0..count)
                .map(|i| clip(values[if values.len() == 1 { 0 } else { i }]))
                .collect())
        }
        Channel::Segments { points, precision } => {
            if points.is_empty()
                || points[0][0] != 0.
                || points[points.len() - 1][0] != 1.
                || points.windows(2).any(|pair| pair[0][0] > pair[1][0])
            {
                return Err(ColorError::LutShape);
            }
            if count == 1 {
                return Ok(vec![clip(points[points.len() - 1][1])]);
            }
            let positions = sample_positions(count, gamma)?;
            let extent = (count - 1) as f64;
            let position_of =
                |point: &[f64; 3]| precision.round(point[0] * precision.round(extent));
            let mut values = Vec::new();
            values
                .try_reserve_exact(count)
                .map_err(|_| ColorError::Capacity)?;
            for (i, position) in positions.into_iter().enumerate() {
                let value = if i == 0 {
                    points[0][2]
                } else if i + 1 == count {
                    points[points.len() - 1][1]
                } else {
                    let x = extent * position;
                    let right = points.partition_point(|point| position_of(point) < x);
                    if right == 0 || right >= points.len() {
                        return Err(ColorError::LutShape);
                    }
                    let a = points[right - 1];
                    let b = points[right];
                    let distance =
                        (x - position_of(&a)) / precision.round(position_of(&b) - position_of(&a));
                    distance * precision.round(b[1] - a[2]) + a[2]
                };
                values.push(clip(value));
            }
            Ok(values)
        }
    }
}

fn finish(mut rows: Vec<[f64; 4]>, extremes: Extremes) -> Result<ColorLut, ColorError> {
    let first = *rows.first().ok_or(ColorError::LutShape)?;
    let last = *rows.last().ok_or(ColorError::LutShape)?;
    rows.try_reserve_exact(3)
        .map_err(|_| ColorError::Capacity)?;
    rows.push(extremes.under.unwrap_or(first));
    rows.push(extremes.over.unwrap_or(last));
    rows.push(extremes.bad.unwrap_or([0.; 4]));
    ColorLut::new(rows)
}

/// Build a ListedColormap from parsed color declarations.
pub fn listed(
    count: usize,
    colors: &[[f64; 4]],
    extremes: Extremes,
) -> Result<ColorLut, ColorError> {
    if count == 0 || (colors.len() != 1 && colors.len() != count) {
        return Err(ColorError::LutShape);
    }
    let mut rows = Vec::new();
    rows.try_reserve_exact(count)
        .map_err(|_| ColorError::Capacity)?;
    rows.extend((0..count).map(|i| colors[if colors.len() == 1 { 0 } else { i }]));
    finish(rows, extremes)
}

/// Build a segmented colormap. RGB uses gamma; alpha remains linear.
pub fn segmented(
    count: usize,
    gamma: f64,
    channels: &[Channel; 4],
    extremes: Extremes,
) -> Result<ColorLut, ColorError> {
    if count == 0 {
        return Err(ColorError::LutShape);
    }
    let red = channel(count, gamma, &channels[0])?;
    let green = channel(count, gamma, &channels[1])?;
    let blue = channel(count, gamma, &channels[2])?;
    let alpha = channel(count, 1., &channels[3])?;
    let mut rows = Vec::new();
    rows.try_reserve_exact(count)
        .map_err(|_| ColorError::Capacity)?;
    rows.extend((0..count).map(|i| [red[i], green[i], blue[i], alpha[i]]));
    finish(rows, extremes)
}
