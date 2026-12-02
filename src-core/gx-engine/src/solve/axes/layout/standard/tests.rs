use super::*;
use crate::solve::axes::{TickDirection, layout::Side};
struct FurnitureCase {
    axis: &'static str,
    side: &'static str,
    dpi: f64,
    pad: f64,
    automatic: bool,
    axes: [f64; 4],
    spine: [f64; 4],
    outline: Option<[f64; 4]>,
    aligned_primary: &'static [[f64; 4]],
    aligned_secondary: &'static [[f64; 4]],
    primary: &'static [[f64; 4]],
    secondary: &'static [[f64; 4]],
    label: [f64; 2],
    offset: [f64; 2],
    offset_pad: f64,
}
struct SpineCase {
    side: &'static str,
    dpi: f64,
    direction: &'static str,
    size: f64,
    first: bool,
    second: bool,
    present: u8,
    visible: bool,
    base: [f64; 4],
    result: [f64; 4],
}
include!("../../../../../../../tests/fixtures/axis-furniture-oracle/cases.rs");
struct TitleCase {
    mask: u8,
    automatic: bool,
    positions: [[f64; 2]; 3],
    boxes: [[f64; 4]; 3],
    dy: f64,
    tops: &'static [f64],
    offsets: &'static [[f64; 4]],
    inverse: [f64; 2],
    result: [[f64; 2]; 3],
}
include!("../../../../../../../tests/fixtures/axis-title-oracle/cases.rs");
fn b(v: [f64; 4]) -> Box2 {
    Box2::new(v[0], v[1], v[2], v[3])
}
fn side(v: &str) -> Side {
    match v {
        "left" => Side::Left,
        "right" => Side::Right,
        "bottom" => Side::Bottom,
        "top" => Side::Top,
        _ => panic!("invalid side"),
    }
}
#[test]
fn standard_axis_furniture_matches_official_methods() {
    for (index, c) in FURNITURE.iter().enumerate() {
        let a: Vec<_> = c.aligned_primary.iter().copied().map(b).collect();
        let z: Vec<_> = c.aligned_secondary.iter().copied().map(b).collect();
        let p: Vec<_> = c.primary.iter().copied().map(b).collect();
        let s: Vec<_> = c.secondary.iter().copied().map(b).collect();
        let out = axis_furniture(AxisFurnitureRequest {
            label_side: side(c.side),
            automatic_label: c.automatic,
            label_position: [0.37, 0.42],
            offset_position: [0.91, 0.13],
            axes: b(c.axes),
            label_spine: b(c.spine),
            outline: c.outline.map(b),
            aligned_primary: &a,
            aligned_secondary: &z,
            primary: &p,
            secondary: &s,
            offset_at_top: c.side == "top",
            label_pad_pt: c.pad,
            offset_pad_pt: c.offset_pad,
            dpi: c.dpi,
        });
        for (actual, expected) in out
            .label_position
            .into_iter()
            .zip(c.label)
            .chain(out.offset_position.into_iter().zip(c.offset))
        {
            assert!(
                (actual - expected).abs() <= 2e-12,
                "case {index} {} {} {actual} != {expected}",
                c.axis,
                c.side
            );
        }
    }
}
#[test]
fn standard_spine_extent_matches_official_padding() {
    for (index, c) in SPINES.iter().enumerate() {
        let mut ticks = Vec::new();
        if c.present & 1 != 0 {
            ticks.push(SpineTick {
                size_pt: c.size,
                direction: match c.direction {
                    "in" => TickDirection::In,
                    "out" => TickDirection::Out,
                    _ => TickDirection::InOut,
                },
                primary_visible: c.first,
                secondary_visible: c.second,
            });
        }
        if c.present & 2 != 0 {
            ticks.push(SpineTick {
                size_pt: c.size * 0.6,
                direction: TickDirection::InOut,
                primary_visible: c.first,
                secondary_visible: c.second,
            });
        }
        let out = spine_extent(b(c.base), side(c.side), c.dpi, c.visible, &ticks);
        for (actual, expected) in [out.min_x, out.min_y, out.max_x, out.max_y]
            .into_iter()
            .zip(c.result)
        {
            assert!(
                (actual - expected).abs() <= 2e-12,
                "case {index} {} {actual} != {expected}",
                c.side
            );
        }
    }
}

#[test]
fn standard_three_title_placement_matches_official_orchestration() {
    for (index, c) in TITLES.iter().enumerate() {
        let titles = std::array::from_fn(|i| TitleSeed {
            position: c.positions[i],
            has_text: c.mask & (1 << i) != 0,
            window_at_one: b(c.boxes[i]),
            tight_at_one: Some(b(c.boxes[i])),
            display_y_column: [0., c.dy],
        });
        let offsets: Vec<_> = c.offsets.iter().copied().map(b).collect();
        let out = title_positions(TitleRequest {
            automatic: c.automatic,
            titles,
            obstacle_tops: c.tops,
            offset_boxes: &offsets,
            inverse_axes_y: c.inverse,
        });
        for (a, e) in out
            .into_iter()
            .flatten()
            .zip(c.result.into_iter().flatten())
        {
            assert!((a - e).abs() <= 2e-12, "case {index}: {a} != {e}");
        }
    }
}
