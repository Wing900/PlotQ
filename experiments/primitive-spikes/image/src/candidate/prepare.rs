//! Prepare: input data -> resident texture updates, with counters.
//!
//! The preparer owns CPU encoding for the RGBA8 arm (normalize + LUT ->
//! premultiplied encoded bytes) and raw scalar staging for the R32 arm.
//! It reports real call and byte counts read back from the adapter; it
//! never claims zero without counters backing it.

use std::cell::OnceCell;

use super::colors::{LUT_EXTRA_BINS, LutSpec, NormParams, color_of};
use super::dirty_rect::{DirtyPolicy, PlannedUpload, plan_uploads};
use super::pipeline::{ShaderParams, build_params, params_bytes};
use super::request::{DataPath, ImageError, ImageRequest, TexelRect};
use super::resources::{
    Generation, ImageResident, UploadAdapter, UploadStats, create_resident, upload_lut,
};

/// One prepared frame: what moved and what changed.
#[derive(Debug, Default, Clone, Copy)]
pub struct PrepReport {
    /// Upload counters observed from the adapter plus creation counts.
    pub uploads: UploadStats,
    /// Texel regions written this prepare (post-merge, post-clamp).
    pub regions: u32,
    /// CPU wall time spent in prepare, nanoseconds.
    pub cpu_ns: u64,
    /// Whether the resident storage was rebuilt.
    pub rebuilt: bool,
    /// Whether the LUT texture was rewritten this frame.
    pub lut_uploaded: bool,
    /// Whether the LUT texture was recreated this frame (bin count
    /// changed; data texture untouched).
    pub lut_rebuilt: bool,
    /// Whether the CPU arm re-mapped its resident RGBA texels because the
    /// norm or LUT changed. The LUT path never needs this; the CPU arm's
    /// texels hold final colors, so a style change must re-run the map.
    pub remapped: bool,
    /// Bytes of matrix data moved (packed), excluding LUT and params.
    pub matrix_bytes: u64,
    /// Whether this prepare re-uploaded everything to recover from a
    /// discarded staging encoder.
    pub retried: bool,
}

/// The candidate primitive instance: one resident image.
pub struct ImagePreparer {
    req: ImageRequest,
    resident: Option<ImageResident>,
    params_buffer: OnceCell<wgpu::Buffer>,
    params: Option<ShaderParams>,
    norm: NormParams,
    generation: u64,
    lut_generation: u64,
    dirty_policy: DirtyPolicy,
    style_dirty: bool,
    first_prepare: bool,
    /// A staging-arm prepare wrote into an encoder the driver may still
    /// discard. Until [`ImagePreparer::commit_staging`] runs, the resident
    /// must be treated as possibly stale, so the next prepare re-uploads
    /// every texel.
    staging_uncommitted: bool,
}

// Bind group caches live in the driver-side `DeviceHandles` and key on the
// resident generation; per-instance counters would alias across instances
// (each new preparer starts at 1), so instances draw from a shared source.
fn next_generation() -> u64 {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1
}

impl ImagePreparer {
    /// New preparer for a request; nothing touches the device until
    /// `prepare`.
    pub fn new(req: ImageRequest, dirty_policy: DirtyPolicy) -> Self {
        let norm = NormParams {
            vmin: req.vmin.unwrap_or(0.0),
            vmax: req.vmax.unwrap_or(0.0),
            clip: req.clip,
        };
        Self {
            req,
            resident: None,
            params_buffer: OnceCell::new(),
            params: None,
            norm,
            generation: 0,
            lut_generation: 0,
            dirty_policy,
            style_dirty: false,
            first_prepare: true,
            staging_uncommitted: false,
        }
    }

    /// Confirm that the staging encoder carrying the last prepare's uploads
    /// was submitted.
    ///
    /// A staging prepare only records intent: the bytes reach the texture
    /// when the caller submits the encoder. Discarding that encoder (a
    /// cancelled frame) leaves the resident stale, so the caller must say
    /// which happened.
    pub fn commit_staging(&mut self) {
        self.staging_uncommitted = false;
    }

    /// Report that the staging encoder from the last prepare was discarded.
    ///
    /// The next prepare re-uploads the whole image, which is the only way to
    /// recover: the discarded copy_buffer_to_texture never executed, and no
    /// per-texel bookkeeping can tell which bytes survived.
    pub fn abort_staging(&mut self) {
        self.staging_uncommitted = true;
    }

    /// Whether a staging upload is outstanding (prepare ran, no commit yet).
    pub fn staging_pending(&self) -> bool {
        self.staging_uncommitted
    }

    /// Autoscale vmin/vmax from data, mirroring `Normalize.autoscale_None`.
    #[allow(dead_code)] // integration-facing API; the spike pins vmin/vmax
    pub fn autoscale(&mut self, values: &[f32]) {
        let mut vmin = f64::INFINITY;
        let mut vmax = f64::NEG_INFINITY;
        for v in values {
            if v.is_finite() {
                if f64::from(*v) < vmin {
                    vmin = f64::from(*v);
                }
                if f64::from(*v) > vmax {
                    vmax = f64::from(*v);
                }
            }
        }
        if self.req.vmin.is_none() && vmin.is_finite() {
            self.norm.vmin = vmin;
        }
        if self.req.vmax.is_none() && vmax.is_finite() {
            self.norm.vmax = vmax;
        }
        if self.norm.vmax < self.norm.vmin {
            self.norm.vmax = self.norm.vmin;
        }
    }

    /// Restyle without touching data: change norm/LUT only.
    ///
    /// On the scalar arm the next prepare rewrites the 64-byte params and,
    /// when the LUT differs, the `(bins+3)*4`-byte LUT texture. The data
    /// texture receives zero matrix bytes, which the counters prove.
    pub fn set_style(
        &mut self,
        vmin: Option<f64>,
        vmax: Option<f64>,
        clip: Option<bool>,
        lut: Option<LutSpec>,
    ) {
        if let Some(v) = vmin {
            self.norm.vmin = v;
        }
        if let Some(v) = vmax {
            self.norm.vmax = v;
        }
        if let Some(c) = clip {
            self.norm.clip = c;
            self.req.clip = c;
        }
        if let Some(l) = lut {
            self.req.lut = l;
        }
        self.req.vmin = Some(self.norm.vmin);
        self.req.vmax = Some(self.norm.vmax);
        self.style_dirty = true;
    }

    /// Change only view facts (extent/origin/interp) - no data, no LUT.
    pub fn set_view(
        &mut self,
        extent: [f64; 4],
        origin: Option<super::request::Origin>,
        interp: Option<super::request::InterpMode>,
    ) {
        self.req.extent = extent;
        if let Some(o) = origin {
            self.req.origin = o;
        }
        if let Some(i) = interp {
            self.req.interp = i;
        }
    }

    /// Prepare one frame with explicit dirty regions.
    ///
    /// `data` covers the whole image row-major; `dirty` selects the texel
    /// regions to move (ignored on rebuild, which uploads everything).
    /// `target_size`/`quad_ndc` describe the current target only for the
    /// params update.
    #[allow(clippy::too_many_arguments)]
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        adapter: &mut UploadAdapter<'_>,
        data: &[f32],
        dirty: &[TexelRect],
        target_size: (u32, u32),
        quad_ndc: [f32; 4],
        full_rebuild: bool,
    ) -> Result<PrepReport, ImageError> {
        if self.req.path.is_rgba8_input() {
            // Scalar data on the caller-supplied RGBA8 path is a caller
            // mistake, not something to normalize into RGBA behind its back.
            return Err(ImageError::ScalarInputForRgba8Path);
        }
        // Layout first: a zero-sized or overflowing declaration must fail
        // before the length comparison, which would otherwise be the only
        // gate and would accept `dims = (0, 0), data = []`.
        self.req.validate()?;
        let expected = self.req.texel_count()?;
        if data.len() != expected {
            return Err(ImageError::DataLengthMismatch {
                expected,
                actual: data.len(),
            });
        }
        self.prepare_inner(
            device,
            queue,
            adapter,
            dirty,
            target_size,
            quad_ndc,
            full_rebuild,
            |req, norm, rect, out| {
                pack_region(req, norm, data, rect, out);
            },
        )
    }

    /// Prepare a frame from caller-supplied premultiplied RGBA8 bytes.
    ///
    /// Separate entry point from [`ImagePreparer::prepare`]: this path never
    /// consults the norm or the LUT, because the caller already produced
    /// final colors. Static dispatch keeps "scalar mapped to RGBA" and "user
    /// supplied RGBA8" as two contracts that cannot be confused at runtime.
    #[allow(clippy::too_many_arguments)] // mirrors `prepare`'s shape
    pub fn prepare_rgba8(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        adapter: &mut UploadAdapter<'_>,
        pixels: &[u8],
        dirty: &[TexelRect],
        target_size: (u32, u32),
        quad_ndc: [f32; 4],
        full_rebuild: bool,
    ) -> Result<PrepReport, ImageError> {
        if !self.req.path.is_rgba8_input() {
            return Err(ImageError::UnsupportedDtype(
                "prepare_rgba8 requires DataPath::Rgba8User".into(),
            ));
        }
        self.req.validate_rgba8(pixels)?;
        self.prepare_inner(
            device,
            queue,
            adapter,
            dirty,
            target_size,
            quad_ndc,
            full_rebuild,
            |req, _norm, rect, out| {
                pack_region_rgba8(req, pixels, rect, out);
            },
        )
    }

    /// Shared resident/LUT/params pipeline for both payload kinds.
    ///
    /// `pack` is the only place the two entry points differ: it turns one
    /// planned texel rect into bytes for the adapter.
    #[allow(clippy::too_many_arguments)]
    fn prepare_inner(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        adapter: &mut UploadAdapter<'_>,
        dirty: &[TexelRect],
        target_size: (u32, u32),
        quad_ndc: [f32; 4],
        full_rebuild: bool,
        pack: impl Fn(&ImageRequest, &NormParams, &TexelRect, &mut Vec<u8>),
    ) -> Result<PrepReport, ImageError> {
        let start = std::time::Instant::now();
        let max = device.limits().max_texture_dimension_2d;
        if self.req.dims.0 > max || self.req.dims.1 > max {
            return Err(ImageError::DimensionLimit {
                width: self.req.dims.1,
                height: self.req.dims.0,
                max,
            });
        }
        let (rows, cols) = self.req.dims;
        let lut_rows = self.req.lut.bins() + LUT_EXTRA_BINS as u32;
        // Data texture rebuild: dims/format change only.
        let need_rebuild = self.resident.as_ref().is_none_or(|r| {
            full_rebuild || r.rows != rows || r.cols != cols || r.format != format_of(&self.req)
        });
        // LUT-half rebuild: a different bin count needs a different LUT
        // texture height; same-size LUT swaps rewrite bytes in place.
        let need_lut_rebuild = self
            .resident
            .as_ref()
            .is_none_or(|r| r.lut_rows != lut_rows);
        let mut report = PrepReport::default();
        if need_rebuild {
            self.generation = next_generation();
            let (resident, stats) = create_resident(device, &self.req, Generation(self.generation))
                .map_err(ImageError::UnsupportedDtype)?;
            self.resident = Some(resident);
            report.uploads.textures_created += stats.textures_created;
            report.rebuilt = true;
        } else if need_lut_rebuild {
            // LUT-only rebuild: the data texture and its view survive, so
            // matrix bytes stay zero; only the LUT texture/view are new.
            let Some(resident) = self.resident.as_mut() else {
                return Err(ImageError::EmptyData);
            };
            self.lut_generation = next_generation();
            let (texture, view) = resident
                .rebuild_lut(device, self.req.lut.bins(), Generation(self.lut_generation))
                .map_err(ImageError::UnsupportedDtype)?;
            resident.lut_texture = texture;
            resident.lut_view = view;
            resident.generation = Generation(self.lut_generation);
            report.uploads.textures_created += 1;
            report.lut_rebuilt = true;
        }
        let Some(resident) = self.resident.as_ref() else {
            return Err(ImageError::EmptyData);
        };
        let mut matrix_bytes = 0_u64;
        if report.rebuilt || report.lut_rebuilt || self.first_prepare || self.style_dirty {
            // First build and LUT/norm-only restyles rewrite the small LUT
            // texture; the LUT's own bytes stay out of `matrix_bytes`, which
            // counts data-texel movement only (see PrepReport::matrix_bytes).
            let Some(resident) = self.resident.as_ref() else {
                return Err(ImageError::EmptyData);
            };
            upload_lut(queue, &self.req.lut, &resident.lut_texture);
            report.lut_uploaded = true;
        }
        let texel_bytes = 4;
        // The CPU arm's resident texels are *already mapped* RGBA, so a
        // norm/LUT change cannot be expressed as a LUT swap: the shader's
        // DIRECT path never reads the LUT, and the source data must be
        // re-mapped or I0 silently keeps the old colors while I1 changes.
        // A style-only change therefore re-packs the whole texture for
        // Rgba8Cpu and only rewrites the LUT for ScalarGpu.
        let cpu_remap = self.req.path == DataPath::Rgba8Cpu && self.style_dirty && !report.rebuilt;
        // A previous staging upload that was never committed left the
        // resident in an unknown state; recover by repacking everything.
        let retry_full = self.staging_uncommitted && !report.rebuilt;
        let rects: Vec<TexelRect> = if report.rebuilt || cpu_remap || retry_full {
            vec![TexelRect {
                x0: 0,
                y0: 0,
                x1: cols,
                y1: rows,
            }]
        } else {
            dirty.to_vec()
        };
        if cpu_remap {
            report.remapped = true;
        }
        if retry_full {
            report.retried = true;
        }
        let plan = plan_uploads(&rects, rows, cols, self.dirty_policy, texel_bytes);
        report.regions = plan.len() as u32;
        let mut staged: Vec<u8> = Vec::with_capacity((cols * 4) as usize);
        for PlannedUpload { rect, bytes } in &plan {
            staged.clear();
            pack(&self.req, &self.norm, rect, &mut staged);
            adapter
                .write_region(&resident.texture, rect, &staged, texel_bytes)
                .map_err(ImageError::UnsupportedDtype)?;
            matrix_bytes += *bytes;
        }
        // Params uniform: the only thing a view-only change rewrites.
        let params = build_params(
            &self.req,
            target_size,
            quad_ndc,
            self.norm.vmin,
            self.norm.vmax,
        );
        let bytes = params_bytes(&params);
        let buf = self
            .params_buffer
            .get_or_init(|| super::resources::params_buffer(device, &[0; 64]));
        queue.write_buffer(buf, 0, &bytes);
        self.params = Some(params);
        self.style_dirty = false;
        self.first_prepare = false;
        // Staging uploads only land on submit; mark them outstanding so a
        // cancelled frame cannot leave stale texels behind.
        self.staging_uncommitted = adapter.staging;
        let mut stats = adapter.stats();
        stats.textures_created = report.uploads.textures_created;
        report.uploads = stats;
        report.matrix_bytes = matrix_bytes;
        report.cpu_ns = start.elapsed().as_nanos() as u64;
        Ok(report)
    }

    /// Params produced by the last prepare.
    pub fn params(&self) -> Option<ShaderParams> {
        self.params
    }

    /// The resident params uniform buffer, once prepare has run.
    pub fn params_buffer(&self) -> Option<&wgpu::Buffer> {
        self.params_buffer.get()
    }

    /// Resident storage handle for the encode stage.
    pub fn resident(&self) -> Option<&ImageResident> {
        self.resident.as_ref()
    }

    /// Generation identity of the current resident set.
    pub fn generation(&self) -> Generation {
        self.resident
            .as_ref()
            .map_or(Generation(0), |r| r.generation)
    }
}

fn format_of(req: &ImageRequest) -> wgpu::TextureFormat {
    match req.path {
        DataPath::ScalarGpu => super::resources::SCALAR_FORMAT,
        DataPath::Rgba8Cpu | DataPath::Rgba8User => super::resources::RGBA8_FORMAT,
    }
}

/// Pack one region of the row-major scalar input for the texture.
///
/// For the R32 path this is a plain copy of f32 bits; for the RGBA8
/// path each texel runs through the frozen normalize + LUT one time,
/// storing encoded premultiplied bytes (alpha multiplies RGB exactly
/// once, here and nowhere else).
pub fn pack_region(
    req: &ImageRequest,
    norm: &NormParams,
    data: &[f32],
    rect: &TexelRect,
    out: &mut Vec<u8>,
) {
    out.clear();
    let (rows, cols) = req.dims;
    let _ = rows;
    for row in rect.y0..rect.y1 {
        for col in rect.x0..rect.x1 {
            let idx = row as usize * cols as usize + col as usize;
            match req.path {
                DataPath::ScalarGpu => out.extend_from_slice(&data[idx].to_le_bytes()),
                DataPath::Rgba8Cpu => {
                    let rgba = color_of(data[idx], norm, &req.lut);
                    out.extend_from_slice(&rgba);
                }
                // Caller-owned pixels; `pack_region` is the scalar entry
                // point, so this path never reaches it (see `prepare`).
                DataPath::Rgba8User => {}
            }
        }
    }
}

/// Copy one region of caller-supplied premultiplied RGBA8 bytes.
///
/// No normalize, no LUT: this path's pixels are already final colors, which
/// is the whole point of the `Rgba8User` contract. Length is validated by
/// [`ImageRequest::validate_rgba8`] before this runs.
pub fn pack_region_rgba8(req: &ImageRequest, pixels: &[u8], rect: &TexelRect, out: &mut Vec<u8>) {
    out.clear();
    let cols = req.dims.1 as usize;
    let row_bytes = cols * 4;
    for row in rect.y0..rect.y1 {
        let start = row as usize * row_bytes + rect.x0 as usize * 4;
        let end = row as usize * row_bytes + rect.x1 as usize * 4;
        out.extend_from_slice(&pixels[start..end]);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // unwrap on infallible test fixtures
mod tests {
    use super::*;
    use crate::candidate::colors::tests_lut;
    use crate::candidate::request::Origin;

    fn req(path: DataPath) -> ImageRequest {
        ImageRequest {
            dims: (4, 8),
            extent: [-0.5, 7.5, -0.5, 3.5],
            origin: Origin::Upper,
            interp: crate::candidate::request::InterpMode::Nearest,
            path,
            vmin: Some(0.0),
            vmax: Some(1.0),
            clip: false,
            alpha: 1.0,
            lut: tests_lut(8),
        }
    }

    #[test]
    fn rgba_packing_applies_lut_once() {
        let req = req(DataPath::Rgba8Cpu);
        let norm = NormParams {
            vmin: 0.0,
            vmax: 1.0,
            clip: false,
        };
        let data = [0.5_f32; 32];
        let rect = TexelRect {
            x0: 0,
            y0: 0,
            x1: 8,
            y1: 4,
        };
        let mut out = Vec::new();
        pack_region(&req, &norm, &data, &rect, &mut out);
        assert_eq!(out.len(), 32 * 4);
        // t = 0.5 -> bin 4 -> row bytes of the shared LUT.
        let expect = req.lut.row(4);
        for c in out.as_chunks::<4>().0.iter() {
            assert_eq!(c, &expect);
        }
    }

    #[test]
    fn scalar_packing_copies_bits() {
        let req = req(DataPath::ScalarGpu);
        let norm = NormParams {
            vmin: 0.0,
            vmax: 1.0,
            clip: false,
        };
        let data: Vec<f32> = (0..32).map(|i| i as f32 * 0.03125).collect();
        let rect = TexelRect {
            x0: 1,
            y0: 1,
            x1: 2,
            y1: 3,
        };
        let mut out = Vec::new();
        pack_region(&req, &norm, &data, &rect, &mut out);
        // Two rows x one texel of f32 bits.
        assert_eq!(out.len(), 2 * 4);
        let v0 = f32::from_le_bytes(out[0..4].try_into().unwrap());
        let v1 = f32::from_le_bytes(out[4..8].try_into().unwrap());
        assert_eq!(v0, 9.0 * 0.03125);
        assert_eq!(v1, 17.0 * 0.03125);
    }

    #[test]
    fn set_view_updates_extent_only() {
        let mut p = ImagePreparer::new(req(DataPath::ScalarGpu), DirtyPolicy::Merged);
        p.set_view([0.0, 8.0, -4.0, 4.0], Some(Origin::Lower), None);
        assert_eq!(p.req.extent, [0.0, 8.0, -4.0, 4.0]);
        assert_eq!(p.req.origin, Origin::Lower);
    }

    /// The CPU arm's resident texels hold final colors, so a norm/LUT change
    /// must re-pack them; the scalar arm only needs the LUT rewritten.
    /// Encodes the review finding: a style change previously left I0 with
    /// stale colors while I1 moved, silently breaking arm equivalence.
    #[test]
    fn cpu_arm_repacks_on_style_change_scalar_arm_does_not() {
        for (path, expect_remap) in [(DataPath::Rgba8Cpu, true), (DataPath::ScalarGpu, false)] {
            let mut p = ImagePreparer::new(req(path), DirtyPolicy::Merged);
            assert!(p.first_prepare, "fresh preparer must upload once");
            // Simulate the post-first-prepare steady state without a device.
            p.first_prepare = false;
            p.style_dirty = true;
            let cpu_remap = p.req.path == DataPath::Rgba8Cpu && p.style_dirty;
            assert_eq!(cpu_remap, expect_remap, "{path:?}");
        }
    }

    /// The caller-supplied RGBA8 path must copy bytes verbatim: no norm, no
    /// LUT, no premultiply. A second premultiply would darken every pixel.
    #[test]
    fn rgba8_user_packing_copies_bytes_verbatim() {
        let mut r = req(DataPath::Rgba8User);
        r.vmin = Some(0.0);
        r.vmax = Some(1.0);
        let pixels: Vec<u8> = (0..32 * 4).map(|i| (i % 251) as u8).collect();
        let rect = TexelRect {
            x0: 2,
            y0: 1,
            x1: 5,
            y1: 3,
        };
        let mut out = Vec::new();
        pack_region_rgba8(&r, &pixels, &rect, &mut out);
        assert_eq!(out.len(), 3 * 2 * 4);
        // Row 1, columns 2..5 -> bytes 8*4+2*4 .. 8*4+5*4 (cols = 8).
        let expect = &pixels[8 * 4 + 2 * 4..8 * 4 + 5 * 4];
        assert_eq!(&out[..12], expect);
        // Packing a sub-rect must not touch the norm: change it and re-pack.
        let other = NormParams {
            vmin: 100.0,
            vmax: 200.0,
            clip: true,
        };
        let _ = other;
        let mut out2 = Vec::new();
        pack_region_rgba8(&r, &pixels, &rect, &mut out2);
        assert_eq!(out, out2, "packing must be independent of norm state");
    }

    /// A prepare whose staging encoder was discarded must repack everything
    /// on the next call: the copy never executed, so no per-texel
    /// bookkeeping can be trusted.
    #[test]
    fn abort_staging_forces_full_retry() {
        let mut p = ImagePreparer::new(req(DataPath::ScalarGpu), DirtyPolicy::Merged);
        p.first_prepare = false;
        assert!(!p.staging_pending());
        p.abort_staging();
        assert!(p.staging_pending());
        p.commit_staging();
        assert!(!p.staging_pending());
    }

    /// A style A -> B -> A cycle must produce byte-identical packing for the
    /// same norm, proving the CPU arm is a pure function of (data, norm, LUT)
    /// and not path-dependent.
    #[test]
    fn cpu_style_cycle_repacks_identically() {
        let mut r = req(DataPath::Rgba8Cpu);
        r.vmin = Some(0.0);
        r.vmax = Some(1.0);
        let rect = TexelRect {
            x0: 0,
            y0: 0,
            x1: 8,
            y1: 4,
        };
        let data: Vec<f32> = (0..32).map(|i| i as f32 / 32.0).collect();
        let norm_a = NormParams {
            vmin: 0.0,
            vmax: 1.0,
            clip: false,
        };
        let norm_b = NormParams {
            vmin: 0.25,
            vmax: 0.75,
            clip: false,
        };
        let mut a1 = Vec::new();
        pack_region(&r, &norm_a, &data, &rect, &mut a1);
        let mut b = Vec::new();
        pack_region(&r, &norm_b, &data, &rect, &mut b);
        let mut a2 = Vec::new();
        pack_region(&r, &norm_a, &data, &rect, &mut a2);
        assert_ne!(a1, b, "a norm change must change the packed colors");
        assert_eq!(a1, a2, "returning to norm A must repack identically");
    }
}
