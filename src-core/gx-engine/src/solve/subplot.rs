//! GridSpec cell geometry, reusable for subplot spans, mosaics and nested grids.

use super::{AxisError, aspect::AxesBox};

/// A declared grid inside a figure-relative parent rectangle.
#[derive(Debug, Clone, Copy)]
pub struct GridRequest<'a> {
    /// Figure subplot bounds, or the parent SubplotSpec rectangle.
    pub bounds: AxesBox,
    /// Row weights ordered from top to bottom.
    pub row_ratios: &'a [f64],
    /// Column weights ordered from left to right.
    pub column_ratios: &'a [f64],
    /// Horizontal gap as a fraction of average cell width.
    pub wspace: f64,
    /// Vertical gap as a fraction of average cell height.
    pub hspace: f64,
}

/// Resident grid intervals; geometry depends on layout declarations only.
#[derive(Debug, Clone, PartialEq)]
pub struct GridSolution {
    rows: Vec<[f64; 2]>,
    columns: Vec<[f64; 2]>,
}

impl GridSolution {
    /// Resolve a half-open row/column span to its rectangle.
    /// Rectangular mosaic entries use this same operation; overlapping spans
    /// are permitted because painter order belongs to Figure composition.
    pub fn span(
        &self,
        rows: std::ops::Range<usize>,
        columns: std::ops::Range<usize>,
    ) -> Result<AxesBox, AxisError> {
        if rows.start >= rows.end
            || rows.end > self.rows.len()
            || columns.start >= columns.end
            || columns.end > self.columns.len()
        {
            return Err(AxisError::InvalidParameter {
                name: "subplot span",
            });
        }
        let bottom = self.rows[rows.end - 1][0];
        let top = self.rows[rows.start][1];
        let left = self.columns[columns.start][0];
        let right = self.columns[columns.end - 1][1];
        Ok(AxesBox {
            left,
            bottom,
            width: right - left,
            height: top - bottom,
        })
    }

    /// Row intervals as bottom/top pairs in top-to-bottom order.
    pub fn rows(&self) -> &[[f64; 2]] {
        &self.rows
    }

    /// Column intervals as left/right pairs.
    pub fn columns(&self) -> &[[f64; 2]] {
        &self.columns
    }
}

/// Compute weighted row/column positions using the GridSpec spacing contract.
pub fn solve_grid(request: GridRequest<'_>) -> Result<GridSolution, AxisError> {
    let b = request.bounds;
    if ![
        b.left,
        b.bottom,
        b.width,
        b.height,
        request.wspace,
        request.hspace,
    ]
    .iter()
    .all(|v| v.is_finite())
        || b.width <= 0.0
        || b.height <= 0.0
    {
        return Err(AxisError::InvalidParameter {
            name: "grid bounds",
        });
    }
    let columns = intervals(request.column_ratios, b.width, request.wspace)?
        .into_iter()
        .map(|[low, high]| [b.left + low, b.left + high])
        .collect();
    let top = b.bottom + b.height;
    let rows = intervals(request.row_ratios, b.height, request.hspace)?
        .into_iter()
        .map(|[low, high]| [top - high, top - low])
        .collect();
    Ok(GridSolution { rows, columns })
}

fn intervals(ratios: &[f64], size: f64, spacing: f64) -> Result<Vec<[f64; 2]>, AxisError> {
    if ratios.is_empty() || ratios.iter().any(|r| !r.is_finite() || *r < 0.0) {
        return Err(AxisError::InvalidParameter {
            name: "grid ratios",
        });
    }
    let total: f64 = ratios.iter().sum();
    let count = ratios.len() as f64;
    let denominator = count + spacing * (count - 1.0);
    if total <= 0.0 || !total.is_finite() || denominator <= 0.0 || !denominator.is_finite() {
        return Err(AxisError::InvalidParameter {
            name: "grid spacing or ratio sum",
        });
    }
    let cell = size / denominator;
    let gap = spacing * cell;
    let norm = cell * count / total;
    let mut cursor = 0.0;
    let mut result = Vec::with_capacity(ratios.len());
    for (index, ratio) in ratios.iter().enumerate() {
        if index != 0 {
            cursor += gap;
        }
        let low = cursor;
        cursor += ratio * norm;
        if !cursor.is_finite() {
            return Err(AxisError::NumericLimit {
                operation: "grid position",
            });
        }
        result.push([low, cursor]);
    }
    Ok(result)
}
