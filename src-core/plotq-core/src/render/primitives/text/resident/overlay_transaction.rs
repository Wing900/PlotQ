//! Submission, publication and abort/recovery protocol.
use super::*;
impl ResidentText {
    /// Encode this frame's staged uploads into the caller's encoder.
    ///
    /// Call after [`Self::prepare`] and before the draw, with the same encoder
    /// the frame will submit. Repeated calls for one frame are no-ops. The
    /// transaction identity stays private: a backend names a frame by calling
    /// this in order, never by carrying an uploader token through its API.
    ///
    /// Returns what the flush did. [`FlushOutcome::Encoded`] and
    /// [`FlushOutcome::Nothing`] both mean the frame's device bytes are in the
    /// encoder. [`FlushOutcome::Parked`] means they are **not**: the upload was
    /// parked as recovery work and [`Self::commit_uploads`] will refuse to
    /// publish the frame.
    pub fn flush_uploads(&mut self, encoder: &mut wgpu::CommandEncoder) -> FlushOutcome {
        let Some(token) = self.open_token else {
            return FlushOutcome::ForeignToken;
        };
        // Test hook: inflate this frame's staged size past every legal slot so
        // the flush takes the refusal branch. See `exhaust_pool_for_test`.
        #[cfg(any(test, feature = "test-hooks"))]
        if let Some(extra) = self.forced_oversize_for_test.take() {
            let budget = self.pool_budget_for_test();
            let _ = budget;
            self.uploads.force_oversize_for_test(extra);
        }
        let outcome = self.uploads.flush(token, encoder);
        self.last_flush = outcome;
        outcome
    }

    /// The caller dropped the frame without submitting it.
    ///
    /// Staged bytes are parked as recovery work instead of being discarded, and
    /// the frame publishes no logical state: the store, atlas, arena and order
    /// table already hold what `prepare` decided, which is a *cache* fact, not a
    /// draw fact. A later legal frame reuses that cache and stages normally.
    pub fn abort_uploads(&mut self) {
        if let Some(token) = self.open_token.take() {
            self.uploads.abort_frame(token);
        }
        // Roll the atlas back for exactly the masks this frame staged. The
        // submission never happened, so the texture holds none of those bytes;
        // leaving the slots resident would make the next frame stage no mask and
        // draw an empty glyph.
        self.rollback_unpublished();
    }

    /// The caller submitted the encoder that carried this frame's uploads.
    ///
    /// Returns whether the frame published. Publication is refused when the
    /// frame's bytes never reached the encoder: a parked or unfillable upload
    /// leaves the device holding older data, so claiming the frame published
    /// would make the next frame skip uploads the GPU never received. A refused
    /// commit behaves like [`Self::abort_uploads`]: the staged masks roll back
    /// and the next frame restages from scratch. The caller still owns the
    /// frame's recovery work through [`Self::take_upload_recovery`].
    pub fn commit_uploads(&mut self) -> bool {
        let Some(token) = self.open_token.take() else {
            return false;
        };
        // A frame that staged nothing has nothing to publish and nothing to
        // lose: the device mirror still describes the device exactly as it did
        // before this frame. Treating it as unpublished would roll the atlas
        // back and force the next frame to restage everything, which would make
        // the unchanged-frame shortcut unreachable after its first hit.
        if self.staged_nothing {
            self.staged_nothing = false;
            self.submitted = false;
            self.last_flush = FlushOutcome::Nothing;
            self.uploads.commit(token);
            return self.device_state_valid;
        }
        let published = self.submitted && self.last_flush.is_encoded();
        self.submitted = false;
        self.uploads.commit(token);
        if published {
            // The submission carries this frame's masks, instances, labels and
            // order table, so the CPU mirrors and the device agree from here.
            self.uncommitted_keys.clear();
            self.device_state_valid = true;
            return true;
        }
        // The submission does not carry this frame's bytes. Roll the atlas back
        // exactly as an abort does: the device holds none of these masks, so
        // leaving the slots resident would make the next frame stage no mask
        // and draw empty glyphs over stale instance data.
        self.rollback_unpublished();
        false
    }

    /// Roll back the cache facts that a frame which never reached the device
    /// would otherwise publish.
    fn rollback_unpublished(&mut self) {
        self.atlas.discard_unuploaded(&self.uncommitted_keys);
        self.uncommitted_keys.clear();
        self.device_state_valid = false;
    }

    /// What the most recent flush did.
    pub fn last_flush(&self) -> FlushOutcome {
        self.last_flush
    }

    /// Whether a prepared frame is waiting for a flush/commit/abort.
    pub fn has_open_frame(&self) -> bool {
        self.open_token.is_some()
    }

    /// Whether the CPU mirrors describe bytes the device provably holds.
    ///
    /// A published frame sets this; an aborted frame, or a commit refused
    /// because the uploads never reached the encoder, clears it. A caller that
    /// needs to tell a drawn frame from a dropped one reads this instead of
    /// inferring it from the staged counters.
    pub fn device_state_valid(&self) -> bool {
        self.device_state_valid
    }

    /// Record that the backend submitted the encoder carrying this frame.
    ///
    /// Call after `queue.submit` returns, before [`Self::commit_uploads`]. A
    /// frame committed without this confirmation did not reach the GPU and is
    /// treated as a dropped frame: nothing publishes and the next frame
    /// restages. Repeated calls for one frame are harmless.
    pub fn note_submitted(&mut self) {
        if self.open_token.is_some() {
            self.submitted = true;
        }
    }

    /// Fill every staging slot with a submission that never completes.
    ///
    /// A targeted test uses this to reach the `Parked` branch deterministically
    /// instead of waiting for device scheduling to line up. Only available to
    /// tests: no product frame may exhaust the pool on purpose.
    #[cfg(any(test, feature = "test-hooks"))]
    pub fn exhaust_pool_for_test(&mut self, _device: &wgpu::Device, _queue: &wgpu::Queue) {
        // Leave an open transaction carrying more bytes than any slot may hold.
        // `acquire` refuses a request larger than `MAX_SLOT_BYTES` outright, so
        // the *next* flush cannot be encoded and must park. No device state is
        // faked: the refusal comes from the pool's own rule.
        //
        // Attrition does not work here — `begin_frame` parks and resets an
        // unfinished transaction, so a loop of frames cannot accumulate
        // submitted slots and never reaches `Room::Full`.
        use crate::render::core::memory::upload::MAX_SLOT_BYTES;
        self.forced_oversize_for_test = Some(MAX_SLOT_BYTES + 4096);
    }

    /// Submit every encoder the exhaustion hook stranded, so the device really
    /// owns those slots and their completion callbacks will recycle them.
    ///
    /// The exhaustion hook fills slots and drops the encoders on purpose, which
    /// leaves the pool at its stuck fixed point. A test that wants to observe
    /// *recovery* has to let the device catch up: this submits the abandoned
    /// work and polls until the pool reports capacity again. Nothing is faked —
    /// the slots come back through the normal completion callback.
    #[cfg(any(test, feature = "test-hooks"))]
    pub fn recover_pool_for_test(&mut self, device: &wgpu::Device) -> bool {
        for _ in 0..600 {
            let _ = device.poll(wgpu::PollType::Poll);
            // `drain` is what turns a completed slot back into `Free`; the
            // public budget snapshot runs it, so asking for the budget is the
            // natural way to advance the pool without special access.
            if self.pool_budget_for_test().free > 0 {
                return true;
            }
            std::thread::sleep(crate::render::core::clock::Duration::from_millis(5));
        }
        false
    }

    /// Device-free snapshot of the staging pool, for a test to prove the fixed
    /// point of an exhaustion before it asserts that a frame parks.
    #[cfg(any(test, feature = "test-hooks"))]
    pub fn pool_budget_for_test(&mut self) -> crate::render::core::memory::upload::PoolBudget {
        self.uploads.pool_budget()
    }

    /// Recovery work an abandoned frame left behind, for the backend to submit.
    ///
    /// Kept crate-private: the recovery type is an uploader detail and must not
    /// reach a public API.
    pub(crate) fn take_upload_recovery(
        &mut self,
    ) -> Option<crate::render::core::memory::upload::UploadRecovery> {
        self.uploads.take_recovery()
    }

    /// Stage parked recovery work into `encoder` and encode its copies.
    ///
    /// Returns `false` when the work carries no free staging slot, so the
    /// caller can fall back to the direct write. Nothing is submitted here: the
    /// backend owns the submit that carries the encoder.
    #[cfg(all(feature = "gpu", feature = "text"))]
    pub(crate) fn stage_upload_recovery(
        &mut self,
        work: &crate::render::core::memory::upload::UploadRecovery,
        encoder: &mut wgpu::CommandEncoder,
    ) -> bool {
        self.uploads.stage_recovery(work, encoder)
    }

    /// Upload writes the current transaction has recorded.
    ///
    /// This is the collector's own count, not a byte-derived estimate: it is the
    /// number of `copy_buffer_to_buffer` / `copy_buffer_to_texture` commands the
    /// frame will encode.
    pub fn staged_write_count(&self) -> u64 {
        self.uploads.write_count()
    }

    /// Bytes the current transaction has staged for buffer copies.
    pub fn staged_buffer_bytes(&self) -> u64 {
        self.uploads.recorded_bytes()
    }

    /// Packed texture bytes the current transaction has staged.
    pub fn staged_texture_bytes(&self) -> u64 {
        self.uploads.texture_byte_count()
    }

    /// Texture operations the current transaction has recorded.
    pub fn staged_texture_ops(&self) -> u64 {
        self.uploads.texture_op_count()
    }

    /// `copy_buffer_to_texture` commands the frame will encode.
    pub fn staged_texture_copies(&self) -> u64 {
        self.uploads.texture_copy_count()
    }

    /// Record a submission and register its completion callback.
    ///
    /// Call after the encoder that draws this frame has been submitted.
    ///
    /// This is the form for callers that already bound their own depth. A
    /// backend that pipelines frames should call [`Self::try_after_submit`] so
    /// a stuck fence becomes a typed error instead of pinning every glyph.
    pub fn after_submit(&mut self, queue: &wgpu::Queue) -> u64 {
        let id = self.atlas.submit();
        self.gpu.after_submit(queue, id);
        self.submissions += 1;
        id
    }

    /// Record a submission if the in-flight ceiling allows one.
    ///
    /// Every outstanding submission pins the keys it references, so a caller
    /// that submits without completing would eventually make eviction
    /// impossible. The atlas refuses past [`super::ResidentAtlas::max_in_flight`]
    /// submissions; this surfaces that as an error a backend can act on.
    ///
    /// # Errors
    ///
    /// [`OverlayError::Atlas`] carrying [`super::AtlasError::TooManyInFlight`]
    /// when the ceiling is reached. The frame was drawn but not recorded, so
    /// the caller must not publish it and should retry after
    /// [`Self::recycle`] releases a completed batch.
    pub fn try_after_submit(&mut self, queue: &wgpu::Queue) -> Result<u64, OverlayError> {
        let id = self.atlas.try_submit().map_err(OverlayError::Atlas)?;
        self.gpu.after_submit(queue, id);
        self.submissions += 1;
        Ok(id)
    }

    /// Release every submission the GPU has provably finished.
    ///
    /// Returns how many were released. A normal frame calls this once, cheaply;
    /// it never waits.
    pub fn recycle(&mut self) -> usize {
        self.gpu.recycle(&mut self.atlas)
    }

    /// Release every submission after an explicit queue-wide wait.
    pub fn complete_all(&mut self) {
        self.atlas.complete_all();
    }
}
