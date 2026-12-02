use super::*;
type BasicCase = (u8, f64, f64, f64, f64, &'static [f64]);
type LimitCase = (u8, f64, f64, f64, f64, bool, Option<[f64; 2]>);
type MinorCase = (f64, f64, &'static [f64], Option<usize>, &'static [f64]);
include!("basic_reference.rs");

#[test]
fn minor_and_view_limit_references() {
    assert_eq!(LIMIT_REFERENCE.len(), 204);
    assert_eq!(MINOR_REFERENCE.len(), 64);
    for &(kind, low, high, parameter, offset, rounding, expected) in LIMIT_REFERENCE {
        let locator = if kind == 0 {
            BasicLocator::Linear {
                count: parameter as usize,
                presets: &[],
            }
        } else {
            BasicLocator::Multiple {
                base: parameter,
                offset,
            }
        };
        let actual = locator.view_limits(AxisRange::new(low, high).unwrap(), rounding);
        if let Some(expected) = expected {
            let actual = actual.unwrap();
            for (a, e) in [actual.min(), actual.max()].into_iter().zip(expected) {
                assert!((a - e).abs() <= 4e-14 * e.abs().max(1.), "{a} != {e}");
            }
        } else {
            assert!(actual.is_err());
        }
    }
    for &(low, high, major, divisions, expected) in MINOR_REFERENCE {
        let view = AxisRange::new(low, high).unwrap();
        let actual = BasicLocator::AutoMinor {
            divisions,
            major,
            logarithmic: false,
        }
        .tick_values(view, view, TickBudget::default())
        .unwrap();
        assert_eq!(actual.len(), expected.len());
        for (a, e) in actual.iter().zip(expected) {
            assert!((a - e).abs() <= 4e-14 * e.abs().max(1.));
        }
    }
}

#[test]
fn linear_multiple_and_index_match_fixed_official_reference() {
    assert_eq!(REFERENCE.len(), 174);
    for (case, &(kind, low, high, parameter, offset, expected)) in REFERENCE.iter().enumerate() {
        let locator = match kind {
            0 => BasicLocator::Linear {
                count: parameter as usize,
                presets: &[],
            },
            1 => BasicLocator::Multiple {
                base: parameter,
                offset,
            },
            _ => BasicLocator::Index {
                base: parameter,
                offset,
            },
        };
        let view = AxisRange::new(low, high).unwrap();
        let actual = locator
            .tick_values(view, view, TickBudget::default())
            .unwrap();
        assert_eq!(actual.len(), expected.len(), "case {case}");
        for (a, e) in actual.iter().zip(expected) {
            assert!(
                (a - e).abs() <= 4e-14 * e.abs().max(1.),
                "case {case}: {a} != {e}"
            );
        }
    }
}

#[test]
fn fixed_phase_presets_and_optional_budgets() {
    let view = AxisRange::new(-1., 1.).unwrap();
    let budget = TickBudget::default();
    assert_eq!(
        BasicLocator::Fixed {
            locations: &[-5., -3., -1., 0., 1., 3., 5.],
            bins: Some(2)
        }
        .tick_values(view, view, budget)
        .unwrap(),
        [0.]
    );
    let preset = [(view, &[0.25, 0.75][..])];
    assert_eq!(
        BasicLocator::Linear {
            count: 0,
            presets: &preset
        }
        .tick_values(view, view, budget)
        .unwrap(),
        [0.25, 0.75]
    );
    assert!(
        BasicLocator::Null
            .tick_values(view, view, budget)
            .unwrap()
            .is_empty()
    );
    assert!(
        BasicLocator::Linear {
            count: 1001,
            presets: &[]
        }
        .tick_values(
            view,
            view,
            TickBudget {
                max_ticks: Some(1000)
            }
        )
        .is_err()
    );
}

#[test]
fn automatic_minor_uses_sorted_unique_major_locations() {
    let view = AxisRange::new(0., 2.).unwrap();
    let locator = BasicLocator::AutoMinor {
        divisions: None,
        major: &[2., 0., 1., 1.],
        logarithmic: false,
    };
    let ticks = locator
        .tick_values(view, view, TickBudget::default())
        .unwrap();
    assert_eq!(ticks.len(), 11);
    for (index, value) in ticks.iter().enumerate() {
        assert!((value - index as f64 * 0.2).abs() < 1e-14);
    }
    assert!(
        BasicLocator::AutoMinor {
            divisions: None,
            major: &[0., 1.],
            logarithmic: true
        }
        .tick_values(view, view, TickBudget::default())
        .unwrap()
        .is_empty()
    );
}
