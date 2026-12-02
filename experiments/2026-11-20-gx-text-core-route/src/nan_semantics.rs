//! Measure what the device actually computes for the product's clip predicate
//! when the clip bounds are NaN.
//!
//! The Rust side says `finite < NaN` is false, so `outside` must be false and the
//! fragment must draw. A6 reported the opposite, which means either the reading
//! was wrong or the device computes something else. This writes the comparison
//! results from the shader into a storage buffer over a small matrix of operands
//! and reads the bits back, so neither side is assumed.

use crate::gpu::Gpu;

/// One measured case.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Case {
    /// Human label for the operand pair.
    pub label: &'static str,
    /// Left operand bits.
    pub left_bits: String,
    /// Right operand bits.
    pub right_bits: String,
    /// `left < right` as the device computed it.
    pub device_lt: bool,
    /// `left >= right` as the device computed it.
    pub device_ge: bool,
    /// `left < right` as Rust computes it.
    pub rust_lt: bool,
    /// `left >= right` as Rust computes it.
    pub rust_ge: bool,
}

const SHADER: &str = r#"
struct Case {
    left: f32,
    right: f32,
    lt: u32,
    ge: u32,
};

@group(0) @binding(0) var<storage, read> cases: array<Case>;
@group(0) @binding(1) var<storage, read_write> out: array<u32>;

@compute @workgroup_size(1)
fn cs_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if (i >= arrayLength(&cases)) {
        return;
    }
    let c = cases[i];
    // The exact two comparisons the product predicate uses.
    let lt = c.left < c.right;
    let ge = c.left >= c.right;
    out[i * 2u] = select(0u, 1u, lt);
    out[i * 2u + 1u] = select(0u, 1u, ge);
}
"#;

/// Run the operand matrix and return device versus Rust answers.
pub fn run(out_path: &std::path::Path) -> Result<Vec<Case>, String> {
    let gpu = Gpu::new(16, 16)?;

    let finite = 100.0f32;
    let nan = f32::from_bits(0xffc0_0000);
    let neg_inf = f32::NEG_INFINITY;
    let pos_inf = f32::INFINITY;

    let operands: Vec<(&'static str, f32, f32)> = vec![
        ("finite < NaN", finite, nan),
        ("finite >= NaN", finite, nan),
        ("finite < +inf", finite, pos_inf),
        ("finite >= +inf", finite, pos_inf),
        ("finite < -inf", finite, neg_inf),
        ("finite >= -inf", finite, neg_inf),
        ("NaN < finite", nan, finite),
        ("NaN >= finite", nan, finite),
    ];

    // Pack the inputs at the shader struct's own stride. `Case` in WGSL is
    // `f32, f32, u32, u32`, which the layout rules round to 16 bytes; writing 8
    // bytes per case made every read past the first land on the wrong case. The
    // first run of this probe returned `100 < +inf == false`, which is impossible
    // and was the tell.
    const INPUT_STRIDE: usize = 16;
    let mut input_bytes = Vec::with_capacity(operands.len() * INPUT_STRIDE);
    for (_, left, right) in &operands {
        input_bytes.extend_from_slice(&left.to_bits().to_le_bytes());
        input_bytes.extend_from_slice(&right.to_bits().to_le_bytes());
        input_bytes.extend_from_slice(&0u32.to_le_bytes());
        input_bytes.extend_from_slice(&0u32.to_le_bytes());
    }

    let input = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("nan operands"),
        size: input_bytes.len() as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    gpu.queue.write_buffer(&input, 0, &input_bytes);

    let out_bytes = (operands.len() * 2 * 4) as u64;
    let output = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("nan results"),
        size: out_bytes,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let staging = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("nan readback"),
        size: out_bytes,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let module = gpu
        .device
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("nan comparison probe"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
    let layout = gpu
        .device
        .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("nan probe layout"),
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
            ],
        });
    let pipeline_layout = gpu
        .device
        .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("nan probe pipeline layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
    let pipeline = gpu
        .device
        .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("nan probe pipeline"),
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: Some("cs_main"),
            compilation_options: Default::default(),
            cache: None,
        });
    let bind_group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("nan probe bind group"),
        layout: &layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: input.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: output.as_entire_binding(),
            },
        ],
    });

    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("nan probe encoder"),
        });
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("nan probe pass"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bind_group, &[]);
        pass.dispatch_workgroups(operands.len() as u32, 1, 1);
    }
    encoder.copy_buffer_to_buffer(&output, 0, &staging, 0, out_bytes);
    gpu.queue.submit(Some(encoder.finish()));

    staging.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    gpu.device
        .poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: Some(std::time::Duration::from_secs(10)),
        })
        .map_err(|error| format!("poll: {error}"))?;
    let mapped = staging
        .slice(..)
        .get_mapped_range()
        .map_err(|error| format!("map readback: {error}"))?;
    let mut device: Vec<(bool, bool)> = Vec::new();
    for index in 0..operands.len() {
        let lt = u32::from_le_bytes([
            mapped[index * 8],
            mapped[index * 8 + 1],
            mapped[index * 8 + 2],
            mapped[index * 8 + 3],
        ]) == 1;
        let ge = u32::from_le_bytes([
            mapped[index * 8 + 4],
            mapped[index * 8 + 5],
            mapped[index * 8 + 6],
            mapped[index * 8 + 7],
        ]) == 1;
        device.push((lt, ge));
    }
    drop(mapped);
    staging.unmap();

    let cases: Vec<Case> = operands
        .iter()
        .zip(device.iter())
        .map(|((label, left, right), (device_lt, device_ge))| Case {
            label,
            left_bits: format!("0x{:08x}", left.to_bits()),
            right_bits: format!("0x{:08x}", right.to_bits()),
            device_lt: *device_lt,
            device_ge: *device_ge,
            rust_lt: left < right,
            rust_ge: left >= right,
        })
        .collect();

    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| format!("create dir: {error}"))?;
    }
    std::fs::write(
        out_path,
        serde_json::to_string_pretty(&cases).map_err(|error| format!("serialize: {error}"))?,
    )
    .map_err(|error| format!("write {}: {error}", out_path.display()))?;
    Ok(cases)
}
