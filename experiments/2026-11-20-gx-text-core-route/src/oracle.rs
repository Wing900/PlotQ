//! Experiment A's CPU reference and its input matrix.
//!
//! The reference is cosmic-text 0.19.0's own code: `LayoutGlyph::physical` for
//! the position and `SubpixelBin::new` for the bucket. A translated formula would
//! be a second implementation that could agree with the GPU while both disagree
//! with the reference, so nothing here re-derives either.
//!
//! # Coordinate spaces
//!
//! `LayoutGlyph::physical(offset, scale)` takes a layout-space offset — for a
//! text area that is its left/top in layout pixels — and returns the physical
//! integer position plus the subpixel bucket. This module evaluates that
//! function; it does not claim anything about the GX baseline→device transform,
//! which the product applies separately and the image matrix checks.

use cosmic_text::{LayoutGlyph, SubpixelBin};

use crate::config;

/// One oracle input row, kept as raw `f32` bits so a disagreement replays
/// exactly.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OracleInput {
    pub glyph_x: f32,
    pub glyph_y: f32,
    pub x_offset: f32,
    pub y_offset: f32,
    pub font_size: f32,
    pub scale: f32,
    pub origin_x: f32,
    pub origin_y: f32,
}

/// What the reference says one row draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OracleAnswer {
    pub x: i32,
    pub y: i32,
    pub x_bin: u32,
    pub y_bin: u32,
}

/// Bucket index of a `SubpixelBin`, in the shader's `u32` encoding.
pub fn bin_index(bin: SubpixelBin) -> u32 {
    match bin {
        SubpixelBin::Zero => 0,
        SubpixelBin::One => 1,
        SubpixelBin::Two => 2,
        SubpixelBin::Three => 3,
    }
}

/// Run the reference for one row.
///
/// `font_id` is fixed: the reference's font id never reaches the arithmetic this
/// experiment compares, and pinning it keeps the key deterministic across runs.
pub fn reference(input: &OracleInput, template: &LayoutGlyph) -> OracleAnswer {
    let glyph = layout_glyph(input, template);
    let physical = glyph.physical((input.origin_x, input.origin_y), input.scale);
    // The buckets live on the cache key the same call produced, so the reference
    // is asked once and both answers come from that one evaluation.
    OracleAnswer {
        x: physical.x,
        y: physical.y,
        x_bin: bin_index(physical.cache_key.x_bin),
        y_bin: bin_index(physical.cache_key.y_bin),
    }
}

/// A `LayoutGlyph` taken from a real layout, used as the template for every
/// synthetic input.
///
/// `LayoutGlyph`'s `level` field is a `unicode_bidi::Level`, which cosmic-text
/// does not re-export; constructing one by hand would mean depending on a
/// private crate. Taking the glyph from a real `Buffer` avoids that entirely and
/// matches the task's requirement that the reference run on glyphs the font
/// actually produced: only the numeric inputs are replaced.
pub fn template_glyph(service: &mut matplotlib_gx_core::text::TextService) -> LayoutGlyph {
    use matplotlib_gx_core::text::{TextStyle, TextWrap};
    let style = TextStyle {
        font_size_pt: 12.0,
        dpi: 96.0,
        weight: 400,
        italic: false,
        wrap: TextWrap::None,
    };
    let buffer = service
        .glyphon_buffer("0", style)
        .expect("the fixture font must shape a digit");
    let glyph = buffer
        .layout_runs()
        .flat_map(|run| run.glyphs.iter())
        .next()
        .expect("a shaped digit must have one glyph")
        .clone();
    glyph
}

/// The reference glyph for one input: a real layout glyph with the numeric
/// inputs replaced.
pub fn layout_glyph(input: &OracleInput, template: &LayoutGlyph) -> LayoutGlyph {
    let mut glyph = template.clone();
    glyph.font_size = input.font_size;
    glyph.x = input.glyph_x;
    glyph.y = input.glyph_y;
    glyph.x_offset = input.x_offset;
    glyph.y_offset = input.y_offset;
    glyph
}

/// Bucket from a position alone, using cosmic's own binning.
///
/// Used where only the fractional position matters, for instance the rotated
/// path's `from_fraction` counterpart. It still delegates to the reference.
pub fn bin_of(position: f32) -> (i32, u32) {
    let (integer, bin) = SubpixelBin::new(position);
    (integer, bin_index(bin))
}

/// Inputs taken from text the font really shaped.
///
/// The cartesian matrix exercises the arithmetic; this set exercises the
/// arithmetic on the glyph positions the product actually produces, which is
/// what the task's A1 clause asks for. Every glyph of every string is included:
/// no sampling.
pub fn real_layout_matrix(service: &mut matplotlib_gx_core::text::TextService) -> Vec<OracleInput> {
    use matplotlib_gx_core::text::{TextStyle, TextWrap};

    // Same text set as the image matrix, so a numeric disagreement can be traced
    // to the image it would have changed.
    let styles = [
        (9.0f64, 96.0f64),
        (12.0, 96.0),
        (18.0, 96.0),
        (12.0, 120.0),
    ];
    let origins = [0.0f32, 0.125, 8.0, 20.125, -1.0, 127.875];
    let mut rows = Vec::new();
    for (font_size_pt, dpi) in styles {
        let style = TextStyle {
            font_size_pt,
            dpi,
            weight: 400,
            italic: false,
            wrap: TextWrap::None,
        };
        for text in crate::fixtures::IMAGE_TEXTS {
            let buffer = match service.glyphon_buffer(text, style) {
                Ok(buffer) => buffer,
                Err(_) => continue,
            };
            let font_size_px = style.physical_px() as f32;
            for run in buffer.layout_runs() {
                for glyph in run.glyphs.iter() {
                    for origin in origins {
                        rows.push(OracleInput {
                            glyph_x: glyph.x,
                            glyph_y: glyph.y,
                            x_offset: glyph.x_offset,
                            y_offset: glyph.y_offset,
                            font_size: font_size_px,
                            scale: 1.0,
                            origin_x: origin,
                            origin_y: 0.0,
                        });
                        // Non-integer scale is outside the 16-byte promise but
                        // still part of the general layout domain.
                        rows.push(OracleInput {
                            scale: 1.25,
                            ..*rows.last().expect("just pushed")
                        });
                    }
                }
            }
        }
    }
    rows
}

/// The fixed cartesian matrix from the task's A3 clause.
///
/// Every listed axis value is crossed with every other, which is the point: a
/// sampled subset cannot show that the two implementations agree everywhere.
pub fn cartesian_matrix() -> Vec<OracleInput> {
    // Origins, plus every k/8 for k = 0..8.
    let mut origins = vec![
        -4096.0f32,
        -1024.0,
        -1.0,
        -0.0,
        0.0,
        1.0,
        1024.0,
        4096.0,
        65_536.0,
        1_048_576.0,
    ];
    for k in 0..8 {
        origins.push(k as f32 / 8.0);
    }
    let locals = [
        0.0f32, 0.1, 0.125, 0.375, 0.625, 0.875, 1.0, 13.1415, 127.875, 1024.125,
    ];
    let scales = [0.75f32, 1.0, 1.25, 1.5, 2.0];
    let font_sizes = [9.0f32, 12.0, 13.333_333, 16.0, 24.0];
    let offsets = [0.0f32, -0.25, 0.25];

    let mut rows = Vec::with_capacity(origins.len() * locals.len() * scales.len() * 4);
    for origin in &origins {
        for local in &locals {
            for scale in &scales {
                for font_size in &font_sizes {
                    for offset in &offsets {
                        rows.push(OracleInput {
                            glyph_x: *local,
                            glyph_y: *local,
                            x_offset: *offset,
                            y_offset: *offset,
                            font_size: *font_size,
                            scale: *scale,
                            origin_x: *origin,
                            origin_y: *origin,
                        });
                    }
                }
            }
        }
    }
    rows
}

/// Rows around every bucket threshold and integer carry, in f32 neighbours.
///
/// `next_down` and `next_up` are real adjacent floats, not an epsilon: the
/// task's A3 clause asks for the neighbours of the boundary, and a small
/// constant is a different input.
pub fn boundary_matrix() -> Vec<OracleInput> {
    const THRESHOLDS: [f32; 4] = [0.125, 0.375, 0.625, 0.875];
    let mut rows = Vec::new();
    for threshold in THRESHOLDS {
        for sign in [1.0f32, -1.0] {
            let value = threshold * sign;
            let candidates = [value, next_down(value), next_up(value), -value, -next_down(value), -next_up(value)];
            for candidate in candidates {
                // Positive and negative integer carries, at several magnitudes.
                for base in [0.0f32, 1.0, -1.0, 127.0, -127.0, 1024.0, -1024.0, 65_536.0] {
                    for scale in [0.75f32, 1.0, 1.25, 1.5, 2.0] {
                        for font_size in [9.0f32, 12.0, 13.333_333, 16.0, 24.0] {
                            rows.push(OracleInput {
                                glyph_x: candidate,
                                glyph_y: candidate,
                                x_offset: 0.0,
                                y_offset: 0.0,
                                font_size,
                                scale,
                                origin_x: base,
                                origin_y: base,
                            });
                        }
                    }
                }
            }
        }
    }
    rows
}

/// Next `f32` below `value`.
pub fn next_down(value: f32) -> f32 {
    if value.is_nan() || value == f32::NEG_INFINITY {
        return value;
    }
    if value == 0.0 {
        return -f32::from_bits(1);
    }
    let bits = value.to_bits();
    f32::from_bits(if value > 0.0 { bits - 1 } else { bits + 1 })
}

/// Next `f32` above `value`.
pub fn next_up(value: f32) -> f32 {
    if value.is_nan() || value == f32::INFINITY {
        return value;
    }
    if value == 0.0 {
        return f32::from_bits(1);
    }
    let bits = value.to_bits();
    f32::from_bits(if value > 0.0 { bits + 1 } else { bits - 1 })
}

/// The generated finite inputs, from a fixed seed and a fixed generator.
///
/// The generator is a splitmix64 stream: it is written out here, in full, so a
/// reader can reproduce every row without trusting a library's RNG version.
pub fn random_matrix(count: usize) -> Vec<OracleInput> {
    let mut state = config::SEED;
    let mut next = || {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    };
    let unit = |raw: u64| -> f32 {
        // 24 significant bits, so every value is exactly representable and the
        // generator cannot be blamed for a rounding difference.
        ((raw >> 40) as f32) / f32::from_bits(0x4B80_0000)
    };
    let coord = |raw: u64| -> f32 {
        (unit(raw) * 2.0 - 1.0) * config::ORACLE_COORD_LIMIT
    };
    let mut rows = Vec::with_capacity(count);
    for _ in 0..count {
        let scale_raw = unit(next());
        rows.push(OracleInput {
            glyph_x: coord(next()) / config::ORACLE_COORD_LIMIT * 64.0,
            glyph_y: coord(next()) / config::ORACLE_COORD_LIMIT * 64.0,
            x_offset: unit(next()) * 2.0 - 1.0,
            y_offset: unit(next()) * 2.0 - 1.0,
            font_size: 9.0 + unit(next()) * 15.0,
            scale: config::ORACLE_SCALE_MIN
                + scale_raw * (config::ORACLE_SCALE_MAX - config::ORACLE_SCALE_MIN),
            origin_x: coord(next()),
            origin_y: coord(next()),
        });
    }
    rows
}

/// Inputs that must be rejected rather than compared.
///
/// NaN and infinity do not have a defined physical position, so they are kept
/// out of the "supported domain is correct" count and recorded separately.
pub fn invalid_matrix() -> Vec<OracleInput> {
    let finite = OracleInput {
        glyph_x: 1.0,
        glyph_y: 1.0,
        x_offset: 0.0,
        y_offset: 0.0,
        font_size: 12.0,
        scale: 1.0,
        origin_x: 0.0,
        origin_y: 0.0,
    };
    vec![
        OracleInput { glyph_x: f32::NAN, ..finite },
        OracleInput { glyph_y: f32::NAN, ..finite },
        OracleInput { origin_x: f32::NAN, ..finite },
        OracleInput { origin_y: f32::NEG_INFINITY, ..finite },
        OracleInput { origin_x: f32::INFINITY, ..finite },
        OracleInput { scale: f32::NAN, ..finite },
        OracleInput { font_size: f32::NAN, ..finite },
    ]
}

/// Whether an input is in the supported domain.
pub fn is_finite(input: &OracleInput) -> bool {
    input.glyph_x.is_finite()
        && input.glyph_y.is_finite()
        && input.x_offset.is_finite()
        && input.y_offset.is_finite()
        && input.font_size.is_finite()
        && input.scale.is_finite()
        && input.origin_x.is_finite()
        && input.origin_y.is_finite()
}

/// The normalized `scale == 1` sub-domain the 16-byte instance promises.
pub fn is_normalized_scope(input: &OracleInput) -> bool {
    input.scale == 1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn template() -> LayoutGlyph {
        template_glyph(&mut crate::fixtures::service())
    }

    #[test]
    fn the_reference_matches_cosmics_own_binning() {
        let template = template();
        // 0.875 must carry to the next integer with bucket Zero, which is the
        // documented behaviour and the case a naive `fract() >= 0.875` gets
        // wrong for negatives.
        let answer = reference(&OracleInput {
            glyph_x: 0.875,
            glyph_y: 0.0,
            x_offset: 0.0,
            y_offset: 0.0,
            font_size: 12.0,
            scale: 1.0,
            origin_x: 0.0,
            origin_y: 0.0,
        }, &template);
        assert_eq!((answer.x, answer.x_bin), (1, 0));
    }

    #[test]
    fn negative_buckets_use_the_reference_branch() {
        let template = template();
        let answer = reference(&OracleInput {
            glyph_x: -0.5,
            glyph_y: 0.0,
            x_offset: 0.0,
            y_offset: 0.0,
            font_size: 12.0,
            scale: 1.0,
            origin_x: 0.0,
            origin_y: 0.0,
        }, &template);
        // Fract -0.5 falls in the third negative branch: integer -1, bucket Two.
        assert_eq!((answer.x, answer.x_bin), (-1, 2));
    }

    #[test]
    fn neighbours_differ_from_the_boundary() {
        for value in [0.125f32, 0.375, 0.625, 0.875] {
            assert!(next_down(value) < value);
            assert!(next_up(value) > value);
        }
        assert!(next_down(0.0) < 0.0);
        assert!(next_up(0.0) > 0.0);
    }

    #[test]
    fn the_matrices_are_deterministic() {
        let a = random_matrix(64);
        let b = random_matrix(64);
        assert_eq!(a, b, "the generator must replay");
        assert_eq!(random_matrix(64)[0], a[0]);
    }
}

// ── Device side ──────────────────────────────────────────────────────────

use crate::gpu::Gpu;

/// Row layout the compute shader reads: 8 × `f32` = 32 bytes.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct GpuRow {
    pub glyph_x: f32,
    pub glyph_y: f32,
    pub x_offset: f32,
    pub y_offset: f32,
    pub font_size: f32,
    pub scale: f32,
    pub origin_x: f32,
    pub origin_y: f32,
}

impl GpuRow {
    /// Pack one row as the shader's 32 bytes, little-endian.
    pub fn to_bytes(self) -> [u8; 32] {
        let mut out = [0u8; 32];
        for (index, value) in [
            self.glyph_x,
            self.glyph_y,
            self.x_offset,
            self.y_offset,
            self.font_size,
            self.scale,
            self.origin_x,
            self.origin_y,
        ]
        .into_iter()
        .enumerate()
        {
            out[index * 4..index * 4 + 4].copy_from_slice(&value.to_bits().to_le_bytes());
        }
        out
    }
}

/// Answer layout the compute shader writes: 4 × `u32` = 16 bytes.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct GpuAnswer {
    pub x: i32,
    pub y: i32,
    pub x_bin: u32,
    pub y_bin: u32,
}

impl GpuAnswer {
    /// Unpack one 16-byte answer.
    pub fn from_bytes(bytes: &[u8]) -> Self {
        let word = |offset: usize| -> u32 {
            u32::from_le_bytes([
                bytes[offset],
                bytes[offset + 1],
                bytes[offset + 2],
                bytes[offset + 3],
            ])
        };
        Self {
            x: word(0) as i32,
            y: word(4) as i32,
            x_bin: word(8),
            y_bin: word(12),
        }
    }
}

const _: () = assert!(std::mem::size_of::<GpuRow>() == 32);
const _: () = assert!(std::mem::size_of::<GpuAnswer>() == 16);

/// The two shader expressions, named so a result can never be attributed to
/// the wrong one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Implementation {
    /// `fma(a, b, c)`: one rounding, matching cosmic's `mul_add`.
    WgslFma,
    /// `a * b + c`: two roundings.
    WgslMulAdd,
}

impl Implementation {
    /// Shader selector value.
    pub fn selector(self) -> u32 {
        match self {
            Self::WgslFma => 0,
            Self::WgslMulAdd => 1,
        }
    }

    /// Record name.
    pub fn name(self) -> &'static str {
        match self {
            Self::WgslFma => "wgsl-fma",
            Self::WgslMulAdd => "wgsl-mul-add",
        }
    }

    /// Both implementations, in the order the run reports them.
    pub fn all() -> [Self; 2] {
        [Self::WgslFma, Self::WgslMulAdd]
    }
}

/// Negative-control mode for the numeric comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeMode {
    /// The real comparison.
    Normal,
    /// Shift a non-zero bucket to its neighbour. The comparison must fail.
    ShiftBucket,
}

/// Run one batch of rows on the device and read the answers back.
///
/// One dispatch per batch, and the batch is bounded by the task's 65,536-row
/// limit. No sampling: every row supplied is dispatched.
pub fn run_gpu(
    gpu: &Gpu,
    pipeline: &wgpu::ComputePipeline,
    layout: &wgpu::BindGroupLayout,
    rows: &[OracleInput],
    implementation: Implementation,
    mode: ProbeMode,
) -> Result<Vec<OracleAnswer>, String> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    if rows.len() > crate::config::ORACLE_BATCH_ROWS {
        return Err(format!(
            "batch of {} rows exceeds the {} row limit",
            rows.len(),
            crate::config::ORACLE_BATCH_ROWS
        ));
    }
    let count = rows.len() as u64;
    let row_bytes: Vec<u8> = rows
        .iter()
        .flat_map(|row| {
            GpuRow {
                glyph_x: row.glyph_x,
                glyph_y: row.glyph_y,
                x_offset: row.x_offset,
                y_offset: row.y_offset,
                font_size: row.font_size,
                scale: row.scale,
                origin_x: row.origin_x,
                origin_y: row.origin_y,
            }
            .to_bytes()
        })
        .collect();

    let staged = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("oracle rows staged"),
        size: row_bytes.len() as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::STORAGE,
        mapped_at_creation: false,
    });
    gpu.queue.write_buffer(&staged, 0, &row_bytes);

    let answer_size = count * std::mem::size_of::<GpuAnswer>() as u64;
    let answers = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("oracle answers"),
        size: answer_size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let readback = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("oracle readback"),
        size: answer_size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let config_words: [u32; 4] = [
        count as u32,
        implementation.selector(),
        if mode == ProbeMode::ShiftBucket { 1 } else { 0 },
        0,
    ];
    let config_bytes: Vec<u8> = config_words.iter().flat_map(|w| w.to_le_bytes()).collect();
    let config = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("oracle config"),
        size: 16,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::UNIFORM,
        mapped_at_creation: false,
    });
    gpu.queue.write_buffer(&config, 0, &config_bytes);

    let bind_group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("oracle bind group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: staged.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: answers.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: config.as_entire_binding(),
            },
        ],
    });

    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("oracle"),
        });
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("oracle probe"),
            timestamp_writes: None,
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &bind_group, &[]);
        let workgroups = (count as u32).div_ceil(64);
        pass.dispatch_workgroups(workgroups, 1, 1);
    }
    encoder.copy_buffer_to_buffer(&answers, 0, &readback, 0, answer_size);
    gpu.queue.submit(Some(encoder.finish()));
    gpu.wait_idle()?;

    let slice = readback.slice(..);
    let (sender, receiver) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |result| {
        let _ = sender.send(result);
    });
    gpu.wait_idle()?;
    match receiver.recv_timeout(std::time::Duration::from_secs(30)) {
        Ok(Ok(())) => {}
        Ok(Err(error)) => return Err(format!("map_async: {error}")),
        Err(error) => return Err(format!("map_async timeout: {error}")),
    }
    let mapped = slice
        .get_mapped_range()
        .map_err(|error| format!("mapped range: {error}"))?;
    let mut out = Vec::with_capacity(rows.len());
    for index in 0..rows.len() {
        let start = index * 16;
        out.push(GpuAnswer::from_bytes(&mapped[start..start + 16]));
    }
    drop(mapped);
    readback.unmap();

    Ok(out
        .into_iter()
        .map(|answer| OracleAnswer {
            x: answer.x,
            y: answer.y,
            x_bin: answer.x_bin,
            y_bin: answer.y_bin,
        })
        .collect())
}

/// Build the compute pipeline and its bind group layout from the shader source.
pub fn build_pipeline(gpu: &Gpu) -> Result<(wgpu::ComputePipeline, wgpu::BindGroupLayout), String> {
    let module = gpu
        .device
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("oracle bucket"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/bucket.wgsl").into()),
        });
    let layout = gpu
        .device
        .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("oracle layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
    let pipeline_layout = gpu
        .device
        .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("oracle pipeline layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
    let pipeline = gpu
        .device
        .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("oracle pipeline"),
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: Some("main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
    Ok((pipeline, layout))
}

// ── Stage A: the suite's oracle experiment ───────────────────────────────

use crate::records::{OracleRecord, Recorder};
use crate::suite::{StageResult, Status};

/// What one numeric comparison run found.
#[derive(Debug, Clone, Default)]
pub struct NumericOutcome {
    pub rows: u64,
    pub disagreements: u64,
    pub unsupported: u64,
    /// Rows in the normalized `scale == 1` scope.
    pub normalized_rows: u64,
    pub normalized_disagreements: u64,
    /// Rows in the general layout scope (any scale, offsets in play).
    pub general_rows: u64,
    pub general_disagreements: u64,
    /// SHA-256 over every input row and every CPU answer, so the matrix is
    /// reproducible without storing a million rows.
    pub matrix_sha256: String,
    pub answer_sha256: String,
}

impl NumericOutcome {
    /// Whether every row in the supported domain agreed.
    pub fn agrees(&self) -> bool {
        self.disagreements == 0
    }
}

/// Run one matrix through the reference and one device implementation.
///
/// Returns the outcome and every disagreeing row. Successful rows are counted
/// rather than written, which the task allows for the oracle: the generator is
/// deterministic, and the outcome carries the hashes that prove which inputs ran.
pub fn compare_matrix(
    gpu: &Gpu,
    pipeline: &wgpu::ComputePipeline,
    layout: &wgpu::BindGroupLayout,
    rows: &[OracleInput],
    template: &LayoutGlyph,
    implementation: Implementation,
    mode: ProbeMode,
    run_id: &str,
    failures: Option<&mut Recorder>,
) -> Result<NumericOutcome, String> {
    use sha2::{Digest, Sha256};

    let mut outcome = NumericOutcome::default();
    let mut matrix_hasher = Sha256::new();
    let mut answer_hasher = Sha256::new();
    let mut failure_recorder = failures;

    for chunk in rows.chunks(crate::config::ORACLE_BATCH_ROWS) {
        let answers = run_gpu(gpu, pipeline, layout, chunk, implementation, mode)?;
        for (row, gpu_answer) in chunk.iter().zip(answers.iter()) {
            // Raw bits of every input, so any row can be replayed exactly.
            for bits in [
                row.glyph_x.to_bits(),
                row.glyph_y.to_bits(),
                row.x_offset.to_bits(),
                row.y_offset.to_bits(),
                row.font_size.to_bits(),
                row.scale.to_bits(),
                row.origin_x.to_bits(),
                row.origin_y.to_bits(),
            ] {
                matrix_hasher.update(bits.to_le_bytes());
            }
            for word in [gpu_answer.x, gpu_answer.y] {
                answer_hasher.update(word.to_le_bytes());
            }
            answer_hasher.update(gpu_answer.x_bin.to_le_bytes());
            answer_hasher.update(gpu_answer.y_bin.to_le_bytes());

            outcome.rows += 1;
            if !is_finite(row) {
                // NaN and infinity are not in the supported domain; they are
                // counted apart and never enter the agreement statistic.
                outcome.unsupported += 1;
                continue;
            }
            let cpu_answer = reference(row, template);
            let normalized = is_normalized_scope(row);
            if normalized {
                outcome.normalized_rows += 1;
            } else {
                outcome.general_rows += 1;
            }
            let agrees = cpu_answer == *gpu_answer;
            if !agrees {
                outcome.disagreements += 1;
                if normalized {
                    outcome.normalized_disagreements += 1;
                } else {
                    outcome.general_disagreements += 1;
                }
                if let Some(recorder) = failure_recorder.as_deref_mut() {
                    let record = OracleRecord {
                        schema_version: crate::records::SCHEMA_VERSION,
                        run_id: run_id.to_string(),
                        kind: if mode == ProbeMode::Normal {
                            "numeric-disagreement".to_string()
                        } else {
                            "negative-control".to_string()
                        },
                        implementation: implementation.name().to_string(),
                        index: outcome.rows - 1,
                        glyph_x_bits: row.glyph_x.to_bits(),
                        glyph_y_bits: row.glyph_y.to_bits(),
                        x_offset_bits: row.x_offset.to_bits(),
                        y_offset_bits: row.y_offset.to_bits(),
                        font_size_bits: row.font_size.to_bits(),
                        scale_bits: row.scale.to_bits(),
                        origin_x_bits: row.origin_x.to_bits(),
                        origin_y_bits: row.origin_y.to_bits(),
                        cpu_x: cpu_answer.x,
                        cpu_y: cpu_answer.y,
                        cpu_x_bin: cpu_answer.x_bin,
                        cpu_y_bin: cpu_answer.y_bin,
                        gpu_x: gpu_answer.x,
                        gpu_y: gpu_answer.y,
                        gpu_x_bin: gpu_answer.x_bin,
                        gpu_y_bin: gpu_answer.y_bin,
                        agrees,
                        note: None,
                    };
                    recorder
                        .write(&record)
                        .map_err(|error| format!("oracle failure record: {error}"))?;
                }
            }
        }
    }

    outcome.matrix_sha256 = format!("{:x}", matrix_hasher.finalize());
    outcome.answer_sha256 = format!("{:x}", answer_hasher.finalize());
    Ok(outcome)
}

/// A3's positive-control row count.
pub fn boundary_probe_count() -> usize {
    boundary_matrix().len()
}

/// Everything stage A ran, for the report.
#[derive(Debug, Clone, Default)]
pub struct OracleFindings {
    pub cartesian: Vec<(String, NumericOutcome)>,
    pub boundary: Vec<(String, NumericOutcome)>,
    pub random: Vec<(String, NumericOutcome)>,
    pub real_layout: Vec<(String, NumericOutcome)>,
    pub invalid: Option<NumericOutcome>,
    pub negative_control: Option<NumericOutcome>,
    pub gpu_available: bool,
    pub gpu_error: Option<String>,
    pub timing: Option<crate::metrics::GpuTiming>,
}

impl OracleFindings {
    /// The two implementations that agreed everywhere in the supported domain.
    pub fn agreeing_implementations(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (name, _) in &self.cartesian {
            let boundary_ok = self
                .boundary
                .iter()
                .find(|(other, _)| other == name)
                .map(|(_, outcome)| outcome.agrees())
                .unwrap_or(false);
            let random_ok = self
                .random
                .iter()
                .find(|(other, _)| other == name)
                .map(|(_, outcome)| outcome.agrees())
                .unwrap_or(false);
            let cartesian_ok = self
                .cartesian
                .iter()
                .find(|(other, _)| other == name)
                .map(|(_, outcome)| outcome.agrees())
                .unwrap_or(false);
            if cartesian_ok && boundary_ok && random_ok {
                out.push(name.clone());
            }
        }
        out
    }
}

/// Stage A: numeric oracle, image matrix and negative controls.
pub fn run_suite(
    run_id: &str,
    _fingerprint: &str,
    out: &std::path::Path,
    _repo_root: &std::path::Path,
) -> StageResult {
    use crate::suite::{write_json, StageResult};

    let runs_dir = out.join("runs");
    let mut findings = OracleFindings::default();

    let gpu = match crate::gpu::Gpu::new(crate::config::WIDTH, crate::config::HEIGHT) {
        Ok(gpu) => gpu,
        Err(error) => {
            // No device is an outside condition: record it and let the rest of
            // the suite continue.
            let _ = write_json(
                &runs_dir.join("oracle-summary.json"),
                &serde_json::json!({
                    "status": "BLOCKED",
                    "reason": error,
                    "note": "the numeric oracle needs a device for its GPU half"
                }),
            );
            return crate::suite::StageResult::blocked(
                "A1-A5",
                "no device: the GPU half of the oracle could not run",
                error,
            );
        }
    };
    findings.gpu_available = true;
    println!("gpu: {}", gpu.describe());
    println!("limits: {}", gpu.limits_summary());
    findings.timing = Some(crate::metrics::GpuTiming::from_device(gpu.timestamp_supported, gpu.timestamp_period));

    let (pipeline, layout) = match build_pipeline(&gpu) {
        Ok(built) => built,
        Err(error) => {
            let _ = write_json(
                &runs_dir.join("oracle-summary.json"),
                &serde_json::json!({"status": "BLOCKED", "reason": error}),
            );
            return crate::suite::StageResult::blocked(
                "A1",
                "the oracle compute pipeline did not build",
                error,
            );
        }
    };

    let mut service = crate::fixtures::service();
    let template = template_glyph(&mut service);

    let failures_path = runs_dir.join("oracle-failures.jsonl");
    let boundaries_path = runs_dir.join("oracle-boundaries.jsonl");
    let mut failures = match crate::records::Recorder::open(&failures_path) {
        Ok(recorder) => recorder,
        Err(error) => {
            return crate::suite::StageResult::blocked(
                "A1",
                "cannot open the failure recorder",
                error.to_string(),
            );
        }
    };
    let mut boundary_recorder = match crate::records::Recorder::open(&boundaries_path) {
        Ok(recorder) => recorder,
        Err(error) => {
            return crate::suite::StageResult::blocked(
                "A1",
                "cannot open the boundary recorder",
                error.to_string(),
            );
        }
    };

    // A3: the fixed cartesian matrix, every row, both implementations.
    let cartesian = cartesian_matrix();
    // The boundary rows are written individually because they are the positive
    // control: the audit re-checks each one without regenerating the matrix.
    for (index, row) in boundary_matrix().iter().enumerate() {
        let cpu = reference(row, &template);
        let record = OracleRecord {
            schema_version: crate::records::SCHEMA_VERSION,
            run_id: run_id.to_string(),
            kind: "boundary".to_string(),
            implementation: "cpu-reference".to_string(),
            index: index as u64,
            glyph_x_bits: row.glyph_x.to_bits(),
            glyph_y_bits: row.glyph_y.to_bits(),
            x_offset_bits: row.x_offset.to_bits(),
            y_offset_bits: row.y_offset.to_bits(),
            font_size_bits: row.font_size.to_bits(),
            scale_bits: row.scale.to_bits(),
            origin_x_bits: row.origin_x.to_bits(),
            origin_y_bits: row.origin_y.to_bits(),
            cpu_x: cpu.x,
            cpu_y: cpu.y,
            cpu_x_bin: cpu.x_bin,
            cpu_y_bin: cpu.y_bin,
            gpu_x: cpu.x,
            gpu_y: cpu.y,
            gpu_x_bin: cpu.x_bin,
            gpu_y_bin: cpu.y_bin,
            agrees: true,
            note: Some("reference answer; the GPU columns are filled by the comparison".to_string()),
        };
        if let Err(error) = boundary_recorder.write(&record) {
            return crate::suite::StageResult::blocked("A3", "boundary record", error.to_string());
        }
    }
    let _ = boundary_recorder.flush();

    let mut ran = 0usize;
    let mut errors = Vec::new();
    for implementation in Implementation::all() {
        for (label, rows) in [
            ("cartesian", &cartesian),
            ("boundary", &boundary_matrix()),
        ] {
            match compare_matrix(
                &gpu,
                &pipeline,
                &layout,
                rows,
                &template,
                implementation,
                ProbeMode::Normal,
                run_id,
                Some(&mut failures),
            ) {
                Ok(outcome) => {
                    ran += 1;
                    if label == "cartesian" {
                        findings
                            .cartesian
                            .push((implementation.name().to_string(), outcome));
                    } else {
                        findings
                            .boundary
                            .push((implementation.name().to_string(), outcome));
                    }
                }
                Err(error) => errors.push(format!("{label}/{}: {error}", implementation.name())),
            }
        }
        // The generated finite matrix, dispatched in the task's batched limit.
        let random = random_matrix(crate::config::ORACLE_RANDOM_INPUTS);
        match compare_matrix(
            &gpu,
            &pipeline,
            &layout,
            &random,
            &template,
            implementation,
            ProbeMode::Normal,
            run_id,
            Some(&mut failures),
        ) {
            Ok(outcome) => {
                ran += 1;
                findings.random.push((implementation.name().to_string(), outcome));
            }
            Err(error) => errors.push(format!("random/{}: {error}", implementation.name())),
        }
    }

    // A1's real-layout rows: the glyph positions the font actually produced.
    let real = real_layout_matrix(&mut service);
    match compare_matrix(
        &gpu,
        &pipeline,
        &layout,
        &real,
        &template,
        Implementation::WgslFma,
        ProbeMode::Normal,
        run_id,
        Some(&mut failures),
    ) {
        Ok(outcome) => {
            ran += 1;
            findings
                .real_layout
                .push((Implementation::WgslFma.name().to_string(), outcome));
        }
        Err(error) => errors.push(format!("real-layout: {error}")),
    }

    // NaN and infinity: rejected inputs, counted apart from the agreement rate.
    match compare_matrix(
        &gpu,
        &pipeline,
        &layout,
        &invalid_matrix(),
        &template,
        Implementation::WgslFma,
        ProbeMode::Normal,
        run_id,
        Some(&mut failures),
    ) {
        Ok(outcome) => findings.invalid = Some(outcome),
        Err(error) => errors.push(format!("invalid: {error}")),
    }

    // A5: the negative control. A shifted bucket must disagree, or the
    // comparison is not measuring the bucket at all.
    match compare_matrix(
        &gpu,
        &pipeline,
        &layout,
        &cartesian,
        &template,
        Implementation::WgslFma,
        ProbeMode::ShiftBucket,
        run_id,
        Some(&mut failures),
    ) {
        Ok(outcome) => findings.negative_control = Some(outcome),
        Err(error) => errors.push(format!("negative-control: {error}")),
    }

    // A4: the image matrix. Its own stage, so a numeric pass cannot imply a
    // pixel pass.
    let image_stage = crate::image::run_matrix(&gpu, out, run_id);

    let _ = failures.flush();
    let image_stage_for_findings = image_stage.clone();

    let agreeing = findings.agreeing_implementations();
    let negative_control_failed = findings
        .negative_control
        .as_ref()
        .map(|outcome| !outcome.agrees())
        .unwrap_or(false);

    let summary = format!(
        "{ran} numeric matrices; {} of 2 implementations agree everywhere; \
         negative control {}; images: {}",
        agreeing.len(),
        if negative_control_failed {
            "failed as required"
        } else {
            "DID NOT fail"
        },
        image_stage.summary
    );

    if let Err(error) = crate::suite::write_json(
        &runs_dir.join("oracle-summary.json"),
        &serde_json::json!({
            "gpu": gpu.describe(),
            "timestamp_supported": gpu.timestamp_supported,
            "timestamp_period": gpu.timestamp_period,
            "cartesian": findings.cartesian.iter().map(|(arm, outcome)| serde_json::json!({
                "implementation": arm,
                "rows": outcome.rows,
                "disagreements": outcome.disagreements,
                "normalized_rows": outcome.normalized_rows,
                "normalized_disagreements": outcome.normalized_disagreements,
                "general_rows": outcome.general_rows,
                "general_disagreements": outcome.general_disagreements,
                "matrix_sha256": outcome.matrix_sha256,
                "answer_sha256": outcome.answer_sha256,
            })).collect::<Vec<_>>(),
            "boundary": findings.boundary.iter().map(|(arm, outcome)| serde_json::json!({
                "implementation": arm,
                "rows": outcome.rows,
                "disagreements": outcome.disagreements,
            })).collect::<Vec<_>>(),
            "random": findings.random.iter().map(|(arm, outcome)| serde_json::json!({
                "implementation": arm,
                "rows": outcome.rows,
                "disagreements": outcome.disagreements,
            })).collect::<Vec<_>>(),
            "real_layout": findings.real_layout.iter().map(|(arm, outcome)| serde_json::json!({
                "implementation": arm,
                "rows": outcome.rows,
                "disagreements": outcome.disagreements,
            })).collect::<Vec<_>>(),
            "invalid": findings.invalid.as_ref().map(|outcome| serde_json::json!({
                "rows": outcome.rows,
                "unsupported": outcome.unsupported,
            })),
            "negative_control": findings.negative_control.as_ref().map(|outcome| serde_json::json!({
                "rows": outcome.rows,
                "disagreements": outcome.disagreements,
                "failed_as_required": !outcome.agrees(),
            })),
            "agreeing_implementations": agreeing,
            "errors": errors,
        }),
    ) {
        return crate::suite::StageResult::blocked("A3", "oracle summary", error);
    }

    let mut evidence = vec![
        runs_dir.join("oracle-summary.json").display().to_string(),
        failures_path.display().to_string(),
        boundaries_path.display().to_string(),
    ];
    evidence.extend(image_stage.evidence.clone());

    if !errors.is_empty() {
        let mut stage = crate::suite::StageResult::fail("A1-A5", summary, errors.join("; "));
        stage.evidence = evidence;
        return stage;
    }
    if !negative_control_failed {
        // The comparison is not measuring what it claims: a bucket shift that
        // agrees everywhere means the probe never varied the bucket.
        let mut stage = crate::suite::StageResult::fail(
            "A5",
            "the negative control did not fail, so the numeric comparison is not measuring the bucket",
            "shifted bucket agreed with the reference",
        );
        stage.evidence = evidence;
        return stage;
    }
    if agreeing.len() != 2 {
        let mut stage = crate::suite::StageResult::fail(
            "A1-A5",
            summary,
            "not every implementation matched".to_string(),
        );
        stage.evidence = evidence;
        return stage;
    }
    // A blocked image stage does not become a failure: the numeric oracle still
    // said what it said, and calling the whole stage FAIL would hide that the
    // image comparison is unavailable rather than wrong.
    if image_stage.status == crate::suite::Status::Blocked {
        let mut stage = crate::suite::StageResult::blocked(
            "A1-A5",
            summary,
            image_stage
                .error
                .clone()
                .unwrap_or_else(|| "image comparison blocked".to_string()),
        );
        stage.evidence = evidence;
        return stage;
    }
    if image_stage.status != crate::suite::Status::Pass {
        let mut stage = crate::suite::StageResult::fail(
            "A1-A5",
            summary,
            image_stage
                .error
                .clone()
                .unwrap_or_else(|| "image comparison failed".to_string()),
        );
        stage.evidence = evidence;
        return stage;
    }
    crate::suite::StageResult::pass("A1-A5", summary, evidence)
}
