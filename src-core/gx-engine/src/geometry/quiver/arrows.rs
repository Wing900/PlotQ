use super::{Pivot, Point2, QuiverStyle};

pub(super) fn horizontal(length: f64, style: QuiverStyle) -> ([Point2; 8], bool) {
    let length = length.clamp(0.0, 65536.0);
    let min_shaft = style.minshaft * style.headlength;
    let mut x = [
        0.0,
        length - style.headaxislength,
        length - style.headlength,
        length,
    ];
    let mut y = [0.5, 0.5, 0.5 * style.headwidth, 0.0];
    if length < min_shaft {
        let shrink = if min_shaft != 0.0 {
            length / min_shaft
        } else {
            0.0
        };
        x = [
            0.0,
            min_shaft - style.headaxislength,
            min_shaft - style.headlength,
            min_shaft,
        ];
        for value in &mut x {
            *value *= shrink;
        }
        for value in &mut y {
            *value *= shrink;
        }
    }
    let shift = match style.pivot {
        Pivot::Tail => 0.0,
        Pivot::Middle => 0.5 * x[3],
        Pivot::Tip => x[3],
    };
    let indices = [0, 1, 2, 3, 2, 1, 0, 0];
    let mut result = [[0.0; 2]; 8];
    for (i, source) in indices.into_iter().enumerate() {
        result[i] = [
            x[source] - shift,
            if (3..7).contains(&i) {
                -y[source]
            } else {
                y[source]
            },
        ];
    }
    let dot = length < style.minlength;
    if dot {
        for (i, point) in result.iter_mut().enumerate() {
            let angle = i as f64 * (std::f64::consts::PI / 3.0);
            *point = [
                angle.cos() * style.minlength * 0.5,
                angle.sin() * style.minlength * 0.5,
            ];
        }
    }
    (result, dot)
}
