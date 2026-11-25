//! DX12 diagnostic baseline for CPU depth ordering and GPU circle drawing.
use std::time::{Duration, Instant};

use matplotlib_gx_core::solve::{
    camera3d::{Camera3dRequest, Projection3d, solve_camera3d},
    scatter3d::DepthOrder,
};
use wgpu::util::DeviceExt;

fn main() {
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = wgpu::Backends::DX12;
    let instance = wgpu::Instance::new(desc);
    let adapter = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::DX12))
        .into_iter()
        .find(|adapter| {
            matches!(
                adapter.get_info().device_type,
                wgpu::DeviceType::IntegratedGpu | wgpu::DeviceType::DiscreteGpu
            )
        })
        .expect("hardware DX12");
    println!("{:?}", adapter.get_info());
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: None,
        source: wgpu::ShaderSource::Wgsl(
            concat!(
                include_str!("scatter3d_probe/points.wgsl"),
                include_str!("../src/render/primitives/marker/circle.wgsl")
            )
            .into(),
        ),
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: None,
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    });
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: 512,
            height: 512,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    let read = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: 256,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let camera = |azim_deg, elev_deg| {
        solve_camera3d(Camera3dRequest {
            limits: [[-1., 1.]; 3],
            box_aspect: [4., 4., 3.],
            zoom: 1.,
            elev_deg,
            azim_deg,
            roll_deg: 0.,
            distance: 10.,
            projection: Projection3d::Orthographic,
        })
        .unwrap()
    };
    println!("points,mode,p50_ms,p95_ms,depth_sort_p50_ms,index_bytes_per_frame");
    for n in [2, 10_000, 100_000] {
        let mut seed = 0x51a7_cafe_1357_2468_u64;
        let mut sample = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            ((seed >> 11) as f64 / (1_u64 << 53) as f64) * 1.8 - 0.9
        };
        let points: Vec<[f64; 3]> = if n == 2 {
            vec![[-0.5, 0., 0.], [0.5, 0., 0.]]
        } else {
            (0..n)
                .map(|i| {
                    [
                        1.8 * (f64::from(i) + (sample() + 0.9) / 1.8) / f64::from(n) - 0.9,
                        sample(),
                        sample(),
                    ]
                })
                .collect()
        };
        let data: Vec<u8> = points
            .iter()
            .enumerate()
            .flat_map(|(i, p)| {
                let color = if i % 2 == 0 {
                    [1., 0., 0., 1.]
                } else {
                    [0., 1., 0., 1.]
                };
                [
                    p[0] as f32,
                    p[1] as f32,
                    p[2] as f32,
                    1.,
                    color[0],
                    color[1],
                    color[2],
                    if n == 2 { 0.5 } else { color[3] },
                ]
                .into_iter()
                .flat_map(f32::to_le_bytes)
            })
            .collect();
        let source = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: &data,
            usage: wgpu::BufferUsages::STORAGE,
        });
        let make = |size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let ids = make(u64::from(n) * 4, wgpu::BufferUsages::STORAGE);
        let uniform = make(64, wgpu::BufferUsages::UNIFORM);
        let entries = [&uniform, &source, &ids]
            .into_iter()
            .enumerate()
            .map(|(i, b)| wgpu::BindGroupEntry {
                binding: i as u32,
                resource: b.as_entire_binding(),
            })
            .collect::<Vec<_>>();
        let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        let mut order = DepthOrder::new(points).unwrap();
        let mut encoded = Vec::with_capacity(n as usize * 4);
        let mut frame = |angle: f64, pixel: bool, official: Option<&[u32]>| {
            let cam = camera(angle, if pixel { 0. } else { 30. });
            let start = Instant::now();
            let changed = order.update(&cam).unwrap();
            let depth_time = start.elapsed();
            if changed || official.is_some() || pixel {
                encoded.clear();
                encoded.extend(
                    official
                        .unwrap_or(order.indices())
                        .iter()
                        .flat_map(|id| id.to_le_bytes()),
                );
                queue.write_buffer(&ids, 0, &encoded);
            }
            let matrix = cam.data_to_clip_matrix();
            let bytes: [u8; 64] = std::array::from_fn(|i| {
                ((matrix[(i / 4) % 4][i / 16]) as f32).to_le_bytes()[i % 4]
            });
            queue.write_buffer(&uniform, 0, &bytes);
            let mut enc = device.create_command_encoder(&Default::default());
            {
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                });
                pass.set_pipeline(&pipeline);
                pass.set_bind_group(0, &bindings, &[]);
                pass.draw(0..4, 0..n);
            }
            if pixel {
                enc.copy_texture_to_buffer(
                    wgpu::TexelCopyTextureInfo {
                        texture: &texture,
                        mip_level: 0,
                        origin: wgpu::Origin3d {
                            x: 256,
                            y: 256,
                            z: 0,
                        },
                        aspect: wgpu::TextureAspect::All,
                    },
                    wgpu::TexelCopyBufferInfo {
                        buffer: &read,
                        layout: Default::default(),
                    },
                    wgpu::Extent3d {
                        width: 1,
                        height: 1,
                        depth_or_array_layers: 1,
                    },
                );
            }
            let submission = queue.submit([enc.finish()]);
            device
                .poll(wgpu::PollType::Wait {
                    submission_index: Some(submission),
                    timeout: Some(Duration::from_secs(10)),
                })
                .unwrap();
            (changed, depth_time.as_secs_f64() * 1000.)
        };
        if n == 2 {
            for row in include_str!("../../../tests/fixtures/c09-sort3d/overlap.csv").lines() {
                let [angle, a, b, r, g, blue, alpha]: [u32; 7] = row
                    .split(',')
                    .map(|s| s.parse().unwrap())
                    .collect::<Vec<_>>()
                    .try_into()
                    .unwrap();
                let ids = [a, b];
                let expected = [r, g, blue, alpha];
                let mut observations = Vec::new();
                for order in [Some(ids.as_slice()), None] {
                    frame(f64::from(angle), true, order);
                    let (tx, rx) = std::sync::mpsc::channel();
                    read.slice(..)
                        .map_async(wgpu::MapMode::Read, move |r| tx.send(r).unwrap());
                    device
                        .poll(wgpu::PollType::Wait {
                            submission_index: None,
                            timeout: Some(Duration::from_secs(10)),
                        })
                        .unwrap();
                    rx.recv().unwrap().unwrap();
                    let pixel: [u8; 4] = read.slice(..).get_mapped_range().unwrap()[..4]
                        .try_into()
                        .unwrap();
                    read.unmap();
                    for (actual, expected) in pixel.into_iter().zip(expected) {
                        assert!(
                            u32::from(actual).abs_diff(expected) <= 1,
                            "azimuth={angle}: {pixel:?} vs {expected:?}"
                        );
                    }
                    observations.push(pixel);
                }
                assert_eq!(observations[0], observations[1]);
                println!(
                    "overlap azimuth={angle}: Agg={expected:?} GX={:?}",
                    observations[0]
                );
            }
            println!("overlapping-color reversal: passed");
            continue;
        }
        for rotate in [false, true] {
            let mut total = Vec::new();
            let mut cpu = Vec::new();
            for i in 0..144 {
                let start = Instant::now();
                let (changed, ms) = frame(if rotate { i as f64 * 2.5 } else { 0. }, false, None);
                if i >= 24 {
                    assert_eq!(changed, rotate);
                    total.push(start.elapsed().as_secs_f64() * 1000.);
                    cpu.push(ms);
                }
            }
            total.sort_unstable_by(f64::total_cmp);
            cpu.sort_unstable_by(f64::total_cmp);
            println!(
                "{n},{},{:.3},{:.3},{:.3},{}",
                if rotate { "rotate" } else { "static" },
                total[59],
                total[113],
                cpu[59],
                if rotate { n * 4 } else { 0 }
            );
        }
    }
}
