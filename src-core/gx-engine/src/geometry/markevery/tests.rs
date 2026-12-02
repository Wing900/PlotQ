use super::*;

type SelectionCase = (
    &'static [[f64; 2]],
    f64,
    f64,
    [f64; 6],
    [f64; 2],
    &'static [usize],
);
include!("selection_reference.rs");
const IDENTITY: [f64; 6] = [1., 0., 0., 1., 0., 0.];

#[test]
fn display_sampling_matches_matplotlib_including_tiny_spacing() {
    assert_eq!(REFERENCE.len(), 360);
    for (case, &(points, start, step, affine, size, expected)) in REFERENCE.iter().enumerate() {
        let actual =
            select_markers(points, MarkEvery::Distance { start, step }, affine, size).unwrap();
        assert_eq!(actual, expected, "reference case {case}");
    }
}

#[test]
fn indexing_slices_and_finite_filtering_preserve_source_order() {
    let points = [[0., 1.], [1., 2.], [f64::NAN, 0.], [3., 4.], [4., 5.]];
    let select = |selection| select_markers(&points, selection, IDENTITY, [1., 1.]).unwrap();
    assert_eq!(select(MarkEvery::All), [0, 1, 3, 4]);
    assert_eq!(select(MarkEvery::Indices(&[-1, 0, 3, 3, 2])), [4, 0, 3, 3]);
    assert_eq!(
        select(MarkEvery::Mask(&[true, false, true, true, false])),
        [0, 3]
    );
    assert_eq!(
        select(MarkEvery::Slice {
            start: None,
            stop: None,
            step: -1
        }),
        [4, 3, 1, 0]
    );
    assert_eq!(
        select(MarkEvery::Slice {
            start: Some(-2),
            stop: Some(-6),
            step: -2
        }),
        [3, 1]
    );
    assert_eq!(
        select(MarkEvery::Slice {
            start: Some(-100),
            stop: Some(100),
            step: 2
        }),
        [0, 4]
    );
    assert!(
        select(MarkEvery::Slice {
            start: None,
            stop: Some(-1),
            step: -1
        })
        .is_empty()
    );
    assert!(
        select_markers(
            &[],
            MarkEvery::Slice {
                start: None,
                stop: None,
                step: -1
            },
            IDENTITY,
            [1., 1.]
        )
        .unwrap()
        .is_empty()
    );
}

#[test]
fn distance_ties_and_coincident_vertices_select_the_first() {
    let points = [[0., 0.], [0., 0.], [2., 0.], [2., 0.], [4., 0.]];
    assert_eq!(
        select_markers(
            &points,
            MarkEvery::Distance {
                start: 1.,
                step: 2.
            },
            IDENTITY,
            [1., 0.]
        )
        .unwrap(),
        [0, 2]
    );
    assert!(
        select_markers(
            &[[1., 1.]; 3],
            MarkEvery::Distance {
                start: 0.,
                step: 0.1
            },
            IDENTITY,
            [1., 1.]
        )
        .unwrap()
        .is_empty()
    );
}

#[test]
fn invalid_sampling_has_typed_errors() {
    let points = [[0., 0.]];
    assert_eq!(
        select_markers(&points, MarkEvery::Indices(&[-2]), IDENTITY, [1., 1.]),
        Err(MarkerSelectionError::Index)
    );
    assert_eq!(
        select_markers(&points, MarkEvery::Mask(&[]), IDENTITY, [1., 1.]),
        Err(MarkerSelectionError::MaskLength)
    );
    assert_eq!(
        select_markers(
            &points,
            MarkEvery::Slice {
                start: None,
                stop: None,
                step: 0
            },
            IDENTITY,
            [1., 1.]
        ),
        Err(MarkerSelectionError::Step)
    );
    assert_eq!(
        select_markers(
            &points,
            MarkEvery::Distance {
                start: 0.,
                step: 0.
            },
            IDENTITY,
            [1., 1.]
        ),
        Err(MarkerSelectionError::Step)
    );
}
