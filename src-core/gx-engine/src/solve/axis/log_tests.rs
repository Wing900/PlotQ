use super::{LogFormatterSciNotation, LogLocator, LogSubs, LogTickBudget};
use crate::solve::axis::{AxisError, AxisRange, MAX_TICKS};

#[derive(Debug)]
enum SubsCase {
    Auto,
    All,
    Values(&'static [f64]),
}
#[derive(Debug)]
struct LocatorCase {
    base: f64,
    low: f64,
    high: f64,
    subs: SubsCase,
    count: Option<usize>,
    space: usize,
    classic: bool,
    ticks: &'static [f64],
}
#[derive(Debug)]
struct FormatterCase {
    base: f64,
    low: f64,
    high: f64,
    thresholds: (f64, f64),
    only: bool,
    minimum: f64,
    locations: &'static [f64],
    labels: &'static [&'static str],
}
include!("../../../../../tests/fixtures/log-axis-oracle/cases.rs");

#[test]
fn locator_matches_independent_matplotlib_3112_oracle() {
    for (index, case) in LOCATOR_CASES.iter().enumerate() {
        let subs = match case.subs {
            SubsCase::Auto => LogSubs::Auto,
            SubsCase::All => LogSubs::All,
            SubsCase::Values(values) => LogSubs::Values(values.to_vec()),
        };
        let mut locator = LogLocator::new(case.base, subs).unwrap();
        locator.set_numticks(case.count).unwrap();
        locator.set_tick_space(Some(case.space));
        locator.set_classic(case.classic);
        let actual = locator
            .tick_values(AxisRange::new(case.low, case.high).unwrap(), None)
            .unwrap_or_else(|error| panic!("case {index} {case:?}: {error}"));
        assert_eq!(
            actual.len(),
            case.ticks.len(),
            "case {index}: {case:?}; actual={actual:?}"
        );
        for (tick, expected) in actual.iter().zip(case.ticks) {
            assert!(
                (tick - expected).abs() <= expected.abs().max(tick.abs()) * 4e-14,
                "case {index}: {tick:?} != {expected:?}; {case:?}"
            );
        }
    }
}

#[test]
fn formatter_matches_independent_matplotlib_3112_oracle() {
    for (index, case) in FORMATTER_CASES.iter().enumerate() {
        let mut formatter = LogFormatterSciNotation::new(case.base).unwrap();
        formatter.set_label_only_base(case.only);
        formatter.set_minor_thresholds(case.thresholds).unwrap();
        formatter.set_min_exponent(case.minimum).unwrap();
        let actual = formatter
            .format(case.locations, AxisRange::new(case.low, case.high).unwrap())
            .unwrap();
        assert_eq!(actual, case.labels, "case {index}: {case:?}");
    }
}

#[test]
fn invalid_input_and_numeric_limits_are_recoverable() {
    for base in [0.0, 1.0, -10.0, f64::NAN, f64::INFINITY] {
        assert!(LogLocator::new(base, LogSubs::Auto).is_err());
        assert!(LogFormatterSciNotation::new(base).is_err());
    }
    assert!(LogLocator::new(10.0, LogSubs::Values(vec![f64::NAN])).is_err());
    let mut locator = LogLocator::new(10.0, LogSubs::Values(vec![1.0])).unwrap();
    assert!(locator.set_numticks(Some(0)).is_err());
    assert!(locator.set_numticks(Some(MAX_TICKS + 1)).is_ok());
    assert!(
        locator
            .tick_values(AxisRange::new(-1.0, 10.0).unwrap(), None)
            .is_err()
    );
    let rescued = locator
        .tick_values(AxisRange::new(0.0, 10.0).unwrap(), Some(0.1))
        .unwrap();
    assert_eq!(
        rescued,
        locator
            .tick_values(AxisRange::new(0.1, 10.0).unwrap(), None)
            .unwrap()
    );
    assert!(
        locator
            .tick_values(AxisRange::new(1e307, 1e308).unwrap(), None)
            .is_err()
    );
    let mut huge = LogLocator::new(10000.0, LogSubs::All).unwrap();
    huge.set_budget(LogTickBudget {
        max_ticks: Some(1000),
    });
    assert!(matches!(
        huge.tick_values(AxisRange::new(1.0, 2.0).unwrap(), None),
        Err(AxisError::TickLimitExceeded { .. })
    ));
    let mut formatter = LogFormatterSciNotation::new(10.0).unwrap();
    assert!(formatter.set_minor_thresholds((f64::NAN, 0.0)).is_err());
    assert!(formatter.set_min_exponent(f64::INFINITY).is_err());
    assert!(formatter.format_unfiltered(f64::NAN).is_err());
    assert_eq!(
        formatter.format_unfiltered(20.0).unwrap(),
        r"$\mathdefault{2\times10^{1}}$"
    );
}

#[test]
fn explicit_multiplier_order_duplicates_and_empty_subs_match_upstream() {
    let view = AxisRange::new(1.0, 10.0).unwrap();
    let locator = LogLocator::new(10.0, LogSubs::Values(vec![5.0, 2.0, 2.0])).unwrap();
    assert_eq!(
        locator.tick_values(view, None).unwrap(),
        vec![0.5, 0.2, 0.2, 5.0, 2.0, 2.0, 50.0, 20.0, 20.0]
    );
    assert_eq!(
        LogLocator::new(10.0, LogSubs::Values(vec![]))
            .unwrap()
            .tick_values(view, None)
            .unwrap(),
        LogLocator::new(10.0, LogSubs::Values(vec![1.0]))
            .unwrap()
            .tick_values(view, None)
            .unwrap()
    );
}

#[test]
fn upstream_locator_errors_become_recoverable_native_errors() {
    for (index, case) in REJECTED_LOCATOR_CASES.iter().enumerate() {
        let subs = match case.subs {
            SubsCase::Auto => LogSubs::Auto,
            SubsCase::All => LogSubs::All,
            SubsCase::Values(values) => LogSubs::Values(values.to_vec()),
        };
        let mut locator = LogLocator::new(case.base, subs).unwrap();
        locator.set_numticks(case.count).unwrap();
        locator.set_tick_space(Some(case.space));
        locator.set_classic(case.classic);
        assert!(
            locator
                .tick_values(AxisRange::new(case.low, case.high).unwrap(), None)
                .is_err(),
            "upstream error case {index}: {case:?}"
        );
    }
}

#[test]
fn explicit_budget_is_optional_and_allocation_counts_are_checked() {
    let view = AxisRange::new(1.0, 2.0).unwrap();
    let mut locator = LogLocator::new(10000.0, LogSubs::All).unwrap();
    let original = locator.tick_values(view, None).unwrap();
    assert!(original.len() > 1000);
    locator.set_budget(LogTickBudget {
        max_ticks: Some(1000),
    });
    assert!(matches!(
        locator.tick_values(view, None),
        Err(AxisError::TickLimitExceeded { limit: 1000 })
    ));
    locator.set_budget(LogTickBudget::default());
    assert_eq!(locator.tick_values(view, None).unwrap(), original);
    let mut formatter = LogFormatterSciNotation::new(10.0).unwrap();
    let locations = vec![1.0; 1001];
    assert_eq!(formatter.format(&locations, view).unwrap().len(), 1001);
    formatter.set_budget(LogTickBudget {
        max_ticks: Some(1000),
    });
    assert!(matches!(
        formatter.format(&locations, view),
        Err(AxisError::TickLimitExceeded { limit: 1000 })
    ));
    assert!(matches!(
        LogTickBudget::default().reserve::<f64>(usize::MAX as u128, "test"),
        Err(AxisError::CapacityOverflow { .. })
    ));
    let enormous = LogLocator::new(1e300, LogSubs::All).unwrap();
    assert!(matches!(
        enormous.tick_values(view, None),
        Err(AxisError::CapacityOverflow { .. })
    ));
}
