//! One-frame encoding sequence for the transparent executor.
//!
//! The executor owns the resources; this module owns the order they are used
//! in. Validation is delegated to [`FrameSchedule`], which completes before the
//! first uniform write. The default sequence is:
//!
//! ```text
//! allocate one coverage target per drawable layer
//! for each drawable layer:
//!     clear its coverage target, encode the existing geometry, resolve
//! clear the encoded scene and composite every layer in one pass
//! ```
//!
//! One coverage target per artist keeps the per-artist union independent. The
//! composite pass then consumes each resolved target exactly once in frame
//! order, so the coverage and Source-over contracts do not change. When the
//! coverage byte budget cannot hold that set, the executor falls back to one
//! reusable target and one composite pass per layer, which is the previous
//! sequence. A frame whose full-frame tiles fit one texture uses the atlas
//! route instead: one coverage pass over every tile, one composite pass, same
//! per-artist union and Source-over order.
//!
//! Every layer uniform is packed into one aligned upload before the pass. No
//! submission, presentation, readback or wait exists here.

use crate::draw::clip::ClipTarget;
use crate::render::coverage::{
    AcquireOutcome, AtlasLayout, CoverageFormat, CoveragePassDesc, CoverageTargetSpec,
    begin_coverage_atlas_pass, begin_coverage_pass,
};

use super::super::layer::{Background, CompositePlan, GeometryKind};
use super::super::stats::CompositeStats;
use super::super::{CompositeBindings, CompositeError, CompositePipelines, CompositeUniforms};
use super::executor::TransparentFrameExecutor;
use super::scene::SceneTarget;
use super::schedule::{FrameSchedule, SlotGeometry};
use super::{FrameError, FrameReport, ring_capacity_for};

impl TransparentFrameExecutor {
    /// Encode one transparent frame into the caller's command encoder.
    ///
    /// `frame_order` is the ordered slot list from `draw::frame`; the composite
    /// plan must match it position by position. `geometry` is parallel to the
    /// plan entries: `Some` for a drawable artist, `None` for a skipped one.
    ///
    /// A skipped artist performs neither coverage nor composite work, and the
    /// scene is still cleared for an empty frame.
    ///
    /// # Errors
    ///
    /// [`FrameError`] for order, geometry, capacity, resource or pipeline
    /// mismatches. All schedule checks happen before any uniform write.
    pub fn encode_frame(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        frame_order: &[u32],
        plan: &CompositePlan,
        geometry: &[Option<SlotGeometry<'_>>],
    ) -> Result<FrameReport, FrameError> {
        let target = ClipTarget::new(self.width, self.height)?;
        let spec = CoverageTargetSpec::new(
            self.width,
            self.height,
            self.sample_count,
            CoverageFormat::R8Unorm,
        )?;
        let schedule = FrameSchedule::plan(frame_order, plan, geometry, target)?;
        if schedule.layers().iter().any(|layer| {
            layer.geometry == GeometryKind::Dash && self.coverage_pipelines.dash.is_none()
        }) {
            let slot = schedule
                .layers()
                .iter()
                .find(|layer| layer.geometry == GeometryKind::Dash)
                .map(|layer| layer.slot)
                .unwrap_or_default();
            return Err(FrameError::DashCoverageUnavailable { slot });
        }
        let required = schedule.uniform_slots_used();
        let ring_capacity = ring_capacity_for(required)?;
        let merged = required > 0 && self.coverage.fits(spec, required);
        // One full-viewport tile per drawable layer, stacked vertically. The
        // stack has exactly `required` cells, so no unused cell is charged and
        // its bytes equal the per-artist set. A device-dimension or budget
        // failure keeps the product paths; this route never pages a frame.
        let atlas_supported = geometry
            .iter()
            .flatten()
            .all(|source| source.encoder.supports_atlas());
        let atlas = if self.force_product_path || !atlas_supported {
            None
        } else {
            AtlasLayout::plan(
                self.width,
                self.height,
                required,
                device.limits().max_texture_dimension_2d,
            )
            .and_then(|layout| {
                layout
                    .spec(self.sample_count)
                    .ok()
                    .map(|spec| (layout, spec))
            })
            .filter(|(_, spec)| self.coverage.fits(*spec, 1))
        };
        let atlas_spec = atlas.map(|(_, spec)| spec);

        self.ensure_scene(device)?;
        let scene = self.scene.as_ref().ok_or(FrameError::Released)?;

        let coverage_layers = if atlas.is_some() {
            1
        } else if merged {
            required
        } else if required > 0 {
            1
        } else {
            0
        };
        let mut coverage_rebuilds = 0;
        let mut lease_generation = 0;
        if required > 0 {
            let lease =
                self.coverage
                    .ensure(device, atlas_spec.unwrap_or(spec), coverage_layers)?;
            lease_generation = lease.generation;
            if lease.outcome != AcquireOutcome::Reused {
                coverage_rebuilds = 1;
            }
        }

        let mut binding_rebuilds = 0;
        if required > 0 {
            let needed_groups = if merged && atlas.is_none() {
                required as usize
            } else {
                1
            };
            let stale = match self.bindings.as_ref() {
                None => true,
                Some(bindings) => {
                    self.bindings_generation != Some(lease_generation)
                        || bindings.len() < needed_groups
                        || bindings.capacity() < ring_capacity
                }
            };
            if stale {
                let group_count = self.coverage.layers();
                if group_count < needed_groups {
                    return Err(FrameError::CoverageTargetsMissing);
                }
                let mut views = Vec::with_capacity(group_count);
                for index in 0..group_count {
                    views.push(
                        self.coverage
                            .views_at(index)
                            .ok_or(FrameError::CoverageTargetsMissing)?
                            .resolved,
                    );
                }
                let bindings =
                    create_bindings(device, &self.composite_pipelines, &views, ring_capacity)?;
                self.bindings = Some(bindings);
                self.bindings_generation = Some(lease_generation);
                binding_rebuilds = 1;
            }
        }

        if !merged && atlas.is_none() {
            encode_scene_clear(encoder, scene, self.background);
        }

        let mut stats = CompositeStats {
            layers_total: schedule.total(),
            ..CompositeStats::default()
        };
        for _ in 0..schedule.skipped_zero_alpha() {
            stats.record_skipped();
        }
        for _ in 0..schedule.skipped_empty_clip() {
            stats.record_skipped();
        }

        let uniforms: Vec<CompositeUniforms> = schedule
            .layers()
            .iter()
            .enumerate()
            .map(|(index, layer)| {
                let tile = atlas
                    .and_then(|(layout, _)| layout.tile_origin(index))
                    .unwrap_or([0, 0]);
                CompositeUniforms::new_with_tile(
                    layer.color,
                    layer.source_alpha,
                    layer.scissor,
                    tile,
                )
            })
            .collect();
        let uniform_writes = if required == 0 {
            0
        } else {
            let bindings = self
                .bindings
                .as_ref()
                .ok_or(FrameError::CoverageTargetsMissing)?;
            bindings.write_all(queue, &uniforms)?;
            1
        };

        if let Some((layout, atlas_spec)) = atlas {
            let mut coverage_draws = 0_u32;
            {
                let views = self
                    .coverage
                    .views()
                    .ok_or(FrameError::CoverageTargetsMissing)?;
                let mut pass = begin_coverage_atlas_pass(encoder, views);
                for (index, layer) in schedule.layers().iter().enumerate() {
                    let source = geometry[layer.source_index]
                        .as_ref()
                        .ok_or(FrameError::MissingGeometry { slot: layer.slot })?;
                    let tile_y = layout
                        .tile_origin(index)
                        .map(|origin| origin[1])
                        .ok_or(FrameError::CoverageTargetsMissing)?;
                    let draws = source.encoder.encode_coverage_at(
                        &mut pass,
                        &self.coverage_pipelines,
                        tile_y,
                    )?;
                    coverage_draws = coverage_draws.saturating_add(draws);
                    let pixels = u64::from(layer.scissor.width())
                        .saturating_mul(u64::from(layer.scissor.height()));
                    stats.record_drawn(atlas_spec, layer.geometry, draws, pixels);
                }
            }
            // One clear and one resolve cover every tile; the per-artist
            // accounting above counted one pass per layer.
            stats.coverage.passes = 1;
            stats.coverage.draws = coverage_draws;
            stats.coverage.clear_bytes = atlas_spec.clear_bytes();
            stats.coverage.msaa_store_bytes = 0;
            stats.coverage.resolves = u32::from(atlas_spec.is_multisampled());
            stats.coverage.resolve_write_bytes = if atlas_spec.is_multisampled() {
                atlas_spec.resolve_bytes()
            } else {
                0
            };
            let bindings = self
                .bindings
                .as_ref()
                .ok_or(FrameError::CoverageTargetsMissing)?;
            let mut pass = begin_composite_pass(encoder, scene, self.background, true);
            pass.set_pipeline(&self.composite_pipelines.pipeline);
            for layer in schedule.layers() {
                let (x, y, width, height) = layer.scissor.as_wgpu_tuple();
                pass.set_scissor_rect(x, y, width, height);
                bindings.draw(&mut pass, 0, layer.uniform_slot)?;
            }
            stats.composite_passes = 1;
        } else if merged {
            for (index, layer) in schedule.layers().iter().enumerate() {
                let source = geometry[layer.source_index]
                    .as_ref()
                    .ok_or(FrameError::MissingGeometry { slot: layer.slot })?;
                let views = self
                    .coverage
                    .views_at(index)
                    .ok_or(FrameError::CoverageTargetsMissing)?;
                let mut pass = begin_coverage_pass(
                    encoder,
                    views,
                    CoveragePassDesc::for_clip(schedule.clip_outcome(layer)),
                    target,
                )
                .ok_or(FrameError::CoveragePassSkipped { slot: layer.slot })?;
                let draws = source
                    .encoder
                    .encode_coverage(&mut pass, &self.coverage_pipelines)?;
                let pixels = u64::from(layer.scissor.width())
                    .saturating_mul(u64::from(layer.scissor.height()));
                stats.record_drawn(spec, layer.geometry, draws, pixels);
            }
            let bindings = self
                .bindings
                .as_ref()
                .ok_or(FrameError::CoverageTargetsMissing)?;
            let mut pass = begin_composite_pass(encoder, scene, self.background, true);
            pass.set_pipeline(&self.composite_pipelines.pipeline);
            for (index, layer) in schedule.layers().iter().enumerate() {
                let (x, y, width, height) = layer.scissor.as_wgpu_tuple();
                pass.set_scissor_rect(x, y, width, height);
                bindings.draw(&mut pass, index, layer.uniform_slot)?;
            }
            // `record_drawn` counts one composite pass per layer; the merged
            // layout issues all of those draws inside a single pass.
            stats.composite_passes = u32::from(required > 0);
        } else {
            for layer in schedule.layers() {
                let source = geometry[layer.source_index]
                    .as_ref()
                    .ok_or(FrameError::MissingGeometry { slot: layer.slot })?;
                let draws = {
                    let views = self
                        .coverage
                        .views()
                        .ok_or(FrameError::CoverageTargetsMissing)?;
                    let mut pass = begin_coverage_pass(
                        encoder,
                        views,
                        CoveragePassDesc::for_clip(schedule.clip_outcome(layer)),
                        target,
                    )
                    .ok_or(FrameError::CoveragePassSkipped { slot: layer.slot })?;
                    source
                        .encoder
                        .encode_coverage(&mut pass, &self.coverage_pipelines)?
                };
                let pixels = u64::from(layer.scissor.width())
                    .saturating_mul(u64::from(layer.scissor.height()));
                stats.record_drawn(spec, layer.geometry, draws, pixels);

                let bindings = self
                    .bindings
                    .as_ref()
                    .ok_or(FrameError::CoverageTargetsMissing)?;
                let mut pass = begin_composite_pass(encoder, scene, self.background, false);
                pass.set_pipeline(&self.composite_pipelines.pipeline);
                let (x, y, width, height) = layer.scissor.as_wgpu_tuple();
                pass.set_scissor_rect(x, y, width, height);
                bindings.draw(&mut pass, 0, layer.uniform_slot)?;
            }
        }

        let separate_clear_passes = u32::from(!merged && atlas.is_none());
        let report = FrameReport {
            composite: stats,
            scene_clears: schedule.scene_clears(),
            scene_passes: separate_clear_passes + stats.composite_passes,
            scene_clear_bytes: u64::from(self.width)
                .saturating_mul(u64::from(self.height))
                .saturating_mul(4),
            uniform_slots_used: required,
            uniform_writes,
            coverage_targets: coverage_layers,
            merged_composite: merged || atlas.is_some(),
            planned_coverage_draws: schedule.planned_coverage_draws(),
            coverage_rebuilds,
            binding_rebuilds,
            skipped_zero_alpha: schedule.skipped_zero_alpha(),
            skipped_empty_clip: schedule.skipped_empty_clip(),
        };
        self.last_report = report;
        Ok(report)
    }
}

pub(super) fn create_bindings(
    device: &wgpu::Device,
    pipelines: &CompositePipelines,
    coverage: &[&wgpu::TextureView],
    capacity: u32,
) -> Result<CompositeBindings, FrameError> {
    let error_scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let allocation_scope = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let bindings = CompositeBindings::new(device, pipelines, coverage, capacity);
    let allocation_error = pollster::block_on(allocation_scope.pop());
    let validation_error = pollster::block_on(error_scope.pop());
    if let Some(error) = allocation_error.or(validation_error) {
        return Err(FrameError::Composite(CompositeError::Pipeline(
            error.to_string(),
        )));
    }
    bindings.map_err(FrameError::Composite)
}

fn begin_composite_pass<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    scene: &'a SceneTarget,
    background: Background,
    clear: bool,
) -> wgpu::RenderPass<'a> {
    let load = if clear {
        let [r, g, b, a] = background.clear_value();
        wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a })
    } else {
        wgpu::LoadOp::Load
    };
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("GX C04 composite pass"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: scene.view(),
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load,
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

fn encode_scene_clear(
    encoder: &mut wgpu::CommandEncoder,
    scene: &SceneTarget,
    background: Background,
) {
    // One clear for the whole frame, including the empty and all-transparent
    // cases. A merged composite pass folds this clear into its own attachment
    // load; every other composite pass loads the result instead of clearing.
    let [r, g, b, a] = background.clear_value();
    let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("GX C04 scene clear"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: scene.view(),
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a }),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
}
