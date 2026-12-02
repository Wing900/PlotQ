use super::*;
struct SymCase {
    base: f64,
    threshold: f64,
    n: usize,
    subs: &'static [f64],
    view: (f64, f64),
    error: bool,
    expected: &'static [f64],
}
struct AsinhCase {
    base: f64,
    width: f64,
    n: usize,
    subs: &'static [f64],
    view: (f64, f64),
    axis_call: bool,
    error: bool,
    expected: &'static [f64],
}
include!("reference_cases.rs");
fn compare(actual: &[f64], expected: &[f64], name: &str, index: usize) {
    assert_eq!(
        actual.len(),
        expected.len(),
        "{name} case {index}: {actual:?} != {expected:?}"
    );
    for (&a, &b) in actual.iter().zip(expected) {
        assert!(
            (a - b).abs() <= 3e-13 * b.abs().max(1e-300),
            "{name} case {index}: {a} != {b}"
        );
    }
}
#[test]
fn symmetric_log_matches_fixed_oracle() -> Result<(), AxisError> {
    for (i, c) in SYM.iter().enumerate() {
        let locator = SymmetricalLogLocator {
            base: c.base,
            linear_threshold: c.threshold,
            subs: c.subs,
            numticks: c.n,
        };
        let actual =
            locator.tick_values(AxisRange::new(c.view.0, c.view.1)?, TickBudget::default());
        if c.error {
            assert!(actual.is_err(), "symlog error case {i}");
            continue;
        }
        compare(&actual?, c.expected, "symlog", i);
    }
    Ok(())
}
#[test]
fn asinh_matches_fixed_oracle() -> Result<(), AxisError> {
    for (i, c) in ASINH.iter().enumerate() {
        let locator = AsinhLocator {
            base: c.base,
            linear_width: c.width,
            subs: c.subs,
            numticks: c.n,
            symmetry_threshold: 0.2,
        };
        let view = AxisRange::new(c.view.0, c.view.1)?;
        let actual = if c.axis_call {
            locator.axis_ticks(view, TickBudget::default())
        } else {
            locator.tick_values(view, TickBudget::default())
        };
        if c.error {
            assert!(actual.is_err(), "asinh error case {i}");
            continue;
        }
        let actual = actual?;
        compare(&actual, c.expected, "asinh", i);
    }
    Ok(())
}
#[test]
fn budgets_refuse_before_generating_large_vectors() -> Result<(), AxisError> {
    let view = AxisRange::new(-1000.0, 1000.0)?;
    let budget = TickBudget { max_ticks: Some(2) };
    let locator = SymmetricalLogLocator {
        base: 10.0,
        linear_threshold: 1.0,
        subs: &[1.0],
        numticks: 15,
    };
    assert!(matches!(
        locator.tick_values(view, budget),
        Err(AxisError::TickLimitExceeded { limit: 2 })
    ));
    let locator = AsinhLocator {
        base: 10.0,
        linear_width: 1.0,
        subs: &[],
        numticks: usize::MAX,
        symmetry_threshold: 0.2,
    };
    assert!(matches!(
        locator.tick_values(view, TickBudget::default()),
        Err(AxisError::CapacityOverflow { .. })
    ));
    Ok(())
}
