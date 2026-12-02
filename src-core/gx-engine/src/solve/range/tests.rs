use super::*;

fn request(scale: Scale) -> RangeRequest<'static> {
    RangeRequest {
        current: AxisRange::new(0.0, 1.0).unwrap(),
        autoscale: true,
        explicit_view: false,
        scale,
        margin: 0.05,
        sticky: &[],
    }
}

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 2e-13 * expected.abs().max(1e-300),
        "{actual} != {expected}"
    );
}

#[test]
fn data_summary_relim_and_shared_minpos() {
    let first = DataBounds::from_values([f64::NAN, -7.0, 2.0, f64::INFINITY]);
    let second = DataBounds::from_values([0.5, 100.0]);
    let mut shared = first;
    shared.merge(second);
    assert_eq!(shared.limits(), Some([-7.0, 100.0]));
    assert_eq!(shared.min_positive(), Some(0.5));
    let mut removed_first = DataBounds::default();
    removed_first.merge(second);
    assert_eq!(removed_first.limits(), Some([0.5, 100.0]));
    assert_eq!(
        DataBounds::from_values([f64::NAN, f64::NEG_INFINITY]).limits(),
        None
    );
}

#[test]
fn fixed_and_empty_explicit_views_do_not_move() {
    let mut input = request(Scale::Linear);
    input.current = AxisRange::new(10.0, -10.0).unwrap();
    input.autoscale = false;
    assert!(
        !autoscale(DataBounds::from_values([100.0, 300.0]), input)
            .unwrap()
            .changed
    );
    input.autoscale = true;
    input.explicit_view = true;
    assert!(!autoscale(DataBounds::default(), input).unwrap().changed);
}

#[test]
fn margins_stickies_and_orientation() {
    let mut input = request(Scale::Linear);
    input.current = AxisRange::new(1.0, 0.0).unwrap();
    input.sticky = &[10.0, f64::NAN, 0.0];
    let result = autoscale(DataBounds::from_values([0.0, 10.0]), input).unwrap();
    assert_eq!(result.view, AxisRange::new(10.0, 0.0).unwrap());
    input.margin = -0.1;
    let result = autoscale(DataBounds::from_values([0.0, 10.0]), input).unwrap();
    assert_eq!(result.view, AxisRange::new(9.0, 1.0).unwrap());
}

#[test]
fn log_negative_data_diagnostic_and_defaults() {
    let input = request(Scale::log(10.0).unwrap());
    let result = autoscale(DataBounds::from_values([-3.0, 0.0]), input).unwrap();
    assert!(result.nonpositive_log_data);
    close(result.view.min(), 0.8912509381337456);
    close(result.view.max(), 11.220184543019636);
    assert!(
        !autoscale(DataBounds::default(), input)
            .unwrap()
            .nonpositive_log_data
    );
}

#[test]
fn scale_roundtrips_and_numeric_errors() {
    for base in [0.5, 2.0, std::f64::consts::E, 10.0, 17.0] {
        let scale = Scale::log(base).unwrap();
        for value in [1e-200, 0.1, 1.0, 123.0, 1e200] {
            close(scale.inverse(scale.forward(value).unwrap()).unwrap(), value);
        }
        assert!(scale.forward(0.0).is_err());
    }
    assert!(Scale::log(1.0).is_err());
    assert!(Scale::log(f64::NAN).is_err());
    assert!(Scale::log(10.0).unwrap().inverse(1000.0).is_err());
    let mut input = request(Scale::Linear);
    input.margin = -0.5;
    assert!(autoscale(DataBounds::default(), input).is_err());
}

#[test]
fn reversible_axis_transform() {
    use crate::solve::scale::AxisTransform;
    for scale in [Scale::Linear, Scale::log(10.0).unwrap()] {
        let transform = AxisTransform::new(
            scale,
            AxisRange::new(100.0, 1.0).unwrap(),
            AxisRange::new(40.0, 440.0).unwrap(),
        )
        .unwrap();
        close(transform.map(100.0).unwrap(), 40.0);
        close(transform.map(1.0).unwrap(), 440.0);
        for value in [0.5, 1.0, 12.0, 100.0, 200.0] {
            close(
                transform.inverse(transform.map(value).unwrap()).unwrap(),
                value,
            );
        }
    }
}

type ReferenceCase = (Option<f64>, &'static [f64], f64, &'static [f64], [f64; 2]);
include!("reference_cases.rs");

#[test]
fn matplotlib_3112_reference() {
    for (index, &(base, data, margin, sticky, expected)) in REFERENCE_CASES.iter().enumerate() {
        let mut input = request(
            base.map(|base| Scale::log(base).unwrap())
                .unwrap_or(Scale::Linear),
        );
        input.margin = margin;
        input.sticky = sticky;
        let result = autoscale(DataBounds::from_values(data.iter().copied()), input).unwrap();
        for (actual, expected) in [result.view.min(), result.view.max()]
            .into_iter()
            .zip(expected)
        {
            assert!(
                (actual - expected).abs() <= 2e-13 * expected.abs().max(1e-300),
                "case {index}: {actual} != {expected}"
            );
        }
    }
}
