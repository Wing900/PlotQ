//! Explicit hardware gate for Figure-compatible marker targets, not Figure integration.
use super::{create_bind_group_layout, create_pipeline_for_target};
use crate::render::primitives::marker::{CollectionUniform, InstanceDescriptor, MarkerColor};
use crate::render::{Antialiasing, OffscreenRenderer, RendererConfig, TARGET_FORMAT};
use wgpu::util::DeviceExt;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn storage(device: &wgpu::Device, bytes: &[u8]) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("marker target test storage"),
        contents: bytes,
        usage: wgpu::BufferUsages::STORAGE,
    })
}

fn render(aa: Antialiasing) -> Result<()> {
    let mut gpu = OffscreenRenderer::new(RendererConfig {
        antialiasing: aa,
        ..RendererConfig::new(64, 64, [255; 4])
    })?;
    eprintln!("marker target hardware: {:?}", gpu.info());
    let layout = create_bind_group_layout(&gpu.device);
    let pipeline = create_pipeline_for_target(
        &gpu.device,
        &layout,
        TARGET_FORMAT,
        None,
        gpu.info().sample_count,
    )?;
    // Depth is deliberately different: the later draw must win regardless.
    let mut uniform_bytes = Vec::new();
    for depth in [0.1, 0.9] {
        uniform_bytes.extend_from_slice(
            &CollectionUniform {
                display_anchor: [32.0, 32.0],
                scale: [1.0; 2],
                viewport: [64.0; 2],
                depth,
                aa_px: 1.0,
                half_extent_px: 17.0,
                ..Default::default()
            }
            .to_bytes(),
        );
    }
    let uniforms = storage(&gpu.device, &uniform_bytes);
    let points = storage(&gpu.device, &[0; 8]);
    for (color, expected) in [
        (MarkerColor::new(128, 128, 128, 255), 128_u8),
        (MarkerColor::new(128, 128, 128, 128), 205_u8),
    ] {
        let mut descriptors = Vec::new();
        // Red first, midgray second: opaque gray proves target transfer once;
        // half-alpha gray over red proves linear-light premultiplied blending.
        for (index, face) in [MarkerColor::new(255, 0, 0, 255), color]
            .into_iter()
            .enumerate()
        {
            descriptors.extend_from_slice(
                &InstanceDescriptor {
                    point_count: 1,
                    uniform_index: index as u32,
                    shape: 1,
                    flags: 1,
                    size_px: 24.0,
                    fill: face.linear(),
                    ..Default::default()
                }
                .to_bytes(),
            );
        }
        let instances = storage(&gpu.device, &descriptors);
        let bindings = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("marker target test bindings"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: instances.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: uniforms.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: points.as_entire_binding(),
                },
            ],
        });
        // First gray alone over white, then ordered red/gray, then reverse.
        for order in [&[1_u32][..], &[0, 1][..], &[1, 0][..]] {
            let scope = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            {
                let (view, resolve_target) = match gpu.multisampled.as_ref() {
                    Some(view) => (view, Some(&gpu.resolved_view)),
                    None => (&gpu.resolved_view, None),
                };
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("depthless marker target test"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view,
                        resolve_target,
                        depth_slice: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_pipeline(&pipeline);
                pass.set_bind_group(0, &bindings, &[]);
                for index in order {
                    pass.draw(index * 4..index * 4 + 4, 0..1);
                }
            }
            gpu.last_draw_submission = Some(gpu.queue.submit([encoder.finish()]));
            if let Some(error) = pollster::block_on(scope.pop()) {
                return Err(error.into());
            }
            let image = gpu.readback()?.rgba;
            let offset = (32 * 64 + 32) * 4;
            let p = &image[offset..offset + 4];
            let expected_rgb = match order {
                [1] => [expected; 3],
                [0, 1] if color.a == 255 => [128; 3],
                [0, 1] => [205, 93, 93],
                _ => [255, 0, 0],
            };
            for (actual, wanted) in p[..3].iter().zip(expected_rgb) {
                assert!(
                    actual.abs_diff(wanted) <= 2,
                    "{order:?}: pixel {p:?}, expected {expected_rgb:?}"
                );
            }
            assert_eq!(p[3], 255);
            assert_eq!(&image[..4], &[255; 4], "outside marker stays clear");
        }
    }
    Ok(())
}

#[test]
#[ignore = "explicit GPU depthless marker target acceptance"]
fn depthless_marker_target_sample1() -> Result<()> {
    render(Antialiasing::None)
}

#[test]
#[ignore = "explicit GPU depthless marker target acceptance"]
fn depthless_marker_target_sample4() -> Result<()> {
    render(Antialiasing::Msaa4)
}
