use super::LinearTransform;
use crate::model::{Line2D, LineData, LineId, LineUpdate, ModelError, Point2, Revision};

/// Optional, lossy geometry for a single solid line. Keep the source authoritative.
/// The preview needs a distinct renderer ID and its own monotonic revision history.
pub struct LinePreview {
    line: Line2D,
    checked: Option<(LineId, Revision)>,
    eligible: bool,
    columns: Option<[f64; 3]>,
}

impl LinePreview {
    /// Reserve a unique ID in the caller's rendering session.
    pub fn new(id: LineId) -> Result<Self, ModelError> {
        Ok(Self {
            line: Line2D::new(id, LineData::default(), Default::default())?,
            checked: None,
            eligible: false,
            columns: None,
        })
    }

    /// Prepare before borrowing models for the frame. Y-only changes reuse the samples.
    pub fn prepare(&mut self, source: &Line2D, view: LinearTransform) -> Result<(), ModelError> {
        let points = source.data().points();
        let width = view.viewport()[0];
        let stamp = (source.id(), source.revisions().data);
        if self.checked != Some(stamp) {
            self.checked = None;
            self.columns = None;
        }
        if points.len() as f64 <= 8.0 * width {
            self.columns = None;
            return Ok(());
        }
        if self.checked.is_none() {
            self.eligible = monotone(points);
            self.checked = Some(stamp);
        }
        if !self.eligible {
            return Ok(());
        }
        let key = [view.data_origin()[0], view.data_span()[0], width];
        let mut update = LineUpdate::new(self.line.revisions().commit).with_style(source.style());
        if self.columns != Some(key) {
            self.columns = None;
            let Some(data) = sample(points, key) else {
                return Ok(());
            };
            update = update.with_data(data);
        }
        self.line.commit(update)?;
        self.columns = Some(key);
        Ok(())
    }

    /// Return prepared geometry, or None when the original line should be drawn.
    pub fn prepared(&self) -> Option<&Line2D> {
        self.columns.map(|_| &self.line)
    }

    /// Renderer resource to release when this preview is discarded.
    pub fn id(&self) -> LineId {
        self.line.id()
    }
}

fn monotone(points: &[Point2]) -> bool {
    let mut previous = points[0][0];
    let ascending = previous <= points[points.len() - 1][0];
    for &[x, y] in points {
        let reversed = if ascending {
            x < previous
        } else {
            x > previous
        };
        if !x.is_finite() || !y.is_finite() || reversed {
            return false;
        }
        previous = x;
    }
    true
}

fn sample(points: &[Point2], [origin, span, width]: [f64; 3]) -> Option<LineData> {
    // One extra bucket per side retains the adjacent endpoint of a crossing segment.
    let mut output = Vec::with_capacity(4 * (width.ceil() as usize + 2));
    let mut column = i64::MIN;
    let (mut first, mut low, mut high) = (0, 0, 0);
    for (i, &[x, y]) in points.iter().enumerate() {
        let pixel = ((x - origin) / span) * width;
        if !pixel.is_finite() {
            return None;
        }
        // Truncation equals floor inside the viewport. Collapse all negative
        // positions into one distinct bucket, including the interval (-1, 0).
        let next = if pixel < 0.0 {
            -1
        } else {
            pixel.min(width) as i64
        };
        if next != column {
            if i > 0 {
                emit(points, [first, low, high, i - 1], &mut output);
            }
            column = next;
            (first, low, high) = (i, i, i);
        } else if y < points[low][1] {
            low = i;
        } else if y > points[high][1] {
            high = i;
        }
    }
    emit(points, [first, low, high, points.len() - 1], &mut output);
    Some(LineData::from_points(output))
}

fn emit(points: &[Point2], mut indices: [usize; 4], output: &mut Vec<Point2>) {
    indices.sort_unstable();
    for (i, index) in indices.into_iter().enumerate() {
        if i == 0 || indices[i - 1] != index {
            output.push(points[index]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extrema_follow_input_order_and_boundary_neighbors_survive() {
        let points = [
            [-2., 0.],
            [-1., 1.],
            [0., 1.],
            [0.2, 9.],
            [0.3, 3.],
            [0.6, -4.],
            [0.9, 2.],
            [1., 0.],
            [2., 1.],
        ];
        let data = sample(&points, [0., 1., 1.]).unwrap();
        let expected = [0, 1, 2, 3, 5, 6, 7, 8].map(|i| points[i]);
        assert_eq!(data.points(), expected);
        let mut reverse = points;
        reverse.reverse();
        assert!(monotone(&reverse));
        let data = sample(&reverse, [0., 1., 1.]).unwrap();
        assert!(data.points().iter().eq(expected.iter().rev()));
    }

    #[test]
    fn revisions_and_horizontal_mapping_control_resampling() {
        let points: Vec<_> = (0..100).map(|i| [i as f64, 0.]).collect();
        let mut source = Line2D::new(
            LineId::new(1),
            LineData::from_points(points),
            Default::default(),
        )
        .unwrap();
        let mut preview = LinePreview::new(LineId::new(2)).unwrap();
        let view = |x, y, w| LinearTransform::new([x, x + 100.], [y, y + 1.], [w, 1.]).unwrap();
        preview.prepare(&source, view(0., 0., 2.)).unwrap();
        let revision = preview.prepared().unwrap().revisions().data;
        preview.prepare(&source, view(0., 5., 2.)).unwrap();
        assert_eq!(preview.prepared().unwrap().revisions().data, revision);
        preview.prepare(&source, view(1., 5., 2.)).unwrap();
        assert_ne!(preview.prepared().unwrap().revisions().data, revision);
        preview.prepare(&source, view(1., 5., 100.)).unwrap();
        assert!(preview.prepared().is_none());
        preview.prepare(&source, view(1., 5., 2.)).unwrap();
        let mut changed = source.data().points().to_vec();
        changed.swap(3, 4);
        source
            .commit(
                LineUpdate::new(source.revisions().commit)
                    .with_data(LineData::from_points(changed)),
            )
            .unwrap();
        preview.prepare(&source, view(1., 5., 2.)).unwrap();
        assert!(preview.prepared().is_none());
        assert_eq!(source.data().points().len(), 100);
    }
}
