use super::*;
struct Case {
    minor: bool,
    bins: usize,
    minpos: f64,
    view: (f64, f64),
    interval: (f64, f64),
    warn: bool,
    expected: &'static [f64],
}
include!("reference_cases.rs");
#[test]
fn probability_locators_match_fixed_reference() -> Result<(), AxisError> {
    for (i, c) in CASES.iter().enumerate() {
        let locator = LogitLocator {
            minor: c.minor,
            bins: c.bins,
            minimum_positive: Some(c.minpos),
        };
        let interval = locator.nonsingular(c.view.0, c.view.1)?;
        assert_eq!(
            (interval.view.min(), interval.view.max()),
            c.interval,
            "interval {i}"
        );
        assert_eq!(interval.warn_no_probability_data, c.warn, "warning {i}");
        let actual =
            locator.tick_values(AxisRange::new(c.view.0, c.view.1)?, TickBudget::default())?;
        assert_eq!(
            actual.len(),
            c.expected.len(),
            "case {i}: {actual:?} != {:?}",
            c.expected
        );
        for (a, b) in actual.iter().zip(c.expected) {
            assert!(
                (a - b).abs() <= 3e-13 * b.abs().max(1e-300),
                "case {i}: {a} != {b}"
            );
        }
    }
    Ok(())
}
#[test]
fn probability_budget_and_initial_range_are_explicit() -> Result<(), AxisError> {
    let locator = LogitLocator {
        minor: false,
        bins: 9,
        minimum_positive: None,
    };
    let initial = locator.nonsingular(f64::NEG_INFINITY, f64::INFINITY)?;
    assert_eq!(initial.view, AxisRange::new(1e-7, 1.0 - 1e-7)?);
    assert!(!initial.warn_no_probability_data);
    assert!(matches!(
        locator.tick_values(AxisRange::new(0.0, 1.0)?, TickBudget { max_ticks: Some(2) }),
        Err(AxisError::TickLimitExceeded { limit: 2 })
    ));
    let bad = LogitLocator {
        minimum_positive: Some(0.0),
        ..locator
    };
    assert!(
        bad.tick_values(AxisRange::new(0.0, 1.0)?, TickBudget::default())
            .is_err()
    );
    Ok(())
}
