//! Formal model regression cases; execution requires an explicit user request.

use matplotlib_gx_core::geometry::finite_runs;
use matplotlib_gx_core::model::{Line2D, LineData, LineId, LineStyle, LineUpdate, ModelError};

fn line() -> Result<Line2D, ModelError> {
    Line2D::new(
        LineId::new(7),
        LineData::from_points(vec![[0.0, 0.0], [1.0, 1.0]]),
        LineStyle::default(),
    )
}

#[test]
fn invalid_style_rolls_back_combined_update() -> Result<(), ModelError> {
    let mut line = line()?;
    let before = line.revisions();
    let pointer = line.data().points().as_ptr();
    let result = line.commit(
        LineUpdate::new(before.commit)
            .with_data(LineData::default())
            .with_style(LineStyle {
                width_points: f64::NAN,
                ..line.style()
            }),
    );
    assert!(matches!(result, Err(ModelError::InvalidWidth { .. })));
    assert_eq!(line.revisions(), before);
    assert_eq!(line.data().points().as_ptr(), pointer);
    assert_eq!(line.data().points().len(), 2);
    assert_eq!(line.style(), LineStyle::default());
    Ok(())
}

#[test]
fn stale_update_cannot_overwrite_newer_input() -> Result<(), ModelError> {
    let mut line = line()?;
    let stale = line.revisions().commit;
    let current = line.commit(LineUpdate::new(stale).with_data(LineData::default()))?;
    let result = line.commit(LineUpdate::new(stale).with_style(LineStyle {
        visible: false,
        ..line.style()
    }));
    assert!(matches!(result, Err(ModelError::RevisionConflict { .. })));
    assert_eq!(line.revisions(), current);
    assert!(line.style().visible);
    Ok(())
}

#[test]
fn style_update_preserves_data_allocation_and_stamp() -> Result<(), ModelError> {
    let mut line = line()?;
    let before = line.revisions();
    let pointer = line.data().points().as_ptr();
    let current = line.commit(LineUpdate::new(before.commit).with_style(LineStyle {
        visible: false,
        ..line.style()
    }))?;
    assert_eq!(current.data, before.data);
    assert_eq!(current.style, current.commit);
    assert!(current.commit > before.commit);
    assert_eq!(line.data().points().as_ptr(), pointer);
    Ok(())
}

#[test]
fn data_replacement_takes_ownership_and_leaves_style_stamp() -> Result<(), ModelError> {
    let mut line = line()?;
    let points = vec![[2.0, 3.0], [4.0, 5.0]];
    let pointer = points.as_ptr();
    let before = line.revisions();
    let current =
        line.commit(LineUpdate::new(before.commit).with_data(LineData::from_points(points)))?;
    assert_eq!(line.data().points().as_ptr(), pointer);
    assert_eq!(current.data, current.commit);
    assert_eq!(current.style, before.style);
    Ok(())
}

#[test]
fn empty_or_identical_style_update_does_not_advance_revision() -> Result<(), ModelError> {
    let mut line = line()?;
    let before = line.revisions();
    assert_eq!(line.commit(LineUpdate::new(before.commit))?, before);
    assert_eq!(
        line.commit(LineUpdate::new(before.commit).with_style(line.style()))?,
        before
    );
    Ok(())
}

#[test]
fn nonfinite_coordinates_break_paths_without_joining_across_gaps() {
    let data = LineData::from_points(vec![
        [f64::NAN, 0.0],
        [0.0, 0.0],
        [1.0, 1.0],
        [2.0, f64::INFINITY],
        [3.0, 3.0],
        [f64::NEG_INFINITY, 0.0],
        [4.0, 4.0],
        [5.0, 5.0],
    ]);
    let runs: Vec<_> = finite_runs(&data).collect();
    assert_eq!(
        runs,
        vec![&[[0.0, 0.0], [1.0, 1.0]][..], &[[4.0, 4.0], [5.0, 5.0]][..]]
    );
}

#[test]
fn mismatched_xy_lengths_are_rejected() {
    assert!(matches!(
        LineData::from_xy(&[1.0], &[]),
        Err(ModelError::CoordinateLengthMismatch { x: 1, y: 0 })
    ));
}

#[test]
fn invalid_color_is_rejected_at_creation() {
    let result = Line2D::new(
        LineId::new(0),
        LineData::default(),
        LineStyle {
            color: [0.0, 0.0, 0.0, f32::INFINITY],
            ..LineStyle::default()
        },
    );
    assert!(matches!(
        result,
        Err(ModelError::InvalidColorChannel { channel: 3, .. })
    ));
}
