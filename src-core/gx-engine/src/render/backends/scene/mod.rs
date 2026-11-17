//! Shared mixed-scene preparation. Backends retain submit/present ownership.
//!
//! This module is the one place a frame's painter order is resolved, and it is
//! shared by every primitive that can appear in that order. Each primitive's
//! own field and variant keeps its own `cfg`, so an Image-only build compiles
//! without a tessellator and a Fill-only build compiles without image support.
use crate::draw::frame::FrameSlot;
#[cfg(feature = "gpu-fill")]
use crate::render::primitives::fill::{FillHandle, FillRenderer, FillScene, FillStats};
#[cfg(feature = "gpu-image")]
use crate::render::primitives::image::{
    ImageDraw, ImageError, ImageHandle, ImageRenderer, ImageScene, ImageStats,
};
use crate::render::primitives::stroke::{
    CurveRenderRequest, LineFramePlan, LineRenderRequest, LineRenderer, LineTargetInfo,
};
use crate::render::{DepthFrameReport, RenderError};
use crate::solve::LinearTransform;

/// One item in the final painter order.
///
/// Consecutive fills with equal scissors batch together. Images and strokes
/// break a fill batch. Strokes remain in their existing sorted relative order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SceneItem {
    /// Stable handle in the frame's fill collection.
    #[cfg(feature = "gpu-fill")]
    Fill(FillHandle),
    /// Index into [`SceneFrame::image_order`] and [`SceneFrame::image_draws`].
    ///
    /// The index is the draw's painter position among images; the handle it
    /// names is the same index in `image_order`, so one item carries both.
    #[cfg(feature = "gpu-image")]
    Image(usize),
    /// Zero-based draw index in the stroke planner's sorted order (not request
    /// index and not slot id). Each index must occur exactly once, ascending.
    Stroke(u32),
}

/// Borrowed authority for one mixed frame. Text remains an optional final overlay.
pub struct SceneFrame<'a> {
    /// Line requests consumed by the existing stroke renderer.
    pub lines: &'a [LineRenderRequest<'a>],
    /// Curve requests consumed by the existing curve renderer.
    pub paths: &'a [CurveRenderRequest<'a>],
    /// Existing stroke order/clip metadata.
    pub stroke_slots: &'a [FrameSlot],
    /// Persistent fill collection; no source vertices are copied by this type.
    #[cfg(feature = "gpu-fill")]
    pub fills: &'a FillScene,
    /// Persistent image collection; no source pixels are copied by this type.
    #[cfg(feature = "gpu-image")]
    pub images: &'a ImageScene,
    /// Image handles in draw order; `SceneItem::Image(i)` names entry `i`.
    #[cfg(feature = "gpu-image")]
    pub image_order: &'a [ImageHandle],
    /// Per-image draw facts, in the same order as `image_order`.
    #[cfg(feature = "gpu-image")]
    pub image_draws: &'a [ImageDraw],
    /// f64 data-to-display transform, using the existing solve layer.
    pub transform: LinearTransform,
    /// Explicit final painter order, including every stroke and selected
    /// fills and images.
    pub order: &'a [SceneItem],
}

impl<'a> SceneFrame<'a> {
    /// Frame with no fills and no images; set the public fields for a mixed
    /// frame.
    pub fn new(transform: LinearTransform, order: &'a [SceneItem]) -> Self {
        Self {
            lines: &[],
            paths: &[],
            stroke_slots: &[],
            #[cfg(feature = "gpu-fill")]
            fills: &EMPTY_FILLS,
            #[cfg(feature = "gpu-image")]
            images: &EMPTY_IMAGES,
            #[cfg(feature = "gpu-image")]
            image_order: &[],
            #[cfg(feature = "gpu-image")]
            image_draws: &[],
            transform,
            order,
        }
    }
}

/// Fill collection a frame with no fills borrows.
#[cfg(feature = "gpu-fill")]
static EMPTY_FILLS: std::sync::LazyLock<FillScene> = std::sync::LazyLock::new(FillScene::new);
/// Image collection a frame with no images borrows.
#[cfg(feature = "gpu-image")]
static EMPTY_IMAGES: std::sync::LazyLock<ImageScene> = std::sync::LazyLock::new(ImageScene::new);

/// Counters from the submitted product path.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SceneReport {
    /// Existing ordered route counters (strokes, targets, submit).
    pub depth: DepthFrameReport,
    /// Collection-wide fill upload and draw counters.
    #[cfg(feature = "gpu-fill")]
    pub fill: FillStats,
    /// Collection-wide image upload and draw counters.
    #[cfg(feature = "gpu-image")]
    pub image: ImageStats,
    /// Non-overlapping CPU intervals, excluding GPU completion and presentation.
    pub cpu: SceneCpuStages,
}

/// CPU endpoints of a mixed scene, independent of GPU execution time.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SceneCpuStages {
    /// CPU planning, precision checks, packing and staging decisions.
    pub prepare: std::time::Duration,
    /// Upload/compute/pass command encoding, before Queue submit.
    pub encode: std::time::Duration,
    /// Recovery handoff and Queue submit, excluding completion wait.
    pub submit: std::time::Duration,
}

pub(crate) struct PreparedScene {
    pub plan: LineFramePlan,
    #[cfg(feature = "gpu-fill")]
    pub fill: FillStats,
    #[cfg(feature = "gpu-image")]
    pub image: ImageStats,
}

/// Backend-owned planning scratch and primitive resources, reused across
/// frames.
pub(crate) struct SceneResources {
    #[cfg(feature = "gpu-fill")]
    pub fill: FillRenderer,
    #[cfg(feature = "gpu-image")]
    pub image: ImageRenderer,
    ranks: Vec<u32>,
    ordered: Vec<Ordered>,
}

/// One ordered non-stroke item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ordered {
    #[cfg(feature = "gpu-fill")]
    Fill(FillHandle, u32, bool),
    #[cfg(feature = "gpu-image")]
    Image(usize, u32, bool),
}

impl SceneResources {
    pub fn new(device: &wgpu::Device) -> Result<Self, RenderError> {
        Ok(Self {
            #[cfg(feature = "gpu-fill")]
            fill: FillRenderer::new(device)?,
            #[cfg(feature = "gpu-image")]
            image: ImageRenderer::new(device)?,
            ranks: Vec::new(),
            ordered: Vec::new(),
        })
    }
}

/// Painter depth for one rank, using the route's own formula.
///
/// Images are prepared before the pass is encoded, so their depth must be
/// computed here with the same rule `DepthRoute::depth_for` uses: depth
/// decreases with rank, and the last rank is the nearest.
#[cfg(feature = "gpu-image")]
fn depth_for_rank(rank: u32, _order_len: usize) -> Result<f32, RenderError> {
    let cap = crate::render::backends::offscreen::depth::RANK_CAP;
    if rank >= cap {
        return Err(RenderError::Scene("image depth rank".into()));
    }
    Ok(1.0 - (rank as f32 + 1.0) / cap as f32)
}

/// Resolve painter order into stroke ranks and per-primitive ordered lists.
///
/// Returns the prepared scene or the typed error of the primitive that failed.
pub(crate) fn prepare(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    line: &mut LineRenderer,
    resources: &mut SceneResources,
    size: [u32; 2],
    frame: &SceneFrame<'_>,
) -> Result<PreparedScene, RenderError> {
    if frame.order.len() > 65536 {
        return Err(RenderError::Scene("scene ranks".into()));
    }
    resources.ranks.clear();
    resources.ordered.clear();
    // A fill batch may only merge two fills that are adjacent in the final
    // global order and share a clip. Any other item between them, including an
    // image, must open a new batch: the fills are then drawn on either side of
    // that item instead of blending together before it. The barrier is
    // therefore decided from the global order in one pass: a fill starts a new
    // batch whenever the previous item was not a fill.
    let mut barrier = true;
    for (rank, item) in frame.order.iter().enumerate() {
        match *item {
            SceneItem::Stroke(index) => {
                if index as usize != resources.ranks.len() {
                    return Err(RenderError::Scene("stroke order/count".into()));
                }
                resources.ranks.push(rank as u32);
                barrier = true;
            }
            #[cfg(feature = "gpu-fill")]
            SceneItem::Fill(id) => {
                resources
                    .ordered
                    .push(Ordered::Fill(id, rank as u32, barrier));
                // The next fill may merge with this one.
                barrier = false;
            }
            #[cfg(feature = "gpu-image")]
            SceneItem::Image(index) => {
                resources
                    .ordered
                    .push(Ordered::Image(index, rank as u32, barrier));
                // The next fill must start a new batch.
                barrier = true;
            }
        }
    }
    if resources.ranks.len() != frame.stroke_slots.len() {
        return Err(RenderError::Scene("missing stroke in scene".into()));
    }
    let target = LineTargetInfo {
        width: size[0],
        height: size[1],
        sample_count: 4,
    };
    let plan = line.prepare_frame_depth_ranked(
        device,
        queue,
        target,
        frame.lines,
        frame.paths,
        (frame.stroke_slots, &resources.ranks),
    )?;
    let staged = (|| {
        let mut uploads = line.shared_uploads(&plan)?;
        #[cfg(feature = "gpu-fill")]
        let fill_stats: FillStats = {
            #[cfg(feature = "gpu-image")]
            let fills: Vec<(FillHandle, u32, bool)> = resources
                .ordered
                .iter()
                .filter_map(|item| match item {
                    Ordered::Fill(id, rank, barrier) => Some((*id, *rank, *barrier)),
                    Ordered::Image(..) => None,
                })
                .collect();
            #[cfg(not(feature = "gpu-image"))]
            let fills: Vec<(FillHandle, u32, bool)> = resources
                .ordered
                .iter()
                .map(|item| {
                    let Ordered::Fill(id, rank, barrier) = *item;
                    (id, rank, barrier)
                })
                .collect();
            resources.fill.prepare(
                device,
                queue,
                &mut uploads,
                crate::render::primitives::fill::FillFrameInput {
                    scene: frame.fills,
                    transform: frame.transform,
                    size,
                    ordered: &fills,
                },
            )?
        };
        #[cfg(feature = "gpu-image")]
        let image_stats = {
            resources.image.begin_frame(frame.images.slot_count());
            let mut stats = ImageStats::default();
            for item in &resources.ordered {
                #[cfg(feature = "gpu-fill")]
                let Ordered::Image(index, rank, _) = *item else {
                    continue;
                };
                #[cfg(not(feature = "gpu-fill"))]
                let Ordered::Image(index, rank, _) = *item;
                let handle = *frame
                    .image_order
                    .get(index)
                    .ok_or(ImageError::StaleHandle)?;
                resources.image.note_slot(handle.slot)?;
                let draw = frame
                    .image_draws
                    .get(index)
                    .ok_or(ImageError::InvalidExtent("missing image draw"))?;
                // The image's depth is the route's painter depth for its
                // global rank, so the shader writes exactly what the frame
                // reports and interleaves with fills and strokes.
                let depth = depth_for_rank(rank, frame.order.len())?;
                let one = resources.image.prepare_one(
                    device,
                    queue,
                    &mut uploads,
                    frame.images,
                    handle,
                    draw,
                    frame.transform,
                    size,
                    depth,
                )?;
                stats.add(&one);
            }
            // Collector totals are frame-wide, so they are read once here
            // rather than summed per image (which would multiply them).
            stats.texture_copies = uploads.texture_copy_count();
            stats.staged_texture_bytes = uploads.texture_byte_count();
            stats.texture_ops = uploads.texture_op_count();
            stats
        };
        #[cfg(all(feature = "gpu-fill", feature = "gpu-image"))]
        let staged = (fill_stats, image_stats);
        #[cfg(all(feature = "gpu-fill", not(feature = "gpu-image")))]
        let staged = (fill_stats,);
        #[cfg(all(not(feature = "gpu-fill"), feature = "gpu-image"))]
        let staged = (image_stats,);
        Ok::<_, RenderError>(staged)
    })();
    match staged {
        #[cfg(all(feature = "gpu-fill", feature = "gpu-image"))]
        Ok((fill_stats, image_stats)) => Ok(PreparedScene {
            plan,
            fill: fill_stats,
            image: image_stats,
        }),
        #[cfg(all(feature = "gpu-fill", not(feature = "gpu-image")))]
        Ok((fill_stats,)) => Ok(PreparedScene {
            plan,
            fill: fill_stats,
        }),
        #[cfg(all(not(feature = "gpu-fill"), feature = "gpu-image"))]
        Ok((image_stats,)) => Ok(PreparedScene {
            plan,
            image: image_stats,
        }),
        Err(error) => {
            #[cfg(feature = "gpu-fill")]
            resources.fill.abort();
            #[cfg(feature = "gpu-image")]
            resources.image.abort();
            line.abort_compute_validated(&plan);
            Err(error)
        }
    }
}
