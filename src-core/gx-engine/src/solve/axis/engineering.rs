//! Engineering prefix labels reuse scalar offset and precision selection.
use super::{AxisError, AxisRange, OffsetMode, ScalarFormatter, TickBudget};

#[derive(Clone, Debug)]
/// SI engineering formatter with explicit presentation and offset declarations.
pub struct EngineeringFormatter<'a> {
    /// Unit appended to the SI prefix.
    pub unit: &'a str,
    /// Separator before prefix and unit.
    pub separator: &'a str,
    /// Fixed fractional precision; None uses six significant digits.
    pub places: Option<usize>,
    /// Wrap numeric components in math syntax.
    pub math_text: bool,
    /// Replace ASCII minus with U+2212.
    pub unicode_minus: bool,
    /// Additive offset policy.
    pub offset_mode: OffsetMode,
    /// Digits saved before choosing an automatic offset.
    pub offset_threshold: usize,
}
#[derive(Clone, Debug)]
/// Engineering labels and standard formatter state.
pub struct EngineeringLabels {
    /// Labels in input order.
    pub labels: Vec<String>,
    /// Axis edge offset string.
    pub offset: String,
    /// Numeric additive offset.
    pub offset_value: f64,
    /// Engineering exponent in multiples of three.
    pub order_of_magnitude: i32,
    /// Precision of scaled scalar labels.
    pub decimals: usize,
}
impl EngineeringFormatter<'_> {
    /// Format one finite value with its own engineering prefix.
    pub fn format_data(&self, value: f64) -> Result<String, AxisError> {
        if !value.is_finite() {
            return Err(AxisError::NumericLimit {
                operation: "engineering magnitude",
            });
        }
        let value = if value == 0.0 { 0.0 } else { value };
        let mut exponent = if value == 0.0 {
            0
        } else {
            ((value.abs().log10() / 3.0).floor() * 3.0) as i32
        }
        .clamp(-30, 30);
        let mut mantissa = value / 10.0_f64.powf(f64::from(exponent));
        let render = |v: f64| match self.places {
            Some(p) => format!("{v:.p$}"),
            None => super::log::general_six(v),
        };
        if render(mantissa).parse::<f64>().unwrap_or(0.0).abs() >= 1000.0 && exponent < 30 {
            mantissa /= 1000.0;
            exponent += 3;
        }
        const PREFIXES: [&str; 21] = [
            "q", "r", "y", "z", "a", "f", "p", "n", "µ", "m", "", "k", "M", "G", "T", "P", "E",
            "Z", "Y", "R", "Q",
        ];
        let prefix = PREFIXES[((exponent + 30) / 3) as usize];
        let suffix = if self.unit.is_empty() && prefix.is_empty() {
            String::new()
        } else {
            format!("{}{prefix}{}", self.separator, self.unit)
        };
        let number = render(mantissa);
        Ok(if self.math_text {
            format!("${number}${suffix}")
        } else {
            format!("{number}{suffix}")
        })
    }
    /// Solve labels and shared offset from locations and view.
    pub fn format(
        &self,
        locations: &[f64],
        view: AxisRange,
        budget: TickBudget,
    ) -> Result<EngineeringLabels, AxisError> {
        budget.check::<String>(locations.len() as u128, "engineering labels")?;
        let mut scalar = ScalarFormatter::new();
        scalar.set_unicode_minus(self.unicode_minus);
        scalar.set_offset_threshold(self.offset_threshold);
        scalar.set_use_offset(self.offset_mode)?;
        let offset = match self.offset_mode {
            OffsetMode::Disabled => 0.0,
            OffsetMode::Fixed(v) => v,
            OffsetMode::Auto => {
                if scalar.compute_offset(locations, view)? == 0.0 {
                    0.0
                } else {
                    // Python round(x, 3) rounds the binary input directly.
                    format!("{:.3}", (view.min() + view.max()) / 2.0)
                        .parse()
                        .map_err(|_| AxisError::NumericLimit {
                            operation: "engineering offset",
                        })?
                }
            }
        };
        let order = if locations.is_empty() {
            0
        } else {
            if view.span() <= 0.0 {
                return Err(AxisError::NumericLimit {
                    operation: "engineering span",
                });
            }
            (view.span().ln() / 1000.0_f64.ln()).floor() as i32 * 3
        };
        let (mut labels, decimals) = if locations.is_empty() {
            (Vec::new(), 0)
        } else {
            scalar.format_labels(locations, view, offset, order)?
        };
        if offset == 0.0 {
            labels = locations
                .iter()
                .map(|&x| self.format_data(x).map(|s| self.fix_minus(s)))
                .collect::<Result<_, _>>()?;
        } else if self.math_text {
            for label in &mut labels {
                *label = format!("$\\mathdefault{{{label}}}$");
            }
        }
        let text = if locations.is_empty() {
            String::new()
        } else {
            self.present_offset(offset, order)?
        };
        Ok(EngineeringLabels {
            labels,
            offset: text,
            offset_value: offset,
            order_of_magnitude: order,
            decimals,
        })
    }
    /// Render offset text from standard state without selecting a new offset.
    pub fn present_offset(&self, offset: f64, order: i32) -> Result<String, AxisError> {
        if offset == 0.0 {
            return Ok(String::new());
        }
        let addition = format!(
            "{}{}",
            if offset > 0.0 { "+" } else { "" },
            self.format_data(offset)?
        );
        let scale = self.format_data(10.0_f64.powf(f64::from(order)))?;
        Ok(self.fix_minus(if self.math_text {
            format!("$\\times{scale}{addition}$")
        } else {
            format!("{scale}{addition}")
        }))
    }
    fn fix_minus(&self, text: String) -> String {
        if self.unicode_minus {
            text.replace('-', "−")
        } else {
            text
        }
    }
}
