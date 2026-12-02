//! Explicit builtin logarithmic label styles sharing one selection policy.
use super::{LogFormatterSciNotation, trim_fraction};
use crate::solve::axis::{AxisError, AxisRange, interval::nonsingular};

/// Standard logarithmic formatter output families.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogLabelStyle {
    /// Plain magnitude strings (standard LogFormatter).
    Plain,
    /// Plain base-exponent strings (standard LogFormatterExponent).
    Exponent,
    /// MathText power with a fractional exponent for nondecades.
    Mathtext,
    /// MathText coefficient times an integer power.
    Scientific,
}

/// Builtin logarithmic labels with shared minor/symlog selection.
#[derive(Clone, Debug)]
pub struct LogFormatter {
    policy: LogFormatterSciNotation,
    style: LogLabelStyle,
    unicode_minus: bool,
}
impl LogFormatter {
    /// Construct the selected style with standard minor-label thresholds.
    pub fn new(base: f64, style: LogLabelStyle) -> Result<Self, AxisError> {
        Ok(Self {
            policy: LogFormatterSciNotation::new(base)?,
            style,
            unicode_minus: true,
        })
    }
    /// Configure shared base-label, threshold, exponent and resource policy.
    pub fn policy_mut(&mut self) -> &mut LogFormatterSciNotation {
        &mut self.policy
    }
    /// Set the rc minus policy for plain and exponent styles.
    pub fn set_unicode_minus(&mut self, enabled: bool) {
        self.unicode_minus = enabled;
    }
    /// Format locations using the current view and the selected builtin style.
    pub fn format(&self, locations: &[f64], view: AxisRange) -> Result<Vec<String>, AxisError> {
        self.policy
            .format_kind(locations, view, self.style, self.unicode_minus)
    }

    /// Render one value from already-published coefficient selection.
    /// This does not reselect labels when the axis view changes.
    pub fn format_published(
        &self,
        value: f64,
        sublabels: Option<&[f64]>,
        view: Option<AxisRange>,
    ) -> Result<String, AxisError> {
        let selection = sublabels.map_or(super::Selection::Unfiltered, |values| {
            super::Selection::Subset(values.to_vec())
        });
        self.policy
            .label(value, &selection, self.style, view, self.unicode_minus)
    }
}

pub(super) fn plain_label(
    kind: LogLabelStyle,
    x: f64,
    fx: f64,
    base: f64,
    view: Option<AxisRange>,
    unicode_minus: bool,
) -> Result<String, AxisError> {
    let view = view.ok_or(AxisError::InvalidParameter {
        name: "log label view",
    })?;
    let (lo, hi) = nonsingular(view.min(), view.max(), 0.05, 1e-15)?;
    let mut text = if kind == LogLabelStyle::Plain {
        if (1.0..=10000.0).contains(&x) {
            pprint(x, hi - lo)
        } else {
            scientific(x, 0, true)
        }
    } else if (1.0..=10000.0).contains(&fx.abs()) {
        pprint(fx, (hi - lo).ln() / base.ln())
    } else {
        general_one(fx)
    };
    if unicode_minus {
        text = text.replace('-', "−");
    }
    Ok(text)
}
fn scientific(x: f64, decimals: usize, padded: bool) -> String {
    let raw = format!("{x:.decimals$e}");
    let (m, e) = raw.split_once('e').unwrap_or((&raw, "0"));
    let exponent = e.parse::<i32>().unwrap_or(0);
    if padded {
        format!("{m}e{exponent:+03}")
    } else if exponent == 0 {
        trim_fraction(m).to_owned()
    } else {
        format!("{}e{exponent}", trim_fraction(m))
    }
}
fn pprint(x: f64, span: f64) -> String {
    if x.abs() < 1e4 && x.fract() == 0.0 {
        return format!("{x:.0}");
    }
    if span < 1e-2 {
        scientific(x, 3, false)
    } else if span <= 1.0 {
        trim_fraction(&format!("{x:.3}")).to_owned()
    } else if span <= 10.0 {
        trim_fraction(&format!("{x:.2}")).to_owned()
    } else if span <= 1e5 {
        trim_fraction(&format!("{x:.1}")).to_owned()
    } else {
        scientific(x, 1, false)
    }
}
fn general_one(x: f64) -> String {
    let raw = format!("{x:.0e}");
    let exponent = raw
        .split_once('e')
        .and_then(|(_, e)| e.parse::<i32>().ok())
        .unwrap_or(0);
    if !(-4..1).contains(&exponent) {
        scientific(x, 0, true)
    } else {
        let rounded = format!("{x:.*}", (-exponent).max(0) as usize);
        trim_fraction(&rounded).to_owned()
    }
}

#[cfg(test)]
#[path = "styles/tests.rs"]
mod tests;
