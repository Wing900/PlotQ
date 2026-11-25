//! Experimental CPU depth ordering control; its tie policy is not NumPy's.

use super::camera3d::Camera3d;

/// Fixed geometry and cached descending f64 depth permutation.
pub struct DepthOrder {
    points: Vec<[f64; 3]>,
    stamp: Option<([f64; 3], [[f64; 4]; 2])>,
    entries: Vec<(f64, u32)>,
    indices: Vec<u32>,
}

impl DepthOrder {
    /// Accept finite input that fits the GPU index ABI.
    pub fn new(points: Vec<[f64; 3]>) -> Option<Self> {
        let n = points.len();
        if n > u32::MAX as usize || points.iter().flatten().any(|x| !x.is_finite()) {
            return None;
        }
        Some(Self {
            points,
            stamp: None,
            entries: Vec::with_capacity(n),
            indices: Vec::with_capacity(n),
        })
    }

    /// Rebuild only when the depth transformation changes. Reject points
    /// outside the positive-w finite diagnostic domain, preserving old order.
    pub fn update(&mut self, camera: &Camera3d) -> Option<bool> {
        let matrix = camera.local_to_clip_matrix();
        let origin = camera.data_origin();
        let rows = [matrix[2], matrix[3]];
        let stamp = (origin, rows);
        if self.stamp == Some(stamp) {
            return Some(false);
        }
        self.entries.clear();
        for (i, p) in self.points.iter().enumerate() {
            let [x, y, z] = std::array::from_fn(|d| p[d] - origin[d]);
            let eval = |r: [f64; 4]| r[0] * x + r[1] * y + r[2] * z + r[3];
            let w = eval(rows[1]);
            let depth = eval(rows[0]) / w;
            if !w.is_finite() || w <= 0. || !depth.is_finite() {
                return None;
            }
            self.entries
                .push((if depth == 0. { 0. } else { depth }, i as u32));
        }
        self.entries
            .sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
        self.indices.clear();
        self.indices.extend(self.entries.iter().map(|e| e.1));
        self.stamp = Some(stamp);
        Some(true)
    }

    /// Replace one source position without changing its storage identity.
    /// Reject invalid slots/nonfinite values without changing the cache.
    /// Returns whether the f64 source changed; changed positions invalidate sort.
    pub fn set_point(&mut self, index: usize, xyz: [f64; 3]) -> Option<bool> {
        if !xyz.iter().all(|v| v.is_finite()) {
            return None;
        }
        let point = self.points.get_mut(index)?;
        if *point == xyz {
            return Some(false);
        }
        *point = xyz;
        self.stamp = None;
        Some(true)
    }

    /// Most recent successful ordering.
    pub fn indices(&self) -> &[u32] {
        &self.indices
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solve::camera3d::{Camera3dRequest, Projection3d, solve_camera3d};

    #[test]
    fn position_patch_preserves_identity_and_invalidates_only_changes() {
        let mut order = DepthOrder::new(vec![[0.; 3], [1.; 3]]).unwrap();
        assert_eq!(order.set_point(0, [0.; 3]), Some(false));
        assert_eq!(order.set_point(2, [0.; 3]), None);
        assert_eq!(order.set_point(0, [f64::NAN; 3]), None);
        assert_eq!(order.points, vec![[0.; 3], [1.; 3]]);
        assert_eq!(order.set_point(1, [2.; 3]), Some(true));
        assert_eq!(order.points, vec![[0.; 3], [2.; 3]]);
    }

    #[test]
    fn near_ties_cache_and_invalid_w() {
        let request = Camera3dRequest {
            limits: [[-1., 1.]; 3],
            box_aspect: [4., 4., 3.],
            zoom: 1.,
            elev_deg: 0.,
            azim_deg: 0.,
            roll_deg: 0.,
            distance: 10.,
            projection: Projection3d::Orthographic,
        };
        let mut order =
            DepthOrder::new(vec![[1e-9, 0., 0.], [0., 0., 0.], [100., 0., 0.]]).unwrap();
        let a = solve_camera3d(request).unwrap();
        assert_eq!(order.update(&a), Some(true));
        assert_eq!(order.indices(), &[1, 0, 2]);
        assert_eq!(order.update(&a), Some(false));
        let b = solve_camera3d(Camera3dRequest {
            azim_deg: 180.,
            ..request
        })
        .unwrap();
        assert_eq!(order.update(&b), Some(true));
        assert_eq!(order.indices(), &[2, 0, 1]);
        let invalid = solve_camera3d(Camera3dRequest {
            projection: Projection3d::Perspective { focal_length: 1. },
            ..request
        })
        .unwrap();
        assert_eq!(order.update(&invalid), None);
        assert_eq!(order.indices(), &[2, 0, 1]);
        assert_eq!(order.update(&b), Some(false));
        assert!(DepthOrder::new(vec![[f64::NAN, 0., 0.]]).is_none());
    }
}
