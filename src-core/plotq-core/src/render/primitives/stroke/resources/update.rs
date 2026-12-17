//! Geometry preparation and resident payload updates.

use super::*;

impl LineResources {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn update_geometry(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        uploads: &mut FrameUploads,
        arena: Option<&mut LineArena>,
        frame_id: u64,
        input: LineUpdateInput<'_>,
        runs: &mut Vec<Range<u32>>,
    ) -> Result<PendingLineUpdate, LineError> {
        let line = input.line;
        let view = input.view;
        let appearance = input.appearance;
        let width_px = input.width_px;
        let target = input.target;
        // Storage identity is independent of the model revision. A backend
        // migration starts with no resident data or uniforms in the new buffers.
        let wants_arena = self.use_arena && input.dash.is_none();
        if (wants_arena && self.buffers.is_some()) || (!wants_arena && self.arena_lease.is_some()) {
            self.resident_data_revision = None;
            self.uniform_key = None;
            self.arena_upload_generation = None;
            self.resident_runs.clear();
        }
        let resident_revision = self.resident_data_revision;
        let patch = self.preparer.resident_patch(line, resident_revision);
        #[cfg(feature = "experimental-depth")]
        let scan_at = std::time::Instant::now();
        // The merged CPU shadow and independent/dash routes consume ordinary XY.
        let solid = wants_arena
            && !(line.data().packed_samples().is_some()
                && arena.as_ref().is_some_and(|a| a.merge_points()));
        let outcome = self.preparer.prepare_draw(line, view, solid)?;
        #[cfg(feature = "experimental-depth")]
        let scan_time = scan_at.elapsed();
        let prepared = outcome.prepared;
        let half_width = width_px * 0.5;
        let arc_segments = arc_segments_for_half_width(f64::from(half_width))?;
        let visible = if wants_arena {
            prepared.visible_span(view, [target.width, target.height], half_width, appearance)
        } else {
            None
        };
        let mut plan =
            LineResourcePlan::for_span(prepared, appearance, arc_segments, visible.as_ref())?;
        let data_changed =
            outcome.data_changed || resident_revision != Some(prepared.data_revision());
        let scanned_points = outcome.scanned_points;
        let point_count = prepared.point_count();
        let anchor = prepared.anchor();
        let dash_input = input.dash.map(|dash| (dash, prepared.data_total_length()));
        let anchor_offset = view.anchor_offset(anchor);
        let scale = view.scale();
        let data_revision = prepared.data_revision();
        let limit = storage_buffer_limit(device);
        if plan.point_bytes > limit || plan.run_id_bytes > limit {
            return Err(LineError::LimitExceeded {
                resource: "storage buffer bytes",
                required: plan.point_bytes.max(plan.run_id_bytes),
                limit,
            });
        }
        // A generation change means the arena recreated its buffers, so the
        // line must re-upload even when its own data revision did not change.
        let arena_generation = arena.as_ref().map(|arena| arena.generation());
        let arena_stale = match (self.use_arena, arena_generation) {
            (true, Some(generation)) => self.arena_upload_generation != Some(generation),
            _ => false,
        };
        let needs_upload = data_changed || arena_stale;
        let packs_points = needs_upload && point_count > 0;
        // Keep the full precision and topology checks. Only reuse an unchanged
        // lease with a one-to-one mapping on both sides of a single edit.
        let patch = patch.filter(|_| {
            wants_arena
                && self.resident_axis.is_none()
                && prepared.axis.is_none()
                && !arena_stale
                && point_count == line.data().len()
                && self
                    .arena_lease
                    .is_some_and(|lease| lease.point_capacity >= point_count as u64)
        });
        let upload_range = patch.clone().unwrap_or(0..point_count);
        // Arena writes can borrow the encoded f32 pairs until staging.
        let point_bytes: &[u8] = if !packs_points || prepared.axis.is_some() {
            &[]
        } else if wants_arena && cfg!(target_endian = "little") {
            bytemuck::cast_slice(&prepared.points()[upload_range.clone()])
        } else {
            pack_points_into(
                &prepared.points()[upload_range.clone()],
                &mut self.point_scratch,
            )?;
            &self.point_scratch
        };
        // The run ranges are copied into the caller's scratch once, here, while
        // the prepared borrow is live. The copy is `runs`, not `points`: a
        // two-point line carries one range, and the run-id payload is expanded
        // from it only when the frame keeps that write.
        runs.clear();
        runs.extend_from_slice(prepared.runs());
        let independent_run_ids = if needs_upload && point_count > 0 && !self.use_arena {
            Some(pack_run_ids(prepared)?)
        } else {
            None
        };
        #[cfg(feature = "experimental-depth")]
        let instanced_candidate = self.use_arena
            && qualifies(
                prepared,
                appearance,
                input.dash.is_some(),
                line.style().color[3],
                width_px,
            );

        if point_count == 0 {
            self.dash = None;
            return Ok(PendingLineUpdate {
                update: LineUpdate {
                    runs: std::mem::take(runs),
                    plan,
                    appearance,
                    arc_segments,
                    point_upload_bytes: 0,
                    run_id_upload_bytes: 0,
                    uniform_upload_bytes: 0,
                    buffer_creations: 0,
                    scanned_points,
                    dash: None,
                    #[cfg(feature = "experimental-depth")]
                    instanced: None,
                    #[cfg(feature = "experimental-depth")]
                    uniform_span: None,
                    #[cfg(feature = "experimental-depth")]
                    prepare_scan: scan_time,
                },
                legacy: None,
            });
        }

        let mut buffer_creations = 0_u32;
        let mut point_upload_bytes = 0_u64;
        let mut run_id_upload_bytes = 0_u64;
        let mut uniform_upload_bytes = 0_u64;
        #[allow(unused_assignments)]
        let mut point_base = 0_u32;
        #[cfg(feature = "experimental-depth")]
        let mut arena_uniform_span: Option<UniformSpan> = None;
        let mut legacy = None;

        if wants_arena {
            let arena = arena.ok_or(LineError::InvalidConfiguration { name: "line arena" })?;
            // The arena owns the storage; drop any independent buffers left
            // over from a previous frame.
            self.buffers = None;
            let need = u64::from(plan.point_count);
            let lease = match self.arena_lease {
                Some(lease) if lease.point_capacity >= need => lease,
                Some(lease) => {
                    arena.release(frame_id, lease);
                    self.resident_runs.clear();
                    let lease = arena.acquire(need)?;
                    self.arena_lease = Some(lease);
                    lease
                }
                None => {
                    self.resident_runs.clear();
                    let lease = arena.acquire(need)?;
                    self.arena_lease = Some(lease);
                    lease
                }
            };
            // A growth replaces the buffers without copying, so the generation
            // changes and every line must re-upload into the new buffers.
            let arena_generation = arena.generation();
            // IDs depend on every compact run boundary, even outside the visible span.
            let generation_changed = self.arena_upload_generation != Some(arena_generation);
            let run_ids_stale = generation_changed || self.resident_runs != *runs;
            let reupload = data_changed || generation_changed;
            if reupload {
                // The arena owns the merged upload for this frame. The line
                // only records its payload in the shadow, so the frame can
                // combine it with its neighbours into one copy.
                let offset = lease.point_offset + upload_range.start as u64;
                if let Some(axis) = &prepared.axis {
                    let (_, y) =
                        line.data()
                            .packed_samples()
                            .ok_or(LineError::InvalidConfiguration {
                                name: "sample axis",
                            })?;
                    let base = lease.point_offset * POINT_STRIDE_BYTES;
                    let len = std::mem::size_of::<f32>() * y.len();
                    uploads.generate_points(queue, arena.points(), base, len, |dst| {
                        if let Ok(values) = bytemuck::try_cast_slice_mut::<u8, f32>(dst) {
                            for (value, p) in values.iter_mut().zip(y) {
                                *value = (p - anchor[1]) as f32;
                            }
                        } else {
                            for (value, p) in dst.chunks_exact_mut(4).zip(y) {
                                value.copy_from_slice(&((p - anchor[1]) as f32).to_le_bytes());
                            }
                        }
                    });
                    point_upload_bytes = len as u64;
                    if let Some(x) = &axis.cached
                        && (generation_changed
                            || !self
                                .resident_axis
                                .as_ref()
                                .is_some_and(|old| std::sync::Arc::ptr_eq(old, axis)))
                    {
                        uploads.write_sourced(
                            queue,
                            arena.points(),
                            base + len as u64,
                            bytemuck::cast_slice(x),
                            UploadSource::ArenaPoints,
                        );
                        point_upload_bytes += len as u64;
                    }
                } else if arena.merge_points() {
                    // The shadow marks unused lease tails as padding. Bound an
                    // edit to its own span to preserve the resident suffix.
                    let span = if patch.is_some() {
                        LineLease {
                            point_offset: offset,
                            point_capacity: upload_range.len() as u64,
                            ..lease
                        }
                    } else {
                        lease
                    };
                    arena.shadow_write(span, point_bytes)?;
                } else {
                    uploads.write_sourced(
                        queue,
                        arena.points(),
                        offset * POINT_STRIDE_BYTES,
                        point_bytes,
                        UploadSource::ArenaPoints,
                    );
                }
                point_upload_bytes += point_bytes.len() as u64;
                self.resident_axis = prepared.axis.clone();
                self.resident_data_revision = Some(data_revision);
                self.arena_upload_generation = Some(arena_generation);
            }
            point_base =
                u32::try_from(lease.point_offset).map_err(|_| LineError::LimitExceeded {
                    resource: "arena point base",
                    required: lease.point_offset,
                    limit: u64::from(u32::MAX),
                })?;

            let key = UniformKey {
                data: data_revision,
                style: line.style(),
                view: *view,
                appearance,
                width: target.width,
                height: target.height,
            };
            let uniform_stale = self.uniform_key != Some(key) || reupload;
            // The per-artist uniform is the line's own record of its current
            // state, so a frame that draws it per artist always writes it. A
            // frame that draws the line through an instanced batch reads the
            // descriptor instead, and that is where the upload is skipped. The
            // 80 bytes are built in `finish_legacy`, not here, so a skipped
            // slot never encodes them.
            let uniforms = uniform_stale.then_some(LineUniformInput {
                anchor_offset,
                scale,
                target,
                half_width,
                appearance,
                arc_segments,
                color_srgb: line.style().color,
                point_count: plan.point_count,
                point_base,
            });
            // The uniform slot this line will read if a per-artist encoder
            // draws it. Recorded whether or not the write is needed, because
            // a consumer that resolves the range needs the slot, not the bytes.
            // The frame plan uses `written` to name the write an instanced
            // batch replaces, so the range is recorded for every arena line.
            #[cfg(feature = "experimental-depth")]
            {
                arena_uniform_span = Some(UniformSpan {
                    offset: u64::from(LineArena::uniform_offset(lease.uniform_slot)),
                    len: UNIFORM_BYTES,
                    written: uniform_stale,
                });
            }
            legacy = Some(LegacyLineWrite {
                lease,
                run_ids: run_ids_stale.then(|| {
                    RunIdPayload::fill(
                        &mut self.resident_runs,
                        runs,
                        u32::try_from(point_count).unwrap_or(u32::MAX),
                    )
                }),
                uniforms,
                key,
            });
        } else {
            self.resident_axis = None;
            // Independent path: one point buffer, one run-id buffer and one
            // uniform buffer per line.
            if self.arena_lease.is_some() {
                if let Some(arena) = arena {
                    if let Some(lease) = self.arena_lease.take() {
                        arena.release(frame_id, lease);
                    }
                } else {
                    self.arena_lease = None;
                }
                self.arena_upload_generation = None;
                self.resident_runs.clear();
            }
            if self.buffers.is_none()
                || self.buffers.as_ref().is_some_and(|buffers| {
                    buffers.point_capacity_bytes < plan.point_bytes
                        || buffers.run_id_capacity_bytes < plan.run_id_bytes
                })
            {
                buffer_creations +=
                    self.ensure_buffers(device, plan.point_bytes, plan.run_id_bytes)?;
            }
            if data_changed {
                let buffers = self
                    .buffers
                    .as_ref()
                    .ok_or(LineError::InvalidConfiguration {
                        name: "line buffers",
                    })?;
                uploads.write_sourced(
                    queue,
                    &buffers.points,
                    0,
                    &self.point_scratch,
                    UploadSource::LinePoints,
                );
                let run_upload = independent_run_ids.unwrap_or_default();
                uploads.write_sourced(
                    queue,
                    &buffers.run_ids,
                    0,
                    &run_upload,
                    UploadSource::LineRunIds,
                );
                point_upload_bytes = self.point_scratch.len() as u64;
                run_id_upload_bytes = run_upload.len() as u64;
                self.resident_data_revision = Some(data_revision);
            }

            let key = UniformKey {
                data: data_revision,
                style: line.style(),
                view: *view,
                appearance,
                width: target.width,
                height: target.height,
            };
            let uniform_stale = self.uniform_key != Some(key);
            if uniform_stale {
                let buffers = self
                    .buffers
                    .as_ref()
                    .ok_or(LineError::InvalidConfiguration {
                        name: "line uniform buffer",
                    })?;
                let uniforms = LineUniforms::new(LineUniformInput {
                    anchor_offset,
                    scale,
                    target,
                    half_width,
                    appearance,
                    arc_segments,
                    color_srgb: line.style().color,
                    point_count: plan.point_count,
                    point_base: 0,
                })?;
                uploads.write(queue, &buffers.uniform, 0, &uniforms.to_bytes());
                self.uniform_key = Some(key);
                uniform_upload_bytes = UNIFORM_BYTES;
            }
        }

        let dash_update = if let Some((dash, data_total_length)) = dash_input {
            let layouts = input
                .dash_layouts
                .cloned()
                .or_else(|| self.dash_layouts.clone())
                .ok_or(LineError::InvalidConfiguration {
                    name: "dash layouts",
                })?;
            if self.dash_layouts.is_none() {
                self.dash_layouts = Some(layouts.clone());
            }
            if self.dash.is_none() {
                self.dash = Some(DashState::new(layouts));
            }
            let buffers = self
                .buffers
                .as_ref()
                .ok_or(LineError::InvalidConfiguration {
                    name: "line buffers",
                })?;
            let points = buffers.points.clone();
            let run_ids = buffers.run_ids.clone();
            let state = self
                .dash
                .as_mut()
                .ok_or(LineError::InvalidConfiguration { name: "dash state" })?;
            let update = state.update(
                device,
                queue,
                uploads,
                DashUpdateInput {
                    dash,
                    view: *view,
                    width_points: line.style().width_points,
                    width_px,
                    target,
                    points: &points,
                    run_ids: &run_ids,
                    point_count,
                    runs,
                    data_revision,
                    anchor,
                    data_total_length,
                    point_buffer_epoch: self.buffer_epoch,
                    color_srgb: line.style().color,
                },
            )?;
            Some(update)
        } else {
            self.dash = None;
            None
        };
        if let Some(dash) = dash_update {
            // Dash geometry is generated on the GPU. The solid strip counters
            // do not describe it; report one indirect draw and the checked
            // vertex capacity instead.
            plan.segment_vertex_count = 0;
            plan.join_vertex_count = 0;
            plan.disc_vertex_count = 0;
            plan.disc_draw_calls = 0;
            plan.total_vertex_count = 0;
            plan.draw_calls = 1;
            plan.dash_vertex_bound = dash.vertex_bound;
            buffer_creations += dash.buffer_creations;
        }

        #[cfg(feature = "experimental-depth")]
        let instanced = instanced_candidate.then(|| InstancedLine {
            point_base,
            anchor_offset,
            scale,
            half_width,
            color_linear: [
                srgb_to_linear(line.style().color[0]),
                srgb_to_linear(line.style().color[1]),
                srgb_to_linear(line.style().color[2]),
                line.style().color[3],
            ],
        });

        // Delay trimming until the complete run-id payload has been staged.
        if let Some(span) = visible {
            runs.clear();
            if !span.is_empty() {
                runs.push(span);
            }
        }
        Ok(PendingLineUpdate {
            update: LineUpdate {
                runs: std::mem::take(runs),
                plan,
                appearance,
                arc_segments,
                point_upload_bytes,
                run_id_upload_bytes,
                uniform_upload_bytes,
                buffer_creations,
                scanned_points,
                dash: dash_update,
                #[cfg(feature = "experimental-depth")]
                instanced,
                #[cfg(feature = "experimental-depth")]
                uniform_span: arena_uniform_span,
                #[cfg(feature = "experimental-depth")]
                prepare_scan: scan_time,
            },
            legacy,
        })
    }
}
