//! Explicit hardware attachment/color gate; no Figure integration claim.
use super::Pipeline;
use crate::render::{Antialiasing, OffscreenRenderer, RendererConfig, TARGET_FORMAT};
use wgpu::util::DeviceExt;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn buffer(device: &wgpu::Device, bytes: &[u8], usage: wgpu::BufferUsages) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("fill target fixture"),
        contents: bytes,
        usage,
    })
}
fn render(aa: Antialiasing) -> Result<()> {
    let mut gpu = OffscreenRenderer::new(RendererConfig {
        antialiasing: aa,
        ..RendererConfig::new(64, 64, [255; 4])
    })?;
    eprintln!("fill target hardware: {:?}", gpu.info());
    let pipeline =
        Pipeline::new_for_target(&gpu.device, TARGET_FORMAT, None, gpu.info().sample_count)?;
    let mut vertices = Vec::new();
    for slot in 0_u32..2 {
        for [x, y] in [
            [16_f32, 16.],
            [48., 16.],
            [48., 48.],
            [16., 16.],
            [48., 48.],
            [16., 48.],
        ] {
            vertices.extend_from_slice(&x.to_le_bytes());
            vertices.extend_from_slice(&y.to_le_bytes());
            vertices.extend_from_slice(&slot.to_le_bytes());
            vertices.extend_from_slice(&0_u32.to_le_bytes());
        }
    }
    let vertices = buffer(&gpu.device, &vertices, wgpu::BufferUsages::VERTEX);
    let viewport: Vec<_> = [64_f32, 64., 0., 0.]
        .into_iter()
        .flat_map(f32::to_le_bytes)
        .collect();
    let viewport = buffer(&gpu.device, &viewport, wgpu::BufferUsages::UNIFORM);
    for (color, white, red) in [
        (
            [128. / 255., 128. / 255., 128. / 255., 1.],
            [128; 3],
            [128; 3],
        ),
        (
            [128. / 255., 128. / 255., 128. / 255., 128. / 255.],
            [205; 3],
            [205, 93, 93],
        ),
        ([1., 0., 1., 0.], [255; 3], [255, 0, 0]),
    ] {
        let mut descriptors = Vec::new();
        for (color, depth) in [([1_f32, 0., 0., 1.], 0.1_f32), (color, 0.9)] {
            for v in [0., 0., 1., 1.]
                .into_iter()
                .chain(color)
                .chain([depth, 0., 0., 0.])
            {
                descriptors.extend_from_slice(&v.to_le_bytes());
            }
        }
        let descriptors = buffer(&gpu.device, &descriptors, wgpu::BufferUsages::STORAGE);
        let binding = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("fill target bindings"),
            layout: &pipeline.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: descriptors.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: viewport.as_entire_binding(),
                },
            ],
        });
        for (order, expected) in [
            (&[1_u32][..], white),
            (&[0, 1][..], red),
            (&[1, 0][..], [255, 0, 0]),
        ] {
            let scope = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            {
                let (view, resolve_target) = match gpu.multisampled.as_ref() {
                    Some(v) => (v, Some(&gpu.resolved_view)),
                    None => (&gpu.resolved_view, None),
                };
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("depthless fill gate"),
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
                pass.set_pipeline(&pipeline.render);
                pass.set_bind_group(0, &binding, &[]);
                pass.set_vertex_buffer(0, vertices.slice(..));
                for slot in order {
                    pass.draw(slot * 6..slot * 6 + 6, 0..1);
                }
            }
            gpu.last_draw_submission = Some(gpu.queue.submit([encoder.finish()]));
            if let Some(error) = pollster::block_on(scope.pop()) {
                return Err(error.into());
            }
            let rgba = gpu.readback()?.rgba;
            let i = (32 * 64 + 32) * 4;
            let actual = &rgba[i..i + 4];
            for (&a, e) in actual[..3].iter().zip(expected) {
                assert!(
                    a.abs_diff(e) <= 2,
                    "order={order:?}: actual={actual:?},expected={expected:?}"
                );
            }
            assert_eq!(actual[3], 255);
            assert_eq!(&rgba[..4], &[255; 4]);
        }
    }
    assert!(Pipeline::new_for_target(&gpu.device, TARGET_FORMAT, None, 3).is_err());
    Ok(())
}
#[test]
#[ignore = "explicit depthless sRGB Fill target hardware gate"]
fn depthless_fill_target_sample1() -> Result<()> {
    render(Antialiasing::None)
}
#[test]
#[ignore = "explicit depthless sRGB Fill target hardware gate"]
fn depthless_fill_target_sample4() -> Result<()> {
    render(Antialiasing::Msaa4)
}
