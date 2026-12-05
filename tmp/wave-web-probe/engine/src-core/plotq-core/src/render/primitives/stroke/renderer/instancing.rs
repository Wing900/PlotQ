//! Connect instance resources to the renderer upload/encode lifecycle.
//! Residency and buffer ownership remain in instanced::resources.
use super::super::LineError;
use super::super::instanced::{INSTANCE_VERTICES, InstanceDescriptor, InstancedState};
use super::LineRenderer;
use crate::render::core::memory::upload::{FrameToken, UploadSource};

impl LineRenderer {
    /// Build the instanced short-line pipeline for the depth route.
    ///
    /// The depth route owns the pipeline because it is the only place that knows
    /// the depth format and compare function. Descriptor storage is created here
    /// on first use, because this renderer owns the buffer it binds.
    #[cfg(feature = "experimental-depth")]
    pub(crate) fn create_instanced_pipeline(
        &mut self,
        device: &wgpu::Device,
        color_format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
        compare: wgpu::CompareFunction,
        depth_write: bool,
    ) -> Result<wgpu::RenderPipeline, LineError> {
        let state = match self.instanced.as_mut() {
            Some(state) => state,
            None => self
                .instanced
                .insert(InstancedState::with_new_layout(device)),
        };
        super::super::instanced::create_pipeline(
            device,
            state.layout(),
            color_format,
            depth_format,
            self.sample_count,
            compare,
            depth_write,
        )
    }

    /// Upload this frame's instance descriptors and refresh the bind group.
    ///
    /// The buffer only grows, and the upload only runs when the descriptor list
    /// differs from the resident copy, so a static frame writes zero bytes. The
    /// staged descriptors carry `frame_id` and become resident on
    /// [`Self::commit_instances`] with the same token, which the frame lifecycle
    /// calls after a successful submission.
    #[cfg(feature = "experimental-depth")]
    pub(crate) fn upload_instances(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame_id: u64,
        descriptors: &[InstanceDescriptor],
    ) -> Result<(), LineError> {
        let arena_generation = self
            .arena
            .as_ref()
            .ok_or(LineError::InvalidConfiguration { name: "line arena" })?
            .generation();
        let points = self
            .arena
            .as_ref()
            .ok_or(LineError::InvalidConfiguration { name: "line arena" })?
            .points()
            .clone();
        let state = self
            .instanced
            .as_mut()
            .ok_or(LineError::InvalidConfiguration {
                name: "instanced state",
            })?;
        state.begin_frame();
        if !state.is_resident(descriptors) {
            let buffer = state
                .stage(device, FrameToken::new(frame_id), descriptors)?
                .clone();
            let bytes = state.pack_staged();
            let written = bytes.len() as u64;
            self.uploads.borrow_mut().write_sourced(
                queue,
                &buffer,
                0,
                bytes,
                UploadSource::InstanceDescriptors,
            );
            state.note_upload_bytes(written);
        }
        state.binding(device, &points, arena_generation)?;
        Ok(())
    }

    /// Mark the staged descriptors resident after a successful submission.
    ///
    /// Only the frame that staged them can confirm them: a late confirmation
    /// of an older frame leaves a newer frame's staged descriptors alone.
    #[cfg(feature = "experimental-depth")]
    pub(crate) fn commit_instances(&mut self, token: FrameToken) {
        if let Some(state) = self.instanced.as_mut() {
            state.commit(token);
        }
    }

    /// Drop staged descriptors after a failed or abandoned frame.
    ///
    /// Only the frame that staged them can abort them.
    #[cfg(feature = "experimental-depth")]
    pub(crate) fn abort_instances(&mut self, token: FrameToken) {
        if let Some(state) = self.instanced.as_mut() {
            state.abort(token);
        }
    }

    /// Encode one contiguous instanced range with the depth pipeline.
    ///
    /// The caller owns the pass, the viewport and the scissor state.
    #[cfg(feature = "experimental-depth")]
    pub(crate) fn encode_instanced_batch(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        first_instance: u32,
        instance_count: u32,
        pipeline: &wgpu::RenderPipeline,
        bind_group: &wgpu::BindGroup,
    ) -> Result<(), LineError> {
        if instance_count == 0 {
            return Ok(());
        }
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, bind_group, &[]);
        pass.draw(
            0..INSTANCE_VERTICES,
            first_instance..first_instance.saturating_add(instance_count),
        );
        Ok(())
    }

    /// Descriptor bytes the most recent frame wrote.
    #[cfg(feature = "experimental-depth")]
    pub(crate) fn instanced_upload_bytes(&self) -> u64 {
        self.instanced
            .as_ref()
            .map_or(0, InstancedState::last_upload_bytes)
    }

    /// Bind group the instanced pipeline reads this frame, if any.
    #[cfg(feature = "experimental-depth")]
    pub(crate) fn instanced_bind_group(&self) -> Option<&wgpu::BindGroup> {
        self.instanced
            .as_ref()
            .and_then(|state| state.binding_group())
    }
}
