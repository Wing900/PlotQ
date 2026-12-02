use super::*;
struct Case {
    maximum: f64,
    decimals: Option<usize>,
    span: f64,
    symbol: &'static str,
    unicode_minus: bool,
    tex: bool,
    is_tex: bool,
    expected: &'static [&'static str],
}
include!("reference_cases.rs");
#[test]
fn percentages_match_exact_official_strings() -> Result<(), AxisError> {
    let values = [-123.456, -0.005, -0.0, 0.0, 0.005, 0.125, 0.345, 1.25];
    for (i, c) in CASES.iter().enumerate() {
        let f = PlainFormatter::Percent(PercentFormatter {
            maximum: c.maximum,
            decimals: c.decimals,
            symbol: c.symbol,
            unicode_minus: c.unicode_minus,
            use_tex: c.tex,
            symbol_is_tex: c.is_tex,
        });
        assert_eq!(
            f.format(
                &values,
                AxisRange::new(-c.span, 0.0)?,
                TickBudget::default()
            )?,
            c.expected,
            "case {i}"
        );
    }
    Ok(())
}
#[test]
fn empty_fixed_and_budget_contracts() -> Result<(), AxisError> {
    let view = AxisRange::new(0.0, 1.0)?;
    let values = [f64::NAN, 0.0, 1.0];
    let labels = vec!["-literal".to_owned(), "second".to_owned()];
    assert_eq!(
        PlainFormatter::Null.format(&values, view, TickBudget::default())?,
        ["", "", ""]
    );
    assert_eq!(
        PlainFormatter::Fixed(&labels).format(&values, view, TickBudget::default())?,
        ["-literal", "second", ""]
    );
    assert!(matches!(
        PlainFormatter::Null.format(&values, view, TickBudget { max_ticks: Some(2) }),
        Err(AxisError::TickLimitExceeded { limit: 2 })
    ));
    let f = PercentFormatter {
        maximum: 1.0,
        decimals: Some(2),
        symbol: "%",
        unicode_minus: true,
        use_tex: false,
        symbol_is_tex: false,
    };
    assert_eq!(f.label(f64::NAN, view)?, "nan%");
    assert_eq!(f.label(f64::NEG_INFINITY, view)?, "−inf%");
    assert!(matches!(
        PercentFormatter {
            decimals: Some(usize::MAX),
            ..f
        }
        .label(1.0, view),
        Err(AxisError::CapacityOverflow { .. })
    ));
    Ok(())
}
