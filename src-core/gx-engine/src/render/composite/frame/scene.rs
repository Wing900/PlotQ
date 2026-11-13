//! Single-sample encoded scene texture owned by the frame executor.
//!
//! The scene is `Rgba8Unorm` with one sample. Anti-aliasing comes from the
//! coverage attachment and is resolved before the composite reads it, so the
//! scene never needs a multisample resolve of its own. The texture is also
//! `COPY_SRC` so the explicit export path can copy it after the caller obtains
//! authorization; nothing in this module copies or maps it.
//!
//! Replacement is transactional: the new texture and view are created under
//! validation and out-of-memory error scopes before the executor commits them.
//! A failure leaves the previous scene in place.

use super::FrameError;

/// Identity of the scene generation that was last submitted successfully.
///
/// The scene texture exists as soon as the executor is created. Only a frame
/// whose command buffer reached `Queue::submit` may be exported, and a replaced
/// scene starts with no valid identity. Keeping this separate from the texture
/// makes "exists" and "was drawn" different questions.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct SceneSubmission {
    generation: Option<u64>,
}

impl SceneSubmission {
    /// Record a successful submission of `generation`.
    pub(super) fn mark(&mut self, generation: u64) {
        self.generation = Some(generation);
    }

    /// Forget the identity because the scene texture was replaced or released.
    pub(super) fn invalidate(&mut self) {
        self.generation = None;
    }

    /// Whether `current` is the scene generation that was last submitted.
    pub(super) fn allows(self, current: Option<u64>) -> bool {
        match (self.generation, current) {
            (Some(submitted), Some(current)) => submitted == current,
            _ => false,
        }
    }
}

/// Encoded scene texture and its single view.
pub(super) struct SceneTarget {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    width: u32,
    height: u32,
    generation: u64,
}

impl SceneTarget {
    /// Create one single-sample `Rgba8Unorm` scene.
    ///
    /// # Errors
    ///
    /// [`FrameError::SceneAllocation`] when texture or view creation reports a
    /// validation or out-of-memory error. The caller keeps its previous target.
    pub(super) fn create(
        device: &wgpu::Device,
        width: u32,
        height: u32,
        generation: u64,
    ) -> Result<Self, FrameError> {
        let validation_scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let allocation_scope = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("GX C04 encoded scene"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: super::super::SCENE_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let allocation_error = pollster::block_on(allocation_scope.pop());
        let validation_error = pollster::block_on(validation_scope.pop());
        if let Some(error) = allocation_error.or(validation_error) {
            return Err(FrameError::SceneAllocation(error.to_string()));
        }
        Ok(Self {
            texture,
            view,
            width,
            height,
            generation,
        })
    }

    /// Scene colour view for the composite and present passes.
    pub(super) fn view(&self) -> &wgpu::TextureView {
        &self.view
    }

    /// Scene texture, exposed to the integration owner's explicit export path.
    pub(super) fn texture(&self) -> &wgpu::Texture {
        &self.texture
    }

    /// Physical width in pixels.
    pub(super) const fn width(&self) -> u32 {
        self.width
    }

    /// Physical height in pixels.
    pub(super) const fn height(&self) -> u32 {
        self.height
    }

    /// Monotonic identity of this texture; changes when the scene is replaced.
    pub(super) const fn generation(&self) -> u64 {
        self.generation
    }
}

#[cfg(test)]
mod tests {
    use super::SceneSubmission;

    #[test]
    fn first_failure_rejects_export() {
        // A newly created scene exists but was never submitted.
        let submission = SceneSubmission::default();
        assert!(!submission.allows(Some(1)));
        // `encode_frame` failed before submit; the scene generation is still 1.
        assert!(!submission.allows(Some(1)));
        assert!(!submission.allows(None));
    }

    #[test]
    fn successful_submission_allows_export_of_its_own_generation() {
        let mut submission = SceneSubmission::default();
        submission.mark(1);
        assert!(submission.allows(Some(1)));
        assert!(!submission.allows(Some(2)));
        assert!(!submission.allows(None));
    }

    #[test]
    fn replacement_scene_does_not_inherit_the_previous_submission() {
        // Frame A is submitted, then a target/background change creates frame
        // B; B's encode fails before submit. B must not be exportable.
        let mut submission = SceneSubmission::default();
        submission.mark(1);
        assert!(submission.allows(Some(1)));
        submission.invalidate();
        assert!(!submission.allows(Some(2)));
        assert!(!submission.allows(Some(1)));
    }

    #[test]
    fn release_rejects_export() {
        let mut submission = SceneSubmission::default();
        submission.mark(7);
        submission.invalidate();
        assert!(!submission.allows(None));
    }
}
