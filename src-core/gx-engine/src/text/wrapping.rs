//! Standard word wrapping driven by a renderer measurement callback.

/// Failure before a complete wrapped string can be published.
#[derive(Debug)]
pub enum WrapError<E> {
    /// Renderer measurement preserves its original error type.
    Measurement(E),
    /// Output or candidate buffer allocation failed.
    Allocation,
}

/// Greedy space-delimited wrapping, preserving empty words and explicit lines.
/// The callback order matches Text._get_wrapped_text, including single-word
/// lines that never invoke the renderer.
pub fn wrap_text<E>(
    text: &str,
    width: f64,
    mut measure: impl FnMut(&str) -> Result<f64, E>,
) -> Result<String, WrapError<E>> {
    let mut output = String::new();
    output
        .try_reserve(text.len())
        .map_err(|_| WrapError::Allocation)?;
    let mut first = true;
    for line in text.split('\n') {
        let mut words = Vec::new();
        words
            .try_reserve(line.bytes().filter(|b| *b == b' ').count() + 1)
            .map_err(|_| WrapError::Allocation)?;
        words.extend(line.split(' '));
        let mut start = 0;
        while start < words.len() {
            let mut candidate = String::new();
            candidate
                .try_reserve(line.len())
                .map_err(|_| WrapError::Allocation)?;
            candidate.push_str(words[start]);
            let mut end = start + 1;
            while end < words.len() {
                let previous_length = candidate.len();
                candidate.push(' ');
                candidate.push_str(words[end]);
                if measure(&candidate).map_err(WrapError::Measurement)? > width {
                    candidate.truncate(previous_length);
                    break;
                }
                end += 1;
            }
            if !first {
                output.try_reserve(1).map_err(|_| WrapError::Allocation)?;
                output.push('\n');
            }
            output
                .try_reserve(candidate.len())
                .map_err(|_| WrapError::Allocation)?;
            output.push_str(&candidate);
            first = false;
            start = end;
        }
    }
    Ok(output)
}

/// Distance to one rotated figure boundary, preserving upstream branch order.
pub fn distance_to_box(rotation: f64, position: [f64; 2], bounds: [f64; 4]) -> f64 {
    let [x, y] = position;
    let [x0, y0, x1, y1] = bounds;
    let (a, b) = if rotation > 270. {
        let q = rotation - 270.;
        (
            (y - y0) / q.to_radians().cos(),
            (x1 - x) / (90. - q).to_radians().cos(),
        )
    } else if rotation > 180. {
        let q = rotation - 180.;
        (
            (x - x0) / q.to_radians().cos(),
            (y - y0) / (90. - q).to_radians().cos(),
        )
    } else if rotation > 90. {
        let q = rotation - 90.;
        (
            (y1 - y) / q.to_radians().cos(),
            (x - x0) / (90. - q).to_radians().cos(),
        )
    } else {
        (
            (x1 - x) / rotation.to_radians().cos(),
            (y1 - y) / (90. - rotation).to_radians().cos(),
        )
    };
    if b < a { b } else { a }
}

/// Maximum line width after measuring the two directed boundary distances.
pub fn available_width(
    left: f64,
    right: f64,
    alignment: super::line_layout::HorizontalAlignment,
) -> f64 {
    use super::line_layout::HorizontalAlignment::*;
    match alignment {
        Left => left,
        Right => right,
        Center => 2. * if right < left { right } else { left },
    }
}
