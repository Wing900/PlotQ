//! Explicit status/point readback; excluded from normal display and timing.
use super::super::{CurveStatus, LineError, curve};
use super::LineRenderer;
use crate::model::PathId;

impl LineRenderer {
    /// Copy the last expansion status out of GPU memory.
    ///
    /// This is a diagnostic entry point for tests and limit reporting. It
    /// submits a 16-byte copy and waits, so it must stay outside any measured
    /// frame endpoint. A clean status means the expansion honoured the depth,
    /// per-command leaf and capacity limits; any other value means the draw for
    /// that path is suppressed instead of being silently truncated.
    pub fn read_path_status(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        id: PathId,
    ) -> Result<Option<CurveStatus>, LineError> {
        let Some(resources) = self.paths.get(&id) else {
            return Ok(None);
        };
        let Some(stats) = resources.status_buffer() else {
            return Ok(None);
        };
        let staging = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("PlotQ curve status staging"),
            size: curve::CURVE_STATS_BYTES,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("PlotQ curve status encoder"),
        });
        encoder.copy_buffer_to_buffer(stats, 0, &staging, 0, curve::CURVE_STATS_BYTES);
        queue.submit([encoder.finish()]);
        let slice = staging.slice(..);
        let (sender, receiver) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(crate::render::core::clock::Duration::from_secs(30)),
            })
            .map_err(|error| LineError::Pipeline(error.to_string()))?;
        receiver
            .recv()
            .map_err(|error| LineError::Pipeline(error.to_string()))?
            .map_err(|error| LineError::Pipeline(error.to_string()))?;
        let mut status = CurveStatus::default();
        {
            let data = slice
                .get_mapped_range()
                .map_err(|error| LineError::Pipeline(error.to_string()))?;
            if data.len() < 8 {
                return Err(LineError::InvalidConfiguration {
                    name: "curve status readback",
                });
            }
            status.bits = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
            status.points = u32::from_le_bytes([data[4], data[5], data[6], data[7]]);
            drop(data);
        }
        staging.unmap();
        Ok(Some(status))
    }

    /// Copy the expanded polyline of the last frame out of GPU memory.
    ///
    /// Diagnostic entry point for geometry verification: the returned points
    /// are anchor-local f32 pairs in command order, exactly as the emit pass
    /// wrote them, so a caller can compare the expansion against the true
    /// cubics after applying the same anchor offset and axis scale as the
    /// render pass. It submits a buffer copy and waits, so it must stay outside
    /// any measured frame endpoint. The count is clamped to the resident point
    /// capacity, which only differs from [`CurveStatus::points`] when that
    /// status reports [`CurveStatus::CAPACITY`].
    pub fn read_path_points(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        id: PathId,
    ) -> Result<Option<Vec<[f32; 2]>>, LineError> {
        let Some(status) = self.read_path_status(device, queue, id)? else {
            return Ok(None);
        };
        let Some(resources) = self.paths.get(&id) else {
            return Ok(None);
        };
        let Some(points) = resources.points_buffer() else {
            return Ok(None);
        };
        let count = status.points.min(resources.point_capacity());
        if count == 0 {
            return Ok(Some(Vec::new()));
        }
        let bytes = u64::from(count) * curve::GENERATED_POINT_STRIDE_BYTES;
        let staging = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("PlotQ curve points staging"),
            size: bytes,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("PlotQ curve points encoder"),
        });
        encoder.copy_buffer_to_buffer(points, 0, &staging, 0, bytes);
        queue.submit([encoder.finish()]);
        let slice = staging.slice(..);
        let (sender, receiver) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(crate::render::core::clock::Duration::from_secs(30)),
            })
            .map_err(|error| LineError::Pipeline(error.to_string()))?;
        receiver
            .recv()
            .map_err(|error| LineError::Pipeline(error.to_string()))?
            .map_err(|error| LineError::Pipeline(error.to_string()))?;
        let mut result = Vec::new();
        {
            let data = slice
                .get_mapped_range()
                .map_err(|error| LineError::Pipeline(error.to_string()))?;
            result
                .try_reserve_exact(count as usize)
                .map_err(|_| LineError::AllocationFailed)?;
            for chunk in data.as_chunks::<8>().0 {
                result.push([
                    f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]),
                    f32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]),
                ]);
            }
            drop(data);
        }
        staging.unmap();
        Ok(Some(result))
    }
}
