//! Colormap table construction from declarations, independent of Python and GPU.
mod evaluate;
pub mod stages;
pub mod value_stages;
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
    Ok(evaluate::positions(count, gamma)?
        .values
        .iter()
        .map(|v| v.float())
        .collect())
}

fn channel(count: usize, gamma: f64, channel: &Channel) -> Result<Vec<f64>, ColorError> {
    evaluate::channel(count, gamma, channel)
}

/// Update sentinels in standard order, retaining empty-table alias behavior.
pub fn update_extremes(rows: &mut [[f64; 4]], extremes: Extremes) -> Result<(), ColorError> {
    let count = rows.len().checked_sub(3).ok_or(ColorError::LutShape)?;
    rows[count] = extremes.under.unwrap_or(rows[0]);
    rows[count + 1] = extremes.over.unwrap_or(
        rows[if count == 0 {
            rows.len() - 1
        } else {
            count - 1
        }],
    );
    rows[count + 2] = extremes.bad.unwrap_or([0.; 4]);
    Ok(())
}

fn finish(mut rows: Vec<[f64; 4]>, extremes: Option<Extremes>) -> Result<ColorLut, ColorError> {
    if let Some(extremes) = extremes {
        update_extremes(&mut rows, extremes)?;
    }
    ColorLut::new(rows)
}

fn blank(count: usize, fill: f64) -> Result<Vec<[f64; 4]>, ColorError> {
    let size = count.checked_add(3).ok_or(ColorError::Capacity)?;
    allocate_rows(size, fill)
}

fn allocate_rows(size: usize, fill: f64) -> Result<Vec<[f64; 4]>, ColorError> {
    let mut rows = Vec::new();
    rows.try_reserve_exact(size)
        .map_err(|_| ColorError::Capacity)?;
    rows.resize(size, [fill; 4]);
    Ok(rows)
}

/// Build a ListedColormap from parsed color declarations.
pub fn listed(
    count: usize,
    colors: &[[f64; 4]],
    extremes: Extremes,
) -> Result<ColorLut, ColorError> {
    listed_declaration(count, colors, Some(extremes))
}

/// A staged initializer may defer sentinel updates to an overridden callback.
pub fn listed_declaration(
    count: usize,
    colors: &[[f64; 4]],
    extremes: Option<Extremes>,
) -> Result<ColorLut, ColorError> {
    if colors.len() != 1 && colors.len() != count {
        return Err(ColorError::LutShape);
    }
    let mut rows = blank(count, 0.)?;
    for (i, row) in rows[..count].iter_mut().enumerate() {
        *row = colors[if colors.len() == 1 { 0 } else { i }];
    }
    finish(rows, extremes)
}

/// Native initialization transaction; channels are validated before later callbacks.
pub struct SegmentedBuilder {
    rows: Vec<[f64; 4]>,
    gamma: f64,
}
impl SegmentedBuilder {
    /// Allocate the standard local all-one LUT, including sentinel rows.
    pub fn new(count: usize, gamma: f64) -> Result<Self, ColorError> {
        Ok(Self {
            rows: blank(count, 1.)?,
            gamma,
        })
    }
    /// Allocate an explicitly declared physical shape before channel validation.
    /// This preserves the source initialization order for counts between -3 and -1.
    pub fn with_rows(rows: usize, gamma: f64) -> Result<Self, ColorError> {
        Ok(Self {
            rows: allocate_rows(rows, 1.)?,
            gamma,
        })
    }
    /// Resolve and store one channel while retaining the other declarations.
    pub fn set_channel(&mut self, index: usize, declaration: &Channel) -> Result<(), ColorError> {
        let count = self.rows.len().saturating_sub(3);
        self.set_channel_at(
            index,
            count,
            if index == 3 { 1. } else { self.gamma },
            declaration,
        )
    }
    /// Capture each channel's current size and gamma before its external callback.
    pub fn set_channel_at(
        &mut self,
        index: usize,
        count: usize,
        gamma: f64,
        declaration: &Channel,
    ) -> Result<(), ColorError> {
        if index >= 4 {
            return Err(ColorError::LutShape);
        }
        let values = channel(count, gamma, declaration)?;
        self.set_values(index, &values)
    }
    /// Number of regular rows captured when initialization allocated its local LUT.
    pub fn count(&self) -> usize {
        self.rows.len().saturating_sub(3)
    }
    /// Assign a completed native channel without recomputing its source arithmetic.
    pub fn set_values(&mut self, index: usize, values: &[f64]) -> Result<(), ColorError> {
        if index >= 4 {
            return Err(ColorError::LutShape);
        }
        let output_count = self.rows.len().saturating_sub(3);
        if values.len() != output_count && values.len() != 1 {
            return Err(ColorError::LutShape);
        }
        for (i, row) in self.rows[..output_count].iter_mut().enumerate() {
            row[index] = values[if values.len() == 1 { 0 } else { i }];
        }
        Ok(())
    }
    /// Publish the fully built LUT; optional sentinels preserve facade callback dispatch.
    pub fn finish(self, extremes: Option<Extremes>) -> Result<ColorLut, ColorError> {
        finish(self.rows, extremes)
    }
}

/// Build a segmented colormap. RGB uses gamma; alpha remains linear.
pub fn segmented(
    count: usize,
    gamma: f64,
    channels: &[Channel; 4],
    extremes: Extremes,
) -> Result<ColorLut, ColorError> {
    let mut builder = SegmentedBuilder::new(count, gamma)?;
    for (index, channel) in channels.iter().enumerate() {
        builder.set_channel(index, channel)?;
    }
    builder.finish(Some(extremes))
}
