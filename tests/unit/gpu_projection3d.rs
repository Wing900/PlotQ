//! Explicit GPU readback contract for the resident 3D projection stage.

use std::{sync::mpsc, time::Duration};

use matplotlib_gx_core::{
    render::projection3d::{EDGE_BYTES, ProjectionError, ProjectionPipeline, ResidentSegments},
    solve::camera3d::{Camera3d, Camera3dRequest, Projection3d, solve_camera3d},
};

fn expected(camera: &Camera3d, pair: &[[f64; 3]], guard: f64) -> (u32, [f64; 4]) {
    let (Some(mut a), Some(mut b)) = (
        camera.project_homogeneous(pair[0]),
        camera.project_homogeneous(pair[1]),
    ) else {
        return (0, [0.; 4]);
    };
    let keep_a = a[3] >= guard;
    let keep_b = b[3] >= guard;
    if !keep_a && !keep_b {
        return (0, [0.; 4]);
    }
    if keep_a != keep_b {
        let t = (guard - a[3]) / (b[3] - a[3]);
        let hit = [
            a[0] + t * (b[0] - a[0]),
            a[1] + t * (b[1] - a[1]),
            0.,
            guard,
        ];
        if keep_a {
            b = hit;
        } else {
            a = hit;
        }
    }
    (
        1 | (u32::from(keep_a) << 1) | (u32::from(keep_b) << 2),
        [a[0] / a[3], a[1] / a[3], b[0] / b[3], b[1] / b[3]],
    )
}

#[test]
#[ignore = "explicit hardware DX12 execution and diagnostic readback"]
fn anchored_rotation_and_homogeneous_clipping_on_dx12() {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::DX12;
    let instance = wgpu::Instance::new(descriptor);
    let adapter = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::DX12))
        .into_iter()
        .find(|a| {
            matches!(
                a.get_info().device_type,
                wgpu::DeviceType::DiscreteGpu | wgpu::DeviceType::IntegratedGpu
            )
        })
        .expect("hardware DX12 adapter required");
    eprintln!("projection adapter: {:?}", adapter.get_info());
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).unwrap();
    let pipeline = ProjectionPipeline::new(&device).unwrap();
    let offset = 1e12;
    let points = [
        [0., 1., 1.],
        [30., 1.5, 1.],
        [31., 1.5, 1.],
        [0., 1., 1.],
        [f64::NAN, 0., 0.],
        [0., 0.5, 1.],
        [1., 1.25, 1.],
        [1., 1.25, 1.],
    ]
    .map(|p| p.map(|x| x + offset));
    let resident = ResidentSegments::new(&device, &pipeline, &points).unwrap();
    let size = (points.len() as u64 - 1) * EDGE_BYTES;
    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("test-only projection readback"),
        size,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut snapshots = Vec::new();
    for azim_deg in [0., 180., 0.] {
        let camera = solve_camera3d(Camera3dRequest {
            limits: [[offset - 1., offset + 2.]; 3],
            box_aspect: [1.; 3],
            zoom: 1.,
            elev_deg: 0.,
            azim_deg,
            roll_deg: 0.,
            distance: 10.,
            projection: Projection3d::Perspective { focal_length: 1. },
        })
        .unwrap();
        assert_eq!(
            resident.write_camera(&queue, &camera, f32::NAN),
            Err(ProjectionError::InvalidGuard)
        );
        resident.write_camera(&queue, &camera, 1.).unwrap();
        let mut encoder = device.create_command_encoder(&Default::default());
        resident.encode(&pipeline, &mut encoder);
        encoder.copy_buffer_to_buffer(resident.output(), 0, &staging, 0, size);
        let submission = queue.submit([encoder.finish()]);
        let (tx, rx) = mpsc::channel();
        staging.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submission),
                timeout: Some(Duration::from_secs(10)),
            })
            .unwrap();
        rx.recv_timeout(Duration::from_secs(10)).unwrap().unwrap();
        let bytes = staging.slice(..).get_mapped_range().unwrap().to_vec();
        staging.unmap();
        for (i, (raw, pair)) in bytes
            .chunks_exact(EDGE_BYTES as usize)
            .zip(points.windows(2))
            .enumerate()
        {
            let (flags, coords) = expected(&camera, pair, 1.);
            assert_eq!(
                u32::from_le_bytes(raw[16..20].try_into().unwrap()),
                flags,
                "edge {i}"
            );
            for (raw, oracle) in raw[..16].chunks_exact(4).zip(coords) {
                let gpu = f64::from(f32::from_le_bytes(raw.try_into().unwrap()));
                assert!(
                    (gpu - oracle).abs() <= 3e-6 * oracle.abs().max(1.),
                    "edge {i}: {gpu} != {oracle}"
                );
            }
        }
        snapshots.push(bytes);
    }
    assert_ne!(snapshots[0], snapshots[1]);
    assert_eq!(snapshots[0], snapshots[2]);
    let flags = |i: usize| snapshots[0][i * EDGE_BYTES as usize + 16];
    assert_eq!(
        [flags(0), flags(1), flags(2), flags(3), flags(4), flags(5)],
        [3, 0, 5, 0, 0, 7]
    );
}

#[test]
#[ignore = "explicit hardware DX12 execution and pixel readback"]
fn projected_stroke_keeps_join_and_does_not_bridge_breaks() {
    use matplotlib_gx_core::render::primitives::stroke::{
        LineAppearance, LineTargetInfo,
        projected3d::{ProjectedStroke3d, Stroke3dPipeline, Stroke3dStyle},
    };
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = wgpu::Backends::DX12;
    let instance = wgpu::Instance::new(desc);
    let adapter = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::DX12))
        .into_iter()
        .find(|a| {
            matches!(
                a.get_info().device_type,
                wgpu::DeviceType::DiscreteGpu | wgpu::DeviceType::IntegratedGpu
            )
        })
        .expect("hardware DX12 adapter required");
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    let camera = solve_camera3d(Camera3dRequest {
        limits: [[-1., 1.]; 3],
        box_aspect: [1.; 3],
        zoom: 1.,
        elev_deg: 0.,
        azim_deg: 0.,
        roll_deg: 0.,
        distance: 10.,
        projection: Projection3d::Perspective { focal_length: 1. },
    })
    .unwrap();
    let p = |y, z| [0., y, z];
    let gap = [f64::NAN, 0., 0.];
    let corner = p(0., -0.5);
    let cross_start = p(-1., 1.2);
    let cross_behind = [30., -0.3, 0.5];
    const GUARD: f32 = 5.;
    // Put the corner across both a 128-edge block and a block-prefix chunk boundary and leave a long tail
    // of invisible slots. Padding must produce no pixels.
    for padding in [127, 128 * 128 - 1] {
        let mut points = vec![gap; padding];
        points.extend([
            p(-0.9, -0.5),
            corner,
            p(0., 0.6),
            gap,
            p(0.85, 0.6),
            p(0.85, -0.5),
            gap,
            cross_start,
            cross_behind,
        ]);
        points.resize(padding + 256, gap);
        let project = ProjectionPipeline::new(&device).unwrap();
        let source = ResidentSegments::new(&device, &project, &points).unwrap();
        const SIDE: u32 = 128;
        const ROW: u32 = SIDE * 4;
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let stroke = Stroke3dPipeline::new(&device, format, 1).unwrap();
        let draw = ProjectedStroke3d::new(
            &device,
            &stroke,
            &source,
            LineTargetInfo {
                width: SIDE,
                height: SIDE,
                sample_count: 1,
            },
            Stroke3dStyle {
                width_px: 8.,
                rgb_srgb: [1.; 3],
                appearance: LineAppearance::default(),
                projected_bounds: [[-0.125, 0.125]; 2],
            },
        )
        .unwrap();
        let extent = wgpu::Extent3d {
            width: SIDE,
            height: SIDE,
            depth_or_array_layers: 1,
        };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("3D stroke pixel contract"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let copy = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(ROW * SIDE),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let frame = |guard| {
            source.write_camera(&queue, &camera, guard).unwrap();
            let mut encoder = device.create_command_encoder(&Default::default());
            source.encode(&project, &mut encoder);
            draw.encode_compaction(&mut encoder);
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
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
                draw.draw(&mut pass);
            }
            encoder.copy_texture_to_buffer(
                texture.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &copy,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(ROW),
                        rows_per_image: Some(SIDE),
                    },
                },
                extent,
            );
            let submission = queue.submit([encoder.finish()]);
            let (tx, rx) = mpsc::channel();
            copy.slice(..).map_async(wgpu::MapMode::Read, move |r| {
                let _ = tx.send(r);
            });
            device
                .poll(wgpu::PollType::Wait {
                    submission_index: Some(submission),
                    timeout: Some(Duration::from_secs(10)),
                })
                .unwrap();
            rx.recv_timeout(Duration::from_secs(10)).unwrap().unwrap();
            let bytes = copy.slice(..).get_mapped_range().unwrap().to_vec();
            copy.unmap();
            bytes
        };
        let bytes = frame(GUARD);
        let screen = |x: f64, y: f64| [(x + 0.125) * 512., (0.125 - y) * 512.];
        let to_screen = |p| {
            let c = camera.project_homogeneous(p).unwrap();
            screen(c[0] / c[3], c[1] / c[3])
        };
        let pixel = |[x, y]: [f64; 2]| {
            assert!((0.0..128.0).contains(&x) && (0.0..128.0).contains(&y));
            bytes[y as usize * ROW as usize + x as usize * 4]
        };
        let [x, y] = to_screen(corner);
        assert_eq!(pixel([x - 10., y]), 255, "horizontal segment");
        assert_eq!(pixel([x, y - 10.]), 255, "vertical segment");
        assert_eq!(
            pixel([x + 2., y + 2.]),
            255,
            "outer miter across compaction chunk boundary"
        );
        assert_eq!(
            pixel([x + 12., to_screen(p(0., 0.6))[1]]),
            0,
            "no bridge across NaN"
        );
        let (flags, [ax, ay, bx, by]) =
            expected(&camera, &[cross_start, cross_behind], f64::from(GUARD));
        assert_eq!(flags, 3);
        assert_eq!(
            pixel(screen((ax + bx) * 0.5, (ay + by) * 0.5)),
            255,
            "visible clipped segment"
        );
        assert_eq!(
            pixel(screen(bx + (bx - ax) * 0.25, by + (by - ay) * 0.25)),
            0,
            "no extension past cut"
        );
        assert!(
            frame(100.0)
                .chunks_exact(4)
                .all(|pixel| pixel == [0, 0, 0, 255]),
            "all-hidden replay must clear stale indirect count"
        );
    }
}

#[test]
#[ignore = "explicit hardware DX12 execution and offscreen readback"]
fn offscreen_line3d_lifecycle_and_resolve() {
    use matplotlib_gx_core::render::{
        Antialiasing, OffscreenRenderer, RendererConfig,
        primitives::stroke::{LineAppearance, projected3d::Stroke3dStyle},
    };
    let style = || Stroke3dStyle {
        width_px: 8.,
        rgb_srgb: [1., 0., 0.],
        appearance: LineAppearance::default(),
        projected_bounds: [[-0.1, 0.1]; 2],
    };
    let request = Camera3dRequest {
        limits: [[-1., 1.]; 3],
        box_aspect: [1.; 3],
        zoom: 1.,
        elev_deg: 0.,
        azim_deg: 0.,
        roll_deg: 0.,
        distance: 10.,
        projection: Projection3d::Perspective { focal_length: 1. },
    };
    let points = [[0., -0.8, 0.], [0., 0.8, 0.]];
    for antialiasing in [Antialiasing::None, Antialiasing::Msaa4] {
        let mut renderer = OffscreenRenderer::new(RendererConfig {
            antialiasing,
            ..RendererConfig::new(128, 128, [0, 0, 0, 255])
        })
        .unwrap();
        assert!(renderer.draw_line3d(request, 1.).is_err());
        renderer.set_line3d(&points, style()).unwrap();
        let first = renderer.draw_line3d(request, 1.).unwrap();
        assert_eq!(
            (first.geometry_upload_bytes, first.camera_upload_bytes),
            (0, 80)
        );
        renderer
            .wait_for_last_draw(Duration::from_secs(10))
            .unwrap();
        let a = renderer.readback().unwrap().rgba;
        let center = (64 * 128 + 64) * 4;
        assert_eq!(&a[center..center + 4], &[255, 0, 0, 255]);
        assert!(
            renderer
                .set_line3d(
                    &points,
                    Stroke3dStyle {
                        width_px: -1.,
                        ..style()
                    }
                )
                .is_err()
        );
        assert!(renderer.draw_line3d(request, f32::NAN).is_err());
        assert_eq!(renderer.readback().unwrap().rgba, a);
        let b = renderer
            .draw_line3d(
                Camera3dRequest {
                    azim_deg: 50.,
                    ..request
                },
                1.,
            )
            .unwrap();
        assert_eq!(first, b);
        assert_ne!(renderer.readback().unwrap().rgba, a);
        assert_eq!(renderer.draw_line3d(request, 1.).unwrap(), first);
        assert_eq!(renderer.readback().unwrap().rgba, a);
        assert!(renderer.remove_line3d());
        assert!(!renderer.remove_line3d());
        assert!(renderer.draw_line3d(request, 1.).is_err());
        renderer
            .set_line3d(
                &points,
                Stroke3dStyle {
                    rgb_srgb: [0., 1., 0.],
                    ..style()
                },
            )
            .unwrap();
        renderer.draw_line3d(request, 1.).unwrap();
        let c = renderer.readback().unwrap().rgba;
        assert_eq!(&c[center..center + 4], &[0, 255, 0, 255]);
    }
}
