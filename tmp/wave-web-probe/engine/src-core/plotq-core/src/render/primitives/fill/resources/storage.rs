//! Amortized collection-wide device storage and submitted byte shadows.
use super::super::FillError;
use crate::render::core::memory::upload::FrameUploads;

pub(super) struct Storage {
    pub buffer: Option<wgpu::Buffer>,
    capacity: u64,
    usage: wgpu::BufferUsages,
    pub bytes: Vec<u8>,
    resident: Vec<u8>,
    valid: bool,
    pub dirty: bool,
}
impl Storage {
    pub fn new(usage: wgpu::BufferUsages) -> Self {
        Self {
            buffer: None,
            capacity: 0,
            usage,
            bytes: Vec::new(),
            resident: Vec::new(),
            valid: false,
            dirty: true,
        }
    }
    pub fn reserve(&mut self, device: &wgpu::Device) -> Result<bool, FillError> {
        let size = (self.bytes.len() as u64).max(256);
        let limit = if self.usage.contains(wgpu::BufferUsages::STORAGE) {
            device.limits().max_storage_buffer_binding_size
        } else {
            device.limits().max_buffer_size
        };
        if size > limit {
            return Err(FillError::Limit("shared fill buffer"));
        }
        if self.capacity >= size {
            return Ok(false);
        }
        let capacity = size
            .checked_next_power_of_two()
            .ok_or(FillError::Limit("buffer growth"))?
            .min(limit);
        self.buffer = Some(device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("PlotQ fill collection buffer"),
            size: capacity,
            usage: self.usage | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }));
        self.capacity = capacity;
        self.valid = false;
        Ok(true)
    }
    pub fn stage(&self, queue: &wgpu::Queue, uploads: &mut FrameUploads) -> u64 {
        if self.bytes.is_empty() {
            return 0;
        }
        if self.valid && !self.dirty {
            return 0;
        }
        let range = if !self.valid || self.resident.len() != self.bytes.len() {
            0..self.bytes.len()
        } else {
            let start = self
                .bytes
                .as_chunks::<4>()
                .0
                .iter()
                .zip(self.resident.as_chunks::<4>().0.iter())
                .position(|(a, b)| a != b);
            let Some(first) = start else {
                return 0;
            };
            let last = self
                .bytes
                .as_chunks::<4>()
                .0
                .iter()
                .zip(self.resident.as_chunks::<4>().0.iter())
                .rposition(|(a, b)| a != b)
                .unwrap_or(first);
            first * 4..(last + 1) * 4
        };
        if let Some(buffer) = &self.buffer {
            uploads.write(
                queue,
                buffer,
                range.start as u64,
                &self.bytes[range.clone()],
            );
        }
        range.len() as u64
    }
    pub fn commit(&mut self) {
        if self.dirty || !self.valid {
            self.resident.clone_from(&self.bytes);
        }
        self.valid = true;
        self.dirty = false;
    }
    pub fn abort(&mut self) {
        self.valid = false;
    }
}
