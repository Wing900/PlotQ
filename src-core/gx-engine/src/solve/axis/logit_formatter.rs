//! Probability labels and minor-label selection, independent of Python state.
use super::{AxisError, TickBudget};

/// Explicit declarations for the builtin probability formatter.
#[derive(Clone, Debug)]
pub struct LogitFormatter<'a> {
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
fn decade(x: f64) -> bool {
    if !x.is_finite() {
        return false;
    }
    if x == 0.0 {
        return true;
    }
    let log = x.abs().ln() / 10.0_f64.ln();
    (log - log.round_ties_even()).abs() <= 1e-8 + 1e-7 * log.round_ties_even().abs()
}
impl LogitFormatter<'_> {
    /// Solve labels and minor selection from explicit locations.
    pub fn format(&self, locations: &[f64], budget: TickBudget) -> Result<LogitLabels, AxisError> {
        budget.check::<String>(locations.len() as u128, "logit labels")?;
        let mut labelled = Vec::new();
        if self.minor
            && !locations.iter().all(|&x| {
                decade(x)
                    || decade(1.0 - x)
                    || (close_integer(2.0 * x) && (2.0 * x).round_ties_even() == 1.0)
            })
            && locations.len() < self.minor_threshold
        {
            if locations.len() < self.minor_number {
                labelled.extend_from_slice(locations);
            } else {
                let logit: Vec<_> = locations.iter().map(|x| -(1.0 / x - 1.0).ln()).collect();
                let diff: Vec<_> = logit.windows(2).map(|w| w[1] - w[0]).collect();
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
            .map(|&x| {
                if (self.minor && !labelled.contains(&x)) || x <= 0.0 || x >= 1.0 {
                    return Ok(String::new());
                }
                let body = if close_integer(2.0 * x) && (2.0 * x).round_ties_even() == 1.0 {
                    self.one_half.to_owned()
                } else if x < 0.5 && decade(x) {
                    format!("10^{{{:.0}}}", x.log10().round_ties_even())
                } else if x > 0.5 && decade(1.0 - x) {
                    self.complement(&format!(
                        "10^{{{:.0}}}",
                        (1.0 - x).log10().round_ties_even()
                    ))
                } else if x < 0.1 {
                    value(x, locations, true)?
                } else if x > 0.9 {
                    let complement: Vec<_> = locations.iter().map(|v| 1.0 - v).collect();
                    self.complement(&value(1.0 - x, &complement, true)?)
                } else {
                    value(x, locations, false)?
                };
                Ok(format!("$\\mathdefault{{{body}}}$"))
            })
            .collect::<Result<_, AxisError>>()?;
        Ok(LogitLabels { labels, labelled })
    }
    fn complement(&self, text: &str) -> String {
        if self.use_overline {
            format!("\\overline{{{text}}}")
        } else {
            format!("1-{text}")
        }
    }
}
fn value(x: f64, locations: &[f64], scientific: bool) -> Result<String, AxisError> {
    let exponent = if scientific {
        x.log10().floor() as i32
    } else {
        0
    };
    let minimum = if scientific { 0.0 } else { 1.0 };
    let precision = if locations.len() < 2 {
        minimum
    } else {
        let mut distances: Vec<_> = locations.iter().map(|v| (v - x).abs()).collect();
        distances.sort_by(f64::total_cmp);
        let p = -distances[1].log10() + f64::from(exponent);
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
    let number = x * 10.0_f64.powf(-f64::from(exponent));
    let mantissa = format!("{number:.precision$}");
    Ok(if scientific {
        format!("{mantissa}\\cdot10^{{{exponent}}}")
    } else {
        mantissa
    })
}
