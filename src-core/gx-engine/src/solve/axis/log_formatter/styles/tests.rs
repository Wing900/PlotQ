use super::*;
struct Case {
    kind: usize,
    base: f64,
    threshold: Option<f64>,
    minor: (f64, f64),
    view: (f64, f64),
    only: bool,
    minimum: f64,
    unicode_minus: bool,
    expected: &'static [&'static str],
}
include!("reference_cases.rs");
#[test]
fn builtin_log_styles_match_all_exact_reference_labels() -> Result<(), AxisError> {
    let values = [
        -10000.0, -100.0, -2.0, -0.1, 0.0, 1e-6, 0.001, 0.01, 0.1, 0.25, 0.5, 1.0, 1.1, 2.0, 3.0,
        4.0, 6.0, 8.0, 10.0, 12.0, 100.0, 1000.0, 10000.0, 1e6,
    ];
    for (i, c) in CASES.iter().enumerate() {
        let style = [
            LogLabelStyle::Plain,
            LogLabelStyle::Exponent,
            LogLabelStyle::Mathtext,
            LogLabelStyle::Scientific,
        ][c.kind];
        let mut formatter = LogFormatter::new(c.base, style)?;
        let policy = formatter.policy_mut();
        policy.set_linear_threshold(c.threshold)?;
        policy.set_minor_thresholds(c.minor)?;
        policy.set_min_exponent(c.minimum)?;
        policy.set_label_only_base(c.only);
        formatter.set_unicode_minus(c.unicode_minus);
        assert_eq!(
            formatter.format(&values, AxisRange::new(c.view.0, c.view.1)?)?,
            c.expected,
            "case {i}"
        );
    }
    Ok(())
}
