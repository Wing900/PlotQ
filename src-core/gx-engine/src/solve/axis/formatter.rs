use super::{AxisError, AxisRange, MAX_POWER_OF_TEN, power_of_ten};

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
        let (low, high) = view.sorted();
        let bounds = if self.weak_view {
            [self.precision.round(low), self.precision.round(high)]
        } else {
            [low, high]
        };
        let selected = super::formatter_offset::candidate(locations, bounds);
        let Some(candidate) = selected.candidate else {
            return Err(AxisError::NumericLimit {
                operation: "offset precision search",
            });
        };
        let threshold = i32::try_from(self.offset_threshold).unwrap_or(i32::MAX);
        Ok(super::formatter_offset::finish(candidate, threshold).value)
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
        let (low, high) = view.sorted();
        let bounds = if self.weak_view {
            [self.precision.round(low), self.precision.round(high)]
        } else {
            [low, high]
        };
        let mut visible = super::formatter_order::visible(locations, bounds);
        if visible.maximum.is_none() {
            return Ok(0);
        }
        visible.view = [low, high];
        let order = super::formatter_order::magnitude(
            visible,
            offset != 0.0,
            false,
            crate::numeric::Precision::F64,
        )
        .result
        .map_err(|_| AxisError::NumericLimit {
            operation: "decimal exponent",
        })?;
        Ok(
            if order <= self.power_limits.0 || order >= self.power_limits.1 {
                order
            } else {
                0
            },
        )
    }

    pub(super) fn format_labels(
        &self,
        locations: &[f64],
        view: AxisRange,
        offset: f64,
        order_of_magnitude: i32,
    ) -> Result<(Vec<String>, usize), AxisError> {
        use super::formatter_stages as stages;
        let (low, high) = view.sorted();
        let mut values = locations.to_vec();
        let augmented = values.len() < 2;
        if augmented {
            values.extend([low, high]);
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
        let difference = stages::subtract(&values, offset, precision)
            .result
            .map_err(|_| AxisError::NumericLimit {
                operation: "tick label subtraction",
            })?;
        let normalized = stages::normalize(&difference, order_of_magnitude)
            .result
            .map_err(|_| AxisError::NumericLimit {
                operation: "normalized tick label",
            })?;
        let decimals = stages::precision(&normalized, augmented)
            .result
            .map_err(|_| AxisError::NumericLimit {
                operation: "tick label precision",
            })?;
        let scale = 10_f64.powf(f64::from(order_of_magnitude));
        let mut labels = Vec::with_capacity(locations.len());
        for &location in locations {
            let p = source_precision;
            let adjusted = p.round(p.round(location - p.round(offset)) / p.round(scale));
            let value = if adjusted.abs() < 1e-8 { 0.0 } else { adjusted };
            let mut label = format!("{value:.decimals$}");
            if self.unicode_minus {
                label = label.replace('-', "−");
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
