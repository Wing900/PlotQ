//! Probability labels and minor-label selection, independent of Python state.
use super::{AxisError, TickBudget};

/// Explicit declarations for the builtin probability formatter.
#[derive(Clone, Debug)]
pub struct LogitFormatter<'a> {
    /// Precision of input values and their intermediate arithmetic.
    pub precision: crate::numeric::Precision,
    /// Render complements using an overline.
    pub use_overline: bool,
    /// MathText body for one half.
    pub one_half: &'a str,
    /// Select labels for minor locations.
    pub minor: bool,
    /// Only select minor labels below this location count.
    pub minor_threshold: usize,
    /// Number of best spaced minor locations to select.
    pub minor_number: usize,
}

/// Labels and the selected minor locations to publish to the standard owner.
#[derive(Clone, Debug)]
pub struct LogitLabels {
    /// Formatted strings in input order.
    pub labels: Vec<String>,
    /// Minor locations selected by spacing.
    pub labelled: Vec<f64>,
}

fn close_integer(x: f64) -> bool {
    let rounded = x.round_ties_even();
    (x - rounded).abs() <= 1e-9 * x.abs().max(rounded.abs())
}
fn decade(x: f64, precision: crate::numeric::Precision) -> bool {
    if !x.is_finite() {
        return false;
    }
    if x == 0.0 {
        return true;
    }
    let log = precision.ln(x.abs()) / 10.0_f64.ln();
    (log - log.round_ties_even()).abs() <= 1e-8 + 1e-7 * log.round_ties_even().abs()
}
impl LogitFormatter<'_> {
    /// Solve labels and minor selection from explicit locations.
    pub fn format(&self, locations: &[f64], budget: TickBudget) -> Result<LogitLabels, AxisError> {
        budget.check::<String>(locations.len() as u128, "logit labels")?;
        let mut labelled = Vec::new();
        if self.minor
            && !locations.iter().all(|&x| {
                decade(x, self.precision)
                    || decade(self.precision.round(1.0 - x), self.precision)
                    || (close_integer(2.0 * x) && (2.0 * x).round_ties_even() == 1.0)
            })
            && locations.len() < self.minor_threshold
        {
            if locations.len() < self.minor_number {
                labelled.extend_from_slice(locations);
            } else {
                let logit: Vec<_> = locations
                    .iter()
                    .map(|x| {
                        -self
                            .precision
                            .ln(self.precision.round(self.precision.round(1.0 / x) - 1.0))
                    })
                    .collect();
                let diff: Vec<_> = logit
                    .windows(2)
                    .map(|w| self.precision.round(w[1] - w[0]))
                    .collect();
                let mut indices: Vec<_> = (0..locations.len()).collect();
                let key = |i: usize| {
                    let left = i.checked_sub(1).map(|j| diff[j]);
                    let right = diff.get(i).copied();
                    (
                        left.unwrap_or(f64::INFINITY)
                            .min(right.unwrap_or(f64::INFINITY)),
                        left.unwrap_or(0.0) + right.unwrap_or(0.0),
                    )
                };
                indices.sort_by(|&a, &b| {
                    let (a0, a1) = key(a);
                    let (b0, b1) = key(b);
                    a0.total_cmp(&b0).then_with(|| a1.total_cmp(&b1))
                });
                // Python [-0:] selects the entire sequence.
                let start = if self.minor_number == 0 {
                    0
                } else {
                    indices.len().saturating_sub(self.minor_number)
                };
                labelled.extend(indices[start..].iter().map(|&i| locations[i]));
            }
        }
        let labels = locations
            .iter()
            .map(|&x| self.format_published(x, locations, &labelled))
            .collect::<Result<_, AxisError>>()?;
        Ok(LogitLabels { labels, labelled })
    }
    /// Render a single value using the current locations and selected minor labels.
    /// No label selection or state publication occurs here.
    pub fn format_published(
        &self,
        x: f64,
        locations: &[f64],
        labelled: &[f64],
    ) -> Result<String, AxisError> {
        if (self.minor && !labelled.contains(&x)) || x <= 0.0 || x >= 1.0 {
            return Ok(String::new());
        }
        let body = if close_integer(2.0 * x) && (2.0 * x).round_ties_even() == 1.0 {
            self.one_half.to_owned()
        } else if x < 0.5 && decade(x, self.precision) {
            format!("10^{{{:.0}}}", x.log10().round_ties_even())
        } else if x > 0.5 && decade(self.precision.round(1.0 - x), self.precision) {
            self.complement(&format!(
                "10^{{{:.0}}}",
                (1.0 - x).log10().round_ties_even()
            ))
        } else if x < self.precision.round(0.1) {
            value(x, locations, true, self.precision)?
        } else if x > self.precision.round(0.9) {
            let complement: Vec<_> = locations
                .iter()
                .map(|v| self.precision.round(1.0 - v))
                .collect();
            self.complement(&value(
                self.precision.round(1.0 - x),
                &complement,
                true,
                self.precision,
            )?)
        } else {
            value(x, locations, false, self.precision)?
        };
        Ok(format!("$\\mathdefault{{{body}}}$"))
    }
    fn complement(&self, text: &str) -> String {
        if self.use_overline {
            format!("\\overline{{{text}}}")
        } else {
            format!("1-{text}")
        }
    }
}
fn value(
    x: f64,
    locations: &[f64],
    scientific: bool,
    storage: crate::numeric::Precision,
) -> Result<String, AxisError> {
    let exponent = if scientific {
        storage.log10(x).floor() as i32
    } else {
        0
    };
    let minimum = if scientific { 0.0 } else { 1.0 };
    let precision = if locations.len() < 2 {
        minimum
    } else {
        let mut distances: Vec<_> = locations
            .iter()
            .map(|v| storage.round(v - x).abs())
            .collect();
        distances.sort_by(f64::total_cmp);
        let p = storage.round(-storage.log10(distances[1]) + f64::from(exponent));
        if !p.is_finite() {
            return Err(AxisError::NumericLimit {
                operation: "logit label precision",
            });
        }
        (if close_integer(p) {
            p.round_ties_even()
        } else {
            p.ceil()
        })
        .max(minimum)
    } as usize;
    let number = storage.round(x * storage.round(10.0_f64.powf(-f64::from(exponent))));
    let mantissa = format!("{number:.precision$}");
    Ok(if scientific {
        format!("{mantissa}\\cdot10^{{{exponent}}}")
    } else {
        mantissa
    })
}
