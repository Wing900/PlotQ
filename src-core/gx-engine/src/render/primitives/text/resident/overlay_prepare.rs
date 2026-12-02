//! Changed-frame orchestration: local layouts, descriptor synchronization and
//! staging. Fast motion bypasses this entire module.
use super::*;
impl ResidentText {
    pub(super) fn prepare_changed(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        service: &mut TextService,
        labels: &[OverlayLabel],
        calls_before: u64,
    ) -> Result<FrameState, OverlayError> {
        let modes: Vec<bool> = labels.iter().map(glyphs::axis_eligible).collect();
        let families = self.collect_frame_keys(service, labels, &modes)?;
        let grows_before = self.atlas.stats().grows;
        let mut staged = self.resolve_frame(service, labels, &modes)?;
        if self.atlas.stats().grows != grows_before {
            self.device_state_valid = false;
            self.glyph_scratch = std::mem::take(&mut staged.glyphs_by_label);
            staged = self.resolve_frame(service, labels, &modes)?;
        }
        self.rebuild_grown_atlas(device, service, &mut staged)?;
        self.frame_keys.retain(|key| self.atlas.contains(key));
        self.atlas.set_pending(self.frame_keys.clone());
        for (label, &axis) in labels.iter().zip(&modes) {
            if let Some(slot) = self.axis_slots.get_mut(label.id.slot as usize) {
                *slot = axis;
            }
        }
        let PhaseB {
            mut glyphs_by_label,
            masks,
        } = staged;
        let masks = self.mask_uploads.pack(self.gpu.size(), masks);
        let mask_bytes = masks
            .iter()
            .map(|(_, bytes)| bytes.len() as u64)
            .sum::<u64>();

        let mut requests = std::mem::take(&mut self.request_scratch);
        requests.clear();
        for (index, label) in labels.iter().enumerate() {
            requests.push(LabelRequest {
                id: label.id,
                shaped: Arc::clone(&label.shaped),
                uniform: LabelUniform {
                    pen_x: label.pen_x,
                    baseline_y: label.baseline_y,
                    color: label.color,
                    clip: label.clip,
                    visible: 1,
                    painter_rank: label.painter_rank,
                },
                glyphs: std::mem::take(&mut glyphs_by_label[index]),
            });
        }
        // Record each live label's turn so the next frame can tell an unchanged
        // frame from a rotated one without re-resolving anything. This replaces
        // a `turns` vector that was built here every frame and then never read.
        let rotation_changes: Vec<_> = labels
            .iter()
            .filter(|label| self.rotation_of(label.id.slot) != label.rotation)
            .map(|label| label.id.slot)
            .collect();
        self.rotations
            .resize(self.labels.len(), TextRotation::default());
        for label in labels {
            if let Some(entry) = self.rotations.get_mut(label.id.slot as usize) {
                *entry = label.rotation;
            }
        }
        let update = self.store.apply(&requests)?.clone();
        let descriptor_ranges = self
            .descriptors
            .synchronize(&families, &self.atlas, !self.device_state_valid)
            .map_err(|message| GpuError::Descriptor { message })?;
        let descriptor_upload_calls = descriptor_ranges.len() as u64;
        let descriptor_upload_bytes = descriptor_ranges
            .iter()
            .map(|r| (r.end - r.start) * super::super::descriptor::DESCRIPTOR_BYTES)
            .sum::<usize>() as u64;
        for range in descriptor_ranges {
            self.gpu.upload_descriptors(
                queue,
                &mut self.uploads,
                &self.descriptors.rows,
                range.start,
                range.end,
            )?;
            self.upload_calls += 1;
        }

        // A frame that failed or was aborted never reached the GPU, so the CPU
        // diffs above are against bytes the device does not hold. Promote the
        // whole live set to "must write" so the next submission carries it all.
        let mut update = update;
        for slot in rotation_changes {
            if !update.uniform_labels.contains(&slot) {
                update.uniform_labels.push(slot);
            }
        }
        let mut order_forced = update.order_changed;
        if !self.device_state_valid {
            update.full_glyph_labels.clear();
            update.glyph_rows.clear();
            update.shortened.clear();
            update.uniform_labels.clear();
            for request in &requests {
                update.full_glyph_labels.push(request.id.slot);
                update.uniform_labels.push(request.id.slot);
            }
            self.order.invalidate();
            order_forced = true;
        }

        // ── Device work: only what the store named ───────────────────────
        for (placement, data) in &masks {
            self.gpu.upload_mask(
                queue,
                &mut self.uploads,
                MaskUpload {
                    placement: *placement,
                    bytes: data,
                },
            )?;
            self.upload_calls += 1;
        }
        self.mask_bytes += mask_bytes;
        self.mask_calls += masks.len() as u64;

        let mut instance_ranges: Vec<DirtyRange> = Vec::new();
        let mut label_ranges: Vec<DirtyRange> = Vec::new();

        // Slot-indexed lookups for the three passes below. A bucket change names
        // every row of every label, so a linear `find` per row is quadratic in
        // the label count: 5000 labels x 8 glyphs x 5000 requests is 200 million
        // comparisons on the subpixel-pan frame. These tables make each lookup
        // constant time.
        let slot_count = self.labels.len();
        let mut request_by_slot = std::mem::take(&mut self.request_slots);
        request_by_slot.resize(slot_count, None);
        request_by_slot.fill(None);
        for (index, request) in requests.iter().enumerate() {
            if let Some(entry) = request_by_slot.get_mut(request.id.slot as usize) {
                *entry = Some(index);
            }
        }
        let mut is_full_rewrite = std::mem::take(&mut self.full_rewrite_slots);
        is_full_rewrite.resize(slot_count, false);
        is_full_rewrite.fill(false);
        for slot in &update.full_glyph_labels {
            if let Some(entry) = is_full_rewrite.get_mut(*slot as usize) {
                *entry = true;
            }
        }

        // New labels and reshapes share one instance workspace across labels.
        let mut instances = std::mem::take(&mut self.instance_scratch);
        // New labels and reshapes: allocate/reuse a chunk and write every row.
        for request in &requests {
            let slot = request.id.slot;
            if !is_full_rewrite.get(slot as usize).copied().unwrap_or(false) {
                continue;
            }
            let needed = request.glyphs.len();
            let existing = self.chunks.get(&slot).copied();
            let reuse = existing.filter(|state| state.chunk.fits(needed));
            let (mut chunk, previous_len) = match reuse {
                Some(state) => (state.chunk, state.previous_len),
                None => {
                    if let Some(state) = existing {
                        let range = self.arena.release(state.chunk)?;
                        instance_ranges.push(DirtyRange::new(range.start, range.end));
                    }
                    (self.arena.allocate(needed)?, 0)
                }
            };
            order_forced |= existing
                .is_none_or(|old| old.chunk.start != chunk.start || old.previous_len != needed);
            self.build_instances(request, &mut instances)?;
            let range = self.arena.write(&mut chunk, &instances, previous_len)?;
            instance_ranges.push(DirtyRange::new(range.start, range.end));
            self.chunks.insert(
                slot,
                ChunkState {
                    chunk,
                    previous_len: needed,
                },
            );
        }
        self.instance_scratch = instances;

        // Rows the store named: rewrite exactly those instances in place.
        for (slot, row) in &update.glyph_rows {
            let Some(request) = request_by_slot
                .get(*slot as usize)
                .copied()
                .flatten()
                .map(|index| &requests[index])
            else {
                continue;
            };
            let Some(state) = self.chunks.get(slot).copied() else {
                continue;
            };
            let index = state.chunk.start + *row as usize;
            if *row as usize >= request.glyphs.len() {
                continue;
            }
            let instance = self.instance_for(request, *row as usize)?;
            self.arena.write_one(index, instance)?;
            instance_ranges.push(DirtyRange::new(index, index + 1));
        }

        // Shortened labels: blank the tail, keep the chunk.
        for (slot, len) in &update.shortened {
            order_forced = true;
            let Some(state) = self.chunks.get(slot).copied() else {
                continue;
            };
            let range = self.arena.blank(
                state.chunk.start + *len as usize,
                state.chunk.start + state.previous_len,
            )?;
            if !range.is_empty() {
                instance_ranges.push(DirtyRange::new(range.start, range.end));
            }
            if let Some(state) = self.chunks.get_mut(slot) {
                state.chunk.len = *len as usize;
                state.previous_len = *len as usize;
            }
        }

        // Uniforms.
        for &slot in &update.uniform_labels {
            if let Some(index) = request_by_slot.get(slot as usize).copied().flatten() {
                let request = &requests[index];
                self.labels[slot as usize] = self.uniform_for(
                    &request.uniform,
                    &request.shaped.metrics,
                    self.rotation_of(request.id.slot),
                );
                label_ranges.push(DirtyRange::new(slot as usize, slot as usize + 1));
            }
        }

        // Retired labels release their chunk and hide their uniform.
        for slot in &update.retired_slots {
            order_forced = true;
            if let Some(state) = self.chunks.remove(slot) {
                let range = self.arena.release(state.chunk)?;
                instance_ranges.push(DirtyRange::new(range.start, range.end));
            }
            if let Some(uniform) = self.labels.get_mut(*slot as usize) {
                *uniform = LabelUniformGpu::hidden();
                label_ranges.push(DirtyRange::new(*slot as usize, *slot as usize + 1));
            }
        }

        // ── Draw order: rebuilt from request order, never from chunk addresses ──
        let mut order_rows: Vec<(u32, usize, usize)> = Vec::new();
        if order_forced {
            for request in &requests {
                let slot = request.id.slot;
                let Some(state) = self.chunks.get(&slot).copied() else {
                    continue;
                };
                order_rows.push((slot, state.chunk.start, request.glyphs.len()));
            }
        }
        let order_range = if order_forced {
            self.order.rebuild(&order_rows)
        } else {
            None
        };
        let mut order_uploads: Vec<DirtyRange> = Vec::new();
        if let Some(range) = order_range
            && !range.is_empty()
        {
            self.gpu.upload_order(
                queue,
                &mut self.uploads,
                self.order.indices(),
                range.start,
                range.end,
            )?;
            self.upload_calls += 1;
            self.order_bytes += (range.end.saturating_sub(range.start) * ORDER_BYTES) as u64;
            order_uploads.push(range);
        }
        let order_upload_bytes = (covered(&order_uploads) * ORDER_BYTES) as u64;

        let instance_uploads = plan_uploads(instance_ranges, 16);
        let label_uploads = plan_uploads(label_ranges, 16);
        for range in &instance_uploads {
            self.gpu.upload_instances(
                queue,
                &mut self.uploads,
                &self.arena,
                range.start,
                range.end,
            )?;
            self.upload_calls += 1;
            self.instance_bytes += (range.end.saturating_sub(range.start)
                * std::mem::size_of::<GlyphInstance>()) as u64;
        }
        for range in &label_uploads {
            self.gpu.upload_labels(
                queue,
                &mut self.uploads,
                &self.labels,
                range.start,
                range.end,
            )?;
            self.upload_calls += 1;
            self.label_bytes += (range.end.saturating_sub(range.start)
                * crate::render::primitives::text::resident::encode::LABEL_UNIFORM_BYTES)
                as u64;
        }

        let instance_upload_bytes =
            (covered(&instance_uploads) * std::mem::size_of::<GlyphInstance>()) as u64;
        let label_upload_bytes = (covered(&label_uploads)
            * crate::render::primitives::text::resident::encode::LABEL_UNIFORM_BYTES)
            as u64;

        // Hand the per-glyph buffer back so the next frame does not rebuild it.
        // `resolved` is not read past this point: phase B and the request build
        // are both done.
        self.request_slots = request_by_slot;
        self.full_rewrite_slots = is_full_rewrite;
        for (index, request) in requests.drain(..).enumerate() {
            glyphs_by_label[index] = request.glyphs;
        }
        self.glyph_scratch = glyphs_by_label;
        self.request_scratch = requests;
        Ok(FrameState {
            instance_count: self.order.len(),
            instance_uploads,
            label_uploads,
            mask_bytes,
            labels: labels.len(),
            glyph_rewrites: update.stats.glyph_rewrites,
            instance_upload_bytes,
            label_upload_bytes,
            order_upload_bytes,
            descriptor_upload_bytes,
            descriptor_upload_calls,
            upload_calls: self.upload_calls - calls_before,
            mask_upload_calls: masks.len() as u64,
            order_changed: update.order_changed,
        })
    }
}
