//! Reusable, uniformly spaced f64 abscissae. The committed Y buffer never
//! aliases a producer buffer. Only consumers of points() need interleaved XY.
use super::{Line2D, LineData, ModelError, Point2};
use std::sync::{Arc, OnceLock};

#[derive(Debug)]
pub(crate) struct SampleAxis {
    pub origin: f64,
    pub step: f64,
    #[cfg(feature = "gpu")]
    pub extent: f64,
    #[cfg(feature = "gpu")]
    pub cached: Option<Vec<f32>>,
    #[cfg(feature = "gpu")]
    pub packed: bool,
}

#[derive(Debug)]
pub(super) struct Samples {
    axis: Arc<SampleAxis>,
    y: Vec<f64>,
    expanded: OnceLock<Vec<Point2>>,
}

impl Samples {
    pub(super) fn points(&self) -> &[Point2] {
        self.expanded.get_or_init(|| {
            self.y
                .iter()
                .enumerate()
                .map(|(i, &y)| [self.axis.origin + self.axis.step * i as f64, y])
                .collect()
        })
    }
}

impl LineData {
    /// Own finite Y samples with X[i] = origin + step * i. Step can be negative.
    /// Empty data and a zero step are rejected. Rounded X collisions retain
    /// ordinary XY topology and duplicate handling.
    pub fn sampled(origin: f64, step: f64, y: Vec<f64>) -> Result<Self, ModelError> {
        if y.is_empty()
            || !origin.is_finite()
            || !step.is_finite()
            || step == 0.
            || !y.iter().all(|v| v.is_finite())
        {
            return Err(ModelError::InvalidSamples);
        }
        let last = origin + step * (y.len() - 1) as f64;
        if !last.is_finite() {
            return Err(ModelError::InvalidSamples);
        }
        #[cfg(feature = "gpu")]
        let (packed, cached) = axis_layout(origin, step, y.len())?;
        let axis = Arc::new(SampleAxis {
            origin,
            step,
            #[cfg(feature = "gpu")]
            extent: (last - origin).abs(),
            #[cfg(feature = "gpu")]
            cached,
            #[cfg(feature = "gpu")]
            packed,
        });
        Ok(Self {
            points: Vec::new(),
            samples: Some(Box::new(Samples {
                axis,
                y,
                expanded: OnceLock::new(),
            })),
        })
    }

    /// Count logical samples without expanding regular X.
    pub fn len(&self) -> usize {
        self.samples
            .as_ref()
            .map_or(self.points.len(), |s| s.y.len())
    }
    /// Whether this input contains no points.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[cfg(feature = "gpu")]
    pub(crate) fn packed_samples(&self) -> Option<(&Arc<SampleAxis>, &[f64])> {
        let s = self.samples.as_ref()?;
        s.axis.packed.then_some((&s.axis, &s.y))
    }

    pub(super) fn expand(&mut self) {
        if let Some(s) = self.samples.take() {
            s.points();
            self.points = s.expanded.into_inner().unwrap_or_default();
        }
    }
}

#[cfg(feature = "gpu")]
fn axis_layout(origin: f64, step: f64, n: usize) -> Result<(bool, Option<Vec<f32>>), ModelError> {
    // Short lines use the normal XY path, including two-point instancing.
    if !(32768..=1 << 24).contains(&n) || !cfg!(target_endian = "little") {
        return Ok((false, None));
    }
    let x = |i: usize| ((origin + step * i as f64) - origin) as f32;
    let mut previous = 0.;
    let mut cache = !(step as f32).is_normal();
    for i in 1..n {
        let next = x(i);
        if !next.is_finite() || next == previous {
            return Ok((false, None));
        }
        cache |= next != i as f32 * step as f32;
        previous = next;
    }
    if !cache {
        return Ok((true, None));
    }
    let mut encoded = Vec::new();
    encoded
        .try_reserve_exact(n)
        .map_err(|_| ModelError::PointAllocationFailed)?;
    encoded.extend((0..n).map(x));
    Ok((true, Some(encoded)))
}

impl Line2D {
    /// Exchange an ordinary XY buffer with the caller. Both buffers stay
    /// untouched on error. A sampled line must first be replaced with XY.
    pub fn exchange_points(&mut self, points: &mut Vec<Point2>) -> Result<(), ModelError> {
        if self.data.samples.is_some() {
            return Err(ModelError::InvalidSamples);
        }
        let next = self.next_revision()?;
        std::mem::swap(points, &mut self.data.points);
        self.patch = None;
        self.revisions.commit = next;
        self.revisions.data = next;
        Ok(())
    }

    /// Exchange finite ordinates, keeping X fixed. Reject length changes.
    pub fn exchange_y(&mut self, y: &mut Vec<f64>) -> Result<(), ModelError> {
        let next = self.next_revision()?;
        let s = self
            .data
            .samples
            .as_mut()
            .ok_or(ModelError::InvalidSamples)?;
        if y.len() != s.y.len() || !y.iter().all(|p| p.is_finite()) {
            return Err(ModelError::InvalidSamples);
        }
        std::mem::swap(y, &mut s.y);
        s.expanded.take();
        self.patch = None;
        self.revisions.commit = next;
        self.revisions.data = next;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{LineId, LineStyle};
    #[test]
    fn exchange_failure_preserves_revision_and_buffers() -> Result<(), ModelError> {
        assert!(LineData::sampled(0., 0., vec![1.]).is_err());
        assert!(LineData::sampled(0., 1., vec![]).is_err());
        let mut line = Line2D::new(
            LineId::new(1),
            LineData::sampled(1., -1., vec![2., 3.])?,
            LineStyle::default(),
        )?;
        let before = line.revisions();
        let mut y = vec![1., f64::INFINITY];
        assert!(line.exchange_y(&mut y).is_err());
        assert_eq!(y, [1., f64::INFINITY]);
        assert_eq!(line.revisions(), before);
        assert_eq!(line.data().points(), &[[1., 2.], [0., 3.]]);
        line.append_points(&[[-1., 4.]])?;
        let mut xy = vec![[4., 4.]];
        line.exchange_points(&mut xy)?;
        assert_eq!(xy, [[1., 2.], [0., 3.], [-1., 4.]]);
        assert_eq!(line.data().points(), &[[4., 4.]]);
        Ok(())
    }
}
