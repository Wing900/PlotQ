//! Formal linear-axis tick contracts.
//!
//! Test targets are not part of ordinary builds. The suite was last executed
//! with explicit authorization on 2026-11-11.

use matplotlib_gx_core::solve::{
    AutoLocator, AxisError, AxisRange, FormattedTicks, MAX_TICKS, MaxNLocator, OffsetMode, Prune,
    ScalarFormatter,
};

fn valid_range(min: f64, max: f64) -> AxisRange {
    match AxisRange::new(min, max) {
        Ok(range) => range,
        Err(error) => panic!("test range must be finite: {error}"),
    }
}

/// Compare with at most 64 ULP of the largest value/step magnitude.
///
/// A fixed absolute floor would hide small-span errors. The nominal tick step
/// is included so values near zero still get a meaningful scale.
fn assert_close(actual: f64, expected: f64, tick_step: f64) {
    let scale = actual
        .abs()
        .max(expected.abs())
        .max(tick_step.abs())
        .max(f64::MIN_POSITIVE);
    let tolerance = 64.0 * f64::EPSILON * scale;
    assert!(
        (actual - expected).abs() <= tolerance,
        "expected {expected}, got {actual}, tolerance {tolerance}"
    );
}

fn assert_close_slice(actual: &[f64], expected: &[f64], tick_step: f64) {
    assert_eq!(actual.len(), expected.len(), "length mismatch: {actual:?}");
    for (actual, expected) in actual.iter().zip(expected) {
        assert_close(*actual, *expected, tick_step);
    }
}

fn labels(formatted: &FormattedTicks) -> Vec<&str> {
    formatted.labels().iter().map(String::as_str).collect()
}

// Locator contracts

#[test]
fn auto_locator_produces_nice_ticks_for_positive_range() -> Result<(), AxisError> {
    let locator = AutoLocator::with_tick_space(9);
    let ticks = locator.tick_values(valid_range(0.0, 10.0))?;
    assert_eq!(ticks, vec![0.0, 2.0, 4.0, 6.0, 8.0, 10.0]);
    Ok(())
}

#[test]
fn max_n_locator_respects_bin_count_and_steps() -> Result<(), AxisError> {
    let locator = MaxNLocator::new(4)?;
    let ticks = locator.tick_values(valid_range(0.0, 10.0))?;
    assert_eq!(ticks, vec![0.0, 2.5, 5.0, 7.5, 10.0]);
    Ok(())
}

#[test]
fn reversed_view_returns_ascending_locations() -> Result<(), AxisError> {
    let locator = AutoLocator::with_tick_space(9);
    let ascending = locator.tick_values(valid_range(0.0, 10.0))?;
    let descending = locator.tick_values(valid_range(10.0, 0.0))?;
    assert_eq!(ascending, descending);
    Ok(())
}

#[test]
fn negative_range_returns_nice_ticks() -> Result<(), AxisError> {
    let locator = AutoLocator::with_tick_space(9);
    let ticks = locator.tick_values(valid_range(-5.0, 5.0))?;
    assert_close_slice(&ticks, &[-6.0, -4.0, -2.0, 0.0, 2.0, 4.0, 6.0], 2.0);
    Ok(())
}

#[test]
fn cross_zero_range_includes_zero_and_expected_edge_tick() -> Result<(), AxisError> {
    let locator = AutoLocator::with_tick_space(9);
    let ticks = locator.tick_values(valid_range(-0.3, 0.7))?;
    // Matplotlib keeps the 0.8 edge tick just outside the view.
    assert_close_slice(&ticks, &[-0.4, -0.2, 0.0, 0.2, 0.4, 0.6, 0.8], 0.2);
    assert!(ticks.contains(&0.0));
    Ok(())
}

#[test]
fn degenerate_range_matches_official_floor_division_locations() -> Result<(), AxisError> {
    let locator = AutoLocator::with_tick_space(9);
    let ticks = locator.tick_values(valid_range(2.0, 2.0))?;
    assert_eq!(
        ticks,
        vec![
            1.9999999999998,
            1.99999999999985,
            1.9999999999999,
            1.9999999999999498,
            2.0,
            2.0000000000000497,
            2.0000000000001,
            2.00000000000015,
            2.0000000000002,
        ]
    );
    Ok(())
}

#[test]
fn integer_mode_returns_integer_ticks() -> Result<(), AxisError> {
    let mut locator = MaxNLocator::new(4)?;
    locator.set_integer(true);
    let ticks = locator.tick_values(valid_range(0.2, 9.7))?;
    assert_eq!(ticks, vec![0.0, 3.0, 6.0, 9.0, 12.0]);
    Ok(())
}

#[test]
fn symmetric_mode_includes_zero_symmetrically() -> Result<(), AxisError> {
    let mut locator = MaxNLocator::new(5)?;
    locator.set_symmetric(true);
    let ticks = locator.tick_values(valid_range(-3.0, 7.0))?;
    assert_eq!(ticks, vec![-9.0, -6.0, -3.0, 0.0, 3.0, 6.0, 9.0]);
    Ok(())
}

#[test]
fn prune_both_removes_edge_ticks() -> Result<(), AxisError> {
    let mut locator = MaxNLocator::new(5)?;
    locator.set_prune(Prune::Both);
    let ticks = locator.tick_values(valid_range(0.0, 10.0))?;
    assert_eq!(ticks, vec![2.0, 4.0, 6.0, 8.0]);
    Ok(())
}

// Locator error boundaries

#[test]
fn nonfinite_and_overflowing_ranges_are_rejected() {
    assert!(matches!(
        AxisRange::new(f64::NAN, 1.0),
        Err(AxisError::NonFiniteRange)
    ));
    assert!(matches!(
        AxisRange::new(f64::NEG_INFINITY, 1.0),
        Err(AxisError::NonFiniteRange)
    ));
    assert!(matches!(
        AxisRange::new(-f64::MAX, f64::MAX),
        Err(AxisError::NonFiniteSpan)
    ));
}

#[test]
fn invalid_locator_parameters_are_rejected_without_mutating_state() -> Result<(), AxisError> {
    assert!(matches!(
        MaxNLocator::new(0),
        Err(AxisError::InvalidParameter { name: "nbins" })
    ));
    assert!(MaxNLocator::new(1001).is_ok());
    assert!(matches!(
        MaxNLocator::with_steps(4, &[]),
        Err(AxisError::InvalidParameter { name: "steps" })
    ));
    assert!(matches!(
        MaxNLocator::with_steps(4, &[1.0, 2.0, 2.0, 10.0]),
        Err(AxisError::InvalidParameter { name: "steps" })
    ));

    let mut locator = MaxNLocator::new(4)?;
    let before = locator.tick_values(valid_range(0.0, 10.0))?;
    assert!(matches!(
        locator.set_steps(&[10.0, 1.0]),
        Err(AxisError::InvalidParameter { name: "steps" })
    ));
    assert_eq!(before, locator.tick_values(valid_range(0.0, 10.0))?);
    Ok(())
}

#[test]
fn tick_budgets_are_explicit_and_preserve_the_unbounded_default() -> Result<(), AxisError> {
    use matplotlib_gx_core::solve::axis::TickBudget;
    let mut locator = MaxNLocator::new(MAX_TICKS)?;
    let view = valid_range(0.0, 0.999);
    assert_eq!(locator.tick_values(view)?.len(), MAX_TICKS);
    locator.set_budget(TickBudget {
        max_ticks: Some(MAX_TICKS),
    });
    assert_eq!(locator.tick_values(view)?.len(), MAX_TICKS);
    locator.set_budget(TickBudget {
        max_ticks: Some(MAX_TICKS - 1),
    });
    assert!(matches!(
        locator.tick_values(view),
        Err(AxisError::TickLimitExceeded { limit: 999 })
    ));
    assert!(matches!(
        locator.view_limits(view, true),
        Err(AxisError::TickLimitExceeded { limit: 999 })
    ));
    locator.set_budget(TickBudget::default());
    assert_eq!(locator.tick_values(view)?.len(), MAX_TICKS);
    let large = MaxNLocator::new(4096)?.tick_values(valid_range(0.0, 4096.0))?;
    assert_eq!(large, (0..=4096).map(f64::from).collect::<Vec<_>>());
    let mut auto = AutoLocator::with_tick_space(9);
    auto.set_budget(TickBudget { max_ticks: Some(0) });
    auto.set_tick_space(5);
    assert!(matches!(
        auto.tick_values(view),
        Err(AxisError::TickLimitExceeded { limit: 0 })
    ));
    auto.set_budget(TickBudget::default());
    assert!(!auto.tick_values(view)?.is_empty());
    Ok(())
}

// Formatter contracts

#[test]
fn formatter_reports_axis_offset_and_shared_precision() -> Result<(), AxisError> {
    let locator = MaxNLocator::new(5)?;
    let view = valid_range(1_000_000.0, 1_000_010.0);
    let ticks = locator.tick_values(view)?;
    let formatted = ScalarFormatter::new().format(&ticks, view)?;

    assert_eq!(labels(&formatted), vec!["0", "2", "4", "6", "8", "10"]);
    assert_eq!(formatted.offset(), "+1e6");
    assert_eq!(formatted.offset_value(), 1_000_000.0);
    assert_eq!(formatted.order_of_magnitude(), 0);
    assert_eq!(formatted.decimals(), 0);
    Ok(())
}

#[test]
fn formatter_extracts_scientific_notation_for_small_values() -> Result<(), AxisError> {
    let locator = MaxNLocator::new(4)?;
    let view = valid_range(1e-9, 5e-9);
    let ticks = locator.tick_values(view)?;
    let mut formatter = ScalarFormatter::new();
    formatter.set_unicode_minus(false);
    let formatted = formatter.format(&ticks, view)?;

    assert_eq!(labels(&formatted), vec!["1", "2", "3", "4", "5"]);
    assert_eq!(formatted.offset(), "1e-9");
    assert_eq!(formatted.order_of_magnitude(), -9);
    assert_eq!(formatted.decimals(), 0);
    Ok(())
}

#[test]
fn formatter_unicode_minus_applies_to_axis_offset() -> Result<(), AxisError> {
    let locator = MaxNLocator::new(4)?;
    let view = valid_range(1e-9, 5e-9);
    let ticks = locator.tick_values(view)?;
    let formatted = ScalarFormatter::new().format(&ticks, view)?;
    assert_eq!(formatted.offset(), "1e\u{2212}9");
    Ok(())
}

#[test]
fn formatter_switches_unicode_minus_in_labels() -> Result<(), AxisError> {
    let view = valid_range(-1.0, 1.0);
    let ticks = AutoLocator::with_tick_space(9).tick_values(view)?;

    let mut formatter = ScalarFormatter::new();
    formatter.set_unicode_minus(true);
    let formatted = formatter.format(&ticks, view)?;
    assert!(
        labels(&formatted)
            .iter()
            .any(|label| label.contains('\u{2212}'))
    );

    formatter.set_unicode_minus(false);
    let formatted = formatter.format(&ticks, view)?;
    assert!(
        labels(&formatted)
            .iter()
            .all(|label| !label.contains('\u{2212}'))
    );
    Ok(())
}

#[test]
fn formatter_supports_fixed_offset() -> Result<(), AxisError> {
    let view = valid_range(0.0, 10.0);
    let ticks = AutoLocator::with_tick_space(9).tick_values(view)?;
    let mut formatter = ScalarFormatter::new();
    formatter.set_unicode_minus(false);
    formatter.set_use_offset(OffsetMode::Fixed(1_000.0))?;
    let formatted = formatter.format(&ticks, view)?;

    assert_eq!(
        labels(&formatted),
        vec!["-1000", "-998", "-996", "-994", "-992", "-990"]
    );
    assert_eq!(formatted.offset(), "+1e3");
    assert_eq!(formatted.decimals(), 0);
    Ok(())
}

#[test]
fn formatter_disables_offset_without_disabling_shared_precision() -> Result<(), AxisError> {
    let view = valid_range(0.0, 10.0);
    let ticks = AutoLocator::with_tick_space(9).tick_values(view)?;
    let mut formatter = ScalarFormatter::new();
    formatter.set_use_offset(OffsetMode::Disabled)?;
    let formatted = formatter.format(&ticks, view)?;

    assert_eq!(labels(&formatted), vec!["0", "2", "4", "6", "8", "10"]);
    assert_eq!(formatted.offset(), "");
    assert_eq!(formatted.offset_value(), 0.0);
    Ok(())
}

#[test]
fn formatter_scientific_switch_preserves_offset_text() -> Result<(), AxisError> {
    let view = valid_range(0.0, 10.0);
    let ticks = AutoLocator::with_tick_space(9).tick_values(view)?;
    let mut formatter = ScalarFormatter::new();
    formatter.set_scientific(false);
    formatter.set_use_offset(OffsetMode::Fixed(1_000.0))?;
    let formatted = formatter.format(&ticks, view)?;

    assert_eq!(formatted.offset(), "+1e3");
    assert_eq!(formatted.order_of_magnitude(), 0);
    Ok(())
}

#[test]
fn formatter_keeps_adjacent_f64_values_distinct_at_high_precision() -> Result<(), AxisError> {
    let lower = 1.0;
    let upper = 1.0 + f64::EPSILON;
    let view = valid_range(lower, upper);
    let mut formatter = ScalarFormatter::new();
    formatter.set_use_offset(OffsetMode::Disabled)?;
    formatter.set_scientific(false);
    formatter.set_unicode_minus(false);

    let formatted = formatter.format(&[lower, upper], view)?;
    assert_eq!(formatted.decimals(), 16);
    assert_eq!(
        labels(&formatted),
        vec!["1.0000000000000000", "1.0000000000000002"]
    );
    Ok(())
}

#[test]
fn formatter_uses_fractional_precision_for_tiny_span() -> Result<(), AxisError> {
    let lower = 1e-5;
    let upper = 1e-5 + 1e-16;
    let view = valid_range(lower, upper);
    let mut formatter = ScalarFormatter::new();
    formatter.set_use_offset(OffsetMode::Disabled)?;
    formatter.set_scientific(false);
    formatter.set_unicode_minus(false);

    let formatted = formatter.format(&[lower, upper], view)?;
    assert!(
        formatted.decimals() >= 16,
        "decimals={} labels={:?}",
        formatted.decimals(),
        formatted.labels()
    );
    let labels = labels(&formatted);
    assert_eq!(labels.len(), 2);
    assert_ne!(labels[0], labels[1]);
    assert!(labels[0].starts_with("0."));
    assert!(labels[1].starts_with("0."));
    Ok(())
}

// Formatter error boundaries

#[test]
fn formatter_rejects_nonfinite_locations() -> Result<(), AxisError> {
    let formatter = ScalarFormatter::new();
    let view = valid_range(0.0, 1.0);
    assert!(matches!(
        formatter.format(&[0.0, f64::NAN], view),
        Err(AxisError::NonFiniteTick { index: 1 })
    ));
    Ok(())
}

#[test]
fn formatter_handles_empty_locations() -> Result<(), AxisError> {
    let formatter = ScalarFormatter::new();
    let formatted = formatter.format(&[], valid_range(0.0, 1.0))?;
    assert!(formatted.labels().is_empty());
    assert_eq!(formatted.offset(), "");
    Ok(())
}

#[test]
fn formatter_rejects_nonfinite_fixed_offset_without_mutating_state() -> Result<(), AxisError> {
    let mut formatter = ScalarFormatter::new();
    assert!(matches!(
        formatter.set_use_offset(OffsetMode::Fixed(f64::INFINITY)),
        Err(AxisError::InvalidParameter { name: "offset" })
    ));
    let formatted = formatter.format(&[0.0, 1.0], valid_range(0.0, 1.0))?;
    assert_eq!(formatted.offset_value(), 0.0);
    Ok(())
}
