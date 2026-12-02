use super::{AxisError, AxisRange, MAX_POWER_OF_TEN, MIN_POWER_OF_TEN, power_of_ten};

/// Maximum number of fractional digits emitted in one label.
pub(crate) const MAX_FORMAT_DECIMALS: i32 = 100;

/// Offset selection for [`ScalarFormatter`].
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum OffsetMode {
    /// Never separate an additive offset.
    Disabled,
    /// Use an offset when it removes enough leading digits.
    #[default]
    Auto,
    /// Force a finite additive offset.
    Fixed(f64),
}

/// Axis-level formatter output.
///
/// `labels` are already scaled by the common offset and power of ten.
/// `offset` is the text that belongs at the axis edge, while
/// `order_of_magnitude` and `offset_value` expose the numeric decomposition for
/// layout and diagnostics.
#[derive(Debug, Clone, PartialEq)]
pub struct FormattedTicks {
    labels: Vec<String>,
    offset: String,
    offset_value: f64,
    order_of_magnitude: i32,
    decimals: usize,
}

impl FormattedTicks {
    /// Labels in the same order as the input locations.
    pub fn labels(&self) -> &[String] {
        &self.labels
    }

    /// Axis-edge offset/scientific-notation text, possibly empty.
    pub fn offset(&self) -> &str {
        &self.offset
    }

    /// Additive offset removed from each label, or zero.
    pub fn offset_value(&self) -> f64 {
        self.offset_value
    }

    /// Power of ten removed from each label, or zero.
    pub fn order_of_magnitude(&self) -> i32 {
        self.order_of_magnitude
    }

    /// Number of fractional digits used by the labels.
    pub fn decimals(&self) -> usize {
        self.decimals
    }

    fn empty() -> Self {
        Self {
            labels: Vec::new(),
            offset: String::new(),
            offset_value: 0.0,
            order_of_magnitude: 0,
            decimals: 0,
        }
    }
}

/// Plain-text subset of Matplotlib's `ScalarFormatter`.
///
/// The formatter implements automatic/fixed additive offsets, scientific
/// notation selected by `power_limits`, shared decimal precision and the
/// Unicode-minus switch. It does not implement MathText, TeX, locale-aware
/// formatting or `axes.formatter.min_exponent`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScalarFormatter {
    precision: crate::numeric::Precision,
    weak_view: bool,
    use_offset: OffsetMode,
    scientific: bool,
    power_limits: (i32, i32),
    offset_threshold: usize,
    pub(super) unicode_minus: bool,
}

impl ScalarFormatter {
    /// Create a formatter with Matplotlib's non-classic defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set source array precision used by NumPy-compatible scalar arithmetic.
    pub fn set_precision(&mut self, precision: crate::numeric::Precision) {
        self.precision = precision;
    }

    /// Preserve weak Python view scalars when the standard Axis declares them.
    pub fn set_weak_view(&mut self, weak: bool) {
        self.weak_view = weak;
    }

    /// Select automatic, disabled or forced additive-offset behavior.
    ///
    /// A forced offset must be finite. On validation failure the previous mode
    /// remains unchanged.
    pub fn set_use_offset(&mut self, mode: OffsetMode) -> Result<(), AxisError> {
        if let OffsetMode::Fixed(value) = mode
            && !value.is_finite()
        {
            return Err(AxisError::InvalidParameter { name: "offset" });
        }
        self.use_offset = mode;
        Ok(())
    }

    /// Enable or disable scientific notation.
    pub fn set_scientific(&mut self, scientific: bool) {
        self.scientific = scientific;
    }

    /// Set the exponent thresholds at which scientific notation is used.
    pub fn set_power_limits(&mut self, limits: (i32, i32)) {
        self.power_limits = limits;
    }

    /// Set how many leading digits an automatic offset must save.
    pub fn set_offset_threshold(&mut self, threshold: usize) {
        self.offset_threshold = threshold;
    }

    /// Choose U+2212 (true) or ASCII hyphen-minus (false) in labels.
    pub fn set_unicode_minus(&mut self, unicode_minus: bool) {
        self.unicode_minus = unicode_minus;
    }

    /// Format a complete set of locations against one view interval.
    ///
    /// Formatter state is recomputed from scratch, so the same value can be
    /// reused across axes and read concurrently. Empty input returns empty
    /// text. Non-finite locations are rejected.
    pub fn format(&self, locations: &[f64], view: AxisRange) -> Result<FormattedTicks, AxisError> {
        if locations.is_empty() {
            return Ok(FormattedTicks::empty());
        }
        for (index, location) in locations.iter().enumerate() {
            if !location.is_finite() {
                return Err(AxisError::NonFiniteTick { index });
            }
        }

        let offset = match self.use_offset {
            OffsetMode::Disabled => 0.0,
            OffsetMode::Auto => self.compute_offset(locations, view)?,
            OffsetMode::Fixed(value) => value,
        };
        let order_of_magnitude = self.order_of_magnitude(locations, view, offset)?;
        let (labels, decimals) = self.format_labels(locations, view, offset, order_of_magnitude)?;
        let offset_text = self.offset_text(offset, order_of_magnitude)?;

        Ok(FormattedTicks {
            labels,
            offset: offset_text,
            offset_value: offset,
            order_of_magnitude,
            decimals,
        })
    }

    /// Solve numeric state and render with explicit locale/math declarations.
    pub fn format_presented(
        &self,
        locations: &[f64],
        view: AxisRange,
        presentation: &super::NumberPresentation<'_>,
    ) -> Result<FormattedTicks, AxisError> {
        let mut output = self.format(locations, view)?;
        output.labels = output
            .labels
            .iter()
            .map(|s| presentation.label(s))
            .collect();
        if !locations.is_empty() {
            output.offset =
                self.present_offset(output.offset_value, output.order_of_magnitude, presentation)?;
        }
        Ok(output)
    }

    pub(super) fn fix_minus(&self, text: String) -> String {
        if self.unicode_minus {
            text.replace('-', "−")
        } else {
            text
        }
    }

    pub(super) fn compute_offset(
        &self,
        locations: &[f64],
        view: AxisRange,
    ) -> Result<f64, AxisError> {
        let (vmin, vmax) = view.sorted();
        let (vmin, vmax) = if self.weak_view {
            (self.precision.round(vmin), self.precision.round(vmax))
        } else {
            (vmin, vmax)
        };
        let mut visible_min = f64::INFINITY;
        let mut visible_max = f64::NEG_INFINITY;
        let mut any = false;
        for &location in locations {
            if location >= vmin && location <= vmax {
                any = true;
                visible_min = visible_min.min(location);
                visible_max = visible_max.max(location);
            }
        }
        if !any || visible_min == visible_max || (visible_min <= 0.0 && visible_max >= 0.0) {
            return Ok(0.0);
        }

        let abs_min = visible_min.abs().min(visible_max.abs());
        let abs_max = visible_min.abs().max(visible_max.abs());
        let sign = if visible_min.is_sign_negative() {
            -1.0
        } else {
            1.0
        };

        let Some(differing) = find_differing_power(abs_min, abs_max) else {
            return Ok(0.0);
        };
        let mut oom = differing + 1;

        let needs_integer_boundary = match power_of_ten(oom) {
            Ok(scale) => (abs_max - abs_min) / scale <= 1e-2,
            Err(_) => true,
        };
        if needs_integer_boundary {
            let Some(second) = find_integer_boundary(abs_min, abs_max) else {
                return Ok(0.0);
            };
            oom = second + 1;
        }

        let scale = match power_of_ten(oom) {
            Ok(scale) => scale,
            Err(_) => return Ok(0.0),
        };
        let digits = (abs_max / scale).floor();
        if !digits.is_finite() {
            return Ok(0.0);
        }
        let threshold = if self.offset_threshold == 0 {
            0.1
        } else {
            let required_digits = self.offset_threshold - 1;
            match i32::try_from(required_digits)
                .ok()
                .and_then(|exponent| power_of_ten(exponent).ok())
            {
                Some(threshold) => threshold,
                None => return Ok(0.0),
            }
        };
        if digits < threshold {
            return Ok(0.0);
        }
        let offset = sign * digits * scale;
        if offset.is_finite() {
            Ok(if offset == 0.0 { 0.0 } else { offset })
        } else {
            Ok(0.0)
        }
    }

    fn order_of_magnitude(
        &self,
        locations: &[f64],
        view: AxisRange,
        offset: f64,
    ) -> Result<i32, AxisError> {
        if !self.scientific {
            return Ok(0);
        }
        if self.power_limits.0 == self.power_limits.1 && self.power_limits.0 != 0 {
            return Ok(self.power_limits.0);
        }

        let (vmin, vmax) = view.sorted();
        let (vmin, vmax) = if self.weak_view {
            (self.precision.round(vmin), self.precision.round(vmax))
        } else {
            (vmin, vmax)
        };
        let mut any = false;
        let mut largest_abs = 0.0_f64;
        for &location in locations {
            if location >= vmin && location <= vmax {
                any = true;
                largest_abs = largest_abs.max(location.abs());
            }
        }
        if !any {
            return Ok(0);
        }

        let oom = if offset != 0.0 {
            let span = view.span();
            if span > 0.0 {
                decimal_exponent(span)?
            } else {
                0
            }
        } else if largest_abs == 0.0 {
            0
        } else {
            decimal_exponent(largest_abs)?
        };

        if oom <= self.power_limits.0 || oom >= self.power_limits.1 {
            Ok(oom)
        } else {
            Ok(0)
        }
    }

    pub(super) fn format_labels(
        &self,
        locations: &[f64],
        view: AxisRange,
        offset: f64,
        order_of_magnitude: i32,
    ) -> Result<(Vec<String>, usize), AxisError> {
        let (vmin, vmax) = view.sorted();
        let scale = power_of_ten(order_of_magnitude)?;
        let mut values = locations.to_vec();
        let augmented = values.len() < 2;
        if augmented {
            values.push(vmin);
            values.push(vmax);
        }

        let source_precision = if matches!(self.use_offset, OffsetMode::Auto) && offset != 0.0 {
            crate::numeric::Precision::F64
        } else {
            self.precision
        };
        let precision = if augmented {
            crate::numeric::Precision::F64
        } else {
            source_precision
        };
        let normalize = |value: f64, p: crate::numeric::Precision| {
            p.round(p.round(value - p.round(offset)) / p.round(scale))
        };
        let mut normalized = Vec::with_capacity(values.len());
        for &value in &values {
            let adjusted = normalize(value, precision);
            if !adjusted.is_finite() {
                return Err(AxisError::NumericLimit {
                    operation: "normalized tick label",
                });
            }
            normalized.push(adjusted);
        }

        let mut range = normalized
            .iter()
            .fold(f64::NEG_INFINITY, |acc, value| acc.max(*value))
            - normalized
                .iter()
                .fold(f64::INFINITY, |acc, value| acc.min(*value));
        range = precision.round(range);
        if !range.is_finite() {
            return Err(AxisError::NumericLimit {
                operation: "tick label range",
            });
        }
        if range == 0.0 {
            range = normalized
                .iter()
                .fold(0.0_f64, |acc, value| acc.max(value.abs()));
        }
        if range == 0.0 {
            range = 1.0;
        }

        let range_oom = decimal_exponent(range)?;
        let threshold = 1e-3 * power_of_ten(range_oom)?;
        let precision_slice = if augmented {
            &normalized[..normalized.len() - 2]
        } else {
            &normalized[..]
        };
        let mut sigfigs = (3 - range_oom).max(0);
        while sigfigs >= 0 {
            let mut largest_error = 0.0_f64;
            for &value in precision_slice {
                let rounded = if precision == crate::numeric::Precision::F64 {
                    round_decimal(value, sigfigs)?
                } else {
                    let factor = precision.round(10.0_f64.powi(sigfigs));
                    precision.round(precision.round(value * factor).round_ties_even() / factor)
                };
                let error = precision.round(value - rounded).abs();
                if error.is_nan() {
                    largest_error = f64::NAN;
                    break;
                }
                largest_error = largest_error.max(error);
            }
            if largest_error < threshold {
                sigfigs -= 1;
            } else {
                break;
            }
        }
        sigfigs += 1;
        if sigfigs > MAX_FORMAT_DECIMALS {
            return Err(AxisError::NumericLimit {
                operation: "tick label precision",
            });
        }
        let decimals = sigfigs.max(0) as usize;

        let mut labels = Vec::with_capacity(locations.len());
        for &location in locations {
            let adjusted = normalize(location, source_precision);
            let value = if adjusted.abs() < 1e-8 { 0.0 } else { adjusted };
            let mut label = format!("{value:.decimals$}");
            if self.unicode_minus {
                label = label.replace('-', "\u{2212}");
            }
            labels.push(label);
        }
        Ok((labels, decimals))
    }

    fn offset_text(&self, offset: f64, order_of_magnitude: i32) -> Result<String, AxisError> {
        if offset == 0.0 && order_of_magnitude == 0 {
            return Ok(String::new());
        }
        let mut text = String::new();
        if order_of_magnitude != 0 {
            text.push_str("1e");
            text.push_str(&order_of_magnitude.to_string());
        }
        if offset != 0.0 {
            let offset_text = self.format_data(offset)?;
            if offset > 0.0 {
                text.push('+');
            }
            text.push_str(&offset_text);
        }
        if self.unicode_minus {
            text = text.replace('-', "\u{2212}");
        }
        Ok(text)
    }

    pub(super) fn format_data(&self, value: f64) -> Result<String, AxisError> {
        if !value.is_finite() || value == 0.0 {
            return Err(AxisError::NumericLimit {
                operation: "offset text",
            });
        }
        let exponent = decimal_exponent(value.abs())?;
        let scale = power_of_ten(exponent)?;
        let rounded = round_decimal(value / scale, 10)?;
        let significand = if rounded.fract() == 0.0 {
            format!("{rounded:.0}")
        } else {
            format_significand(rounded)
        };
        let mut text = if exponent == 0 {
            significand
        } else {
            format!("{significand}e{exponent}")
        };
        if self.unicode_minus {
            text = text.replace('-', "\u{2212}");
        }
        Ok(text)
    }
}

impl Default for ScalarFormatter {
    fn default() -> Self {
        Self {
            precision: crate::numeric::Precision::F64,
            weak_view: false,
            use_offset: OffsetMode::Auto,
            scientific: true,
            power_limits: (-5, 6),
            offset_threshold: 4,
            unicode_minus: true,
        }
    }
}

fn find_differing_power(abs_min: f64, abs_max: f64) -> Option<i32> {
    let start = upper_power(abs_max);
    for exponent in (MIN_POWER_OF_TEN..=start).rev() {
        let scale = power_of_ten(exponent).ok()?;
        if (abs_min / scale).floor() != (abs_max / scale).floor() {
            return Some(exponent);
        }
    }
    None
}

fn find_integer_boundary(abs_min: f64, abs_max: f64) -> Option<i32> {
    let start = upper_power(abs_max);
    for exponent in (MIN_POWER_OF_TEN..=start).rev() {
        let scale = power_of_ten(exponent).ok()?;
        if (abs_max / scale).floor() - (abs_min / scale).floor() > 1.0 {
            return Some(exponent);
        }
    }
    None
}

fn upper_power(value: f64) -> i32 {
    let exponent = value.log10().ceil();
    if exponent.is_finite() {
        exponent.clamp(f64::from(MIN_POWER_OF_TEN), f64::from(MAX_POWER_OF_TEN)) as i32
    } else {
        MAX_POWER_OF_TEN
    }
}

fn decimal_exponent(value: f64) -> Result<i32, AxisError> {
    if !value.is_finite() || value <= 0.0 {
        return Err(AxisError::NumericLimit {
            operation: "decimal exponent",
        });
    }
    let exponent = value.log10().floor();
    if !exponent.is_finite() || exponent < f64::from(i32::MIN) || exponent > f64::from(i32::MAX) {
        return Err(AxisError::NumericLimit {
            operation: "decimal exponent",
        });
    }
    Ok(exponent as i32)
}

fn round_decimal(value: f64, decimals: i32) -> Result<f64, AxisError> {
    if !value.is_finite() {
        return Err(AxisError::NumericLimit {
            operation: "decimal rounding",
        });
    }
    if decimals <= MAX_POWER_OF_TEN {
        let scale = power_of_ten(decimals)?;
        let scaled = value * scale;
        if !scaled.is_finite() {
            // The decimal grid is already far below the f64 spacing here.
            return Ok(value);
        }
        let rounded = scaled.round_ties_even() / scale;
        return Ok(if rounded == 0.0 { 0.0 } else { rounded });
    }

    // Above the representable decimal-power range, fall back to fixed
    // formatting and parsing. This keeps extreme subnormal inputs explicit
    // instead of returning the original value without applying a decimal
    // rounding step.
    let precision = usize::try_from(decimals).map_err(|_| AxisError::NumericLimit {
        operation: "decimal rounding",
    })?;
    let text = format!("{value:.precision$}");
    text.parse::<f64>().map_err(|_| AxisError::NumericLimit {
        operation: "decimal rounding",
    })
}

fn format_significand(value: f64) -> String {
    let mut text = format!("{value:.9}");
    if text.contains('.') {
        while text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
    }
    text
}
