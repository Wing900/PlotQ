//! Real hardware target compatibility gate; not ImageRenderer/Figure acceptance.
use super::{
    build_params, create_bind_layout, create_pipeline_for_target, create_sampler, params_bytes,
};
use crate::render::primitives::image::{DataPath, ImageRequest, InterpMode, LutSpec, Origin};
use crate::render::{Antialiasing, OffscreenRenderer, RendererConfig, TARGET_FORMAT};
use wgpu::util::DeviceExt;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn texture(
    gpu: &OffscreenRenderer,
    size: [u32; 2],
    format: wgpu::TextureFormat,
    bytes: &[u8],
) -> wgpu::Texture {
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("image target fixture texture"),
        size: wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    gpu.queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        bytes,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(size[0] * 4),
            rows_per_image: Some(size[1]),
        },
        wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        },
    );
    texture
}

fn binding(
    gpu: &OffscreenRenderer,
    layout: &wgpu::BindGroupLayout,
    rgba: [u8; 4],
    scalar: bool,
    alpha: f32,
    depth: f32,
) -> Result<wgpu::BindGroup> {
    // Encoded premultiplied input deliberately includes half-alpha gray. The
    // linear path must unpremultiply BEFORE decoding, then premultiply once.
    let bytes: Vec<_> = rgba.into_iter().cycle().take(20).collect();
    let lut = LutSpec::from_packed(2, bytes.clone()).ok_or("fixture lut")?;
    let path = if scalar {
        DataPath::ScalarGpu
    } else {
        DataPath::Rgba8User
    };
    let request = ImageRequest {
        dims: (1, 1),
        extent: [0., 1., 0., 1.],
        origin: Origin::Lower,
        interp: InterpMode::Nearest,
        path,
        vmin: 0.,
        vmax: 1.,
        clip: false,
        lut,
    };
    let input = if scalar { 0.25_f32.to_le_bytes() } else { rgba };
    request_binding(gpu, layout, &request, &input, alpha, depth)
}

fn request_binding(
    gpu: &OffscreenRenderer,
    layout: &wgpu::BindGroupLayout,
    request: &ImageRequest,
    input: &[u8],
    alpha: f32,
    depth: f32,
) -> Result<wgpu::BindGroup> {
    let params = build_params(request, [-0.75, -0.75, 0.75, 0.75], alpha, depth)?;
    let uniform = gpu
        .device
        .create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("image target fixture params"),
            contents: &params_bytes(&params),
            usage: wgpu::BufferUsages::UNIFORM,
        });
    let data = texture(
        gpu,
        [request.dims.1, request.dims.0],
        request.path.format(),
        input,
    );
    let lut = texture(
        gpu,
        [1, request.lut.rows()],
        wgpu::TextureFormat::Rgba8Unorm,
        request.lut.packed(),
    );
    let sampler = create_sampler(&gpu.device, "image target fixture sampler");
    Ok(gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("image target fixture bindings"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(
                    &data.create_view(&Default::default()),
                ),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::TextureView(&lut.create_view(&Default::default())),
            },
        ],
    }))
}

fn draw(
    gpu: &mut OffscreenRenderer,
    pipeline: &wgpu::RenderPipeline,
    bindings: &[&wgpu::BindGroup],
) -> Result<Vec<u8>> {
    let scope = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    {
        let (view, resolve_target) = match gpu.multisampled.as_ref() {
            Some(view) => (view, Some(&gpu.resolved_view)),
            None => (&gpu.resolved_view, None),
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("depthless image target test"),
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
        pass.set_pipeline(pipeline);
        for binding in bindings {
            pass.set_bind_group(0, *binding, &[]);
            pass.draw(0..6, 0..1);
        }
    }
    gpu.last_draw_submission = Some(gpu.queue.submit([encoder.finish()]));
    if let Some(error) = pollster::block_on(scope.pop()) {
        return Err(error.into());
    }
    Ok(gpu.readback()?.rgba)
}

fn assert_pixel(image: &[u8], expected: [u8; 3]) {
    let center = (32 * 64 + 32) * 4;
    let actual = &image[center..center + 4];
    for (&a, e) in actual[..3].iter().zip(expected) {
        assert!(
            a.abs_diff(e) <= 2,
            "pixel={actual:?}, expected={expected:?}"
        );
    }
    assert_eq!(actual[3], 255);
    assert_eq!(&image[..4], &[255; 4], "outside image remains clear");
}

fn render(aa: Antialiasing) -> Result<()> {
    let mut gpu = OffscreenRenderer::new(RendererConfig {
        antialiasing: aa,
        ..RendererConfig::new(64, 64, [255; 4])
    })?;
    eprintln!("image target hardware: {:?}", gpu.info());
    let layout = create_bind_layout(&gpu.device);
    let pipeline = create_pipeline_for_target(
        &gpu.device,
        &layout,
        TARGET_FORMAT,
        None,
        gpu.info().sample_count,
    )?;
    for scalar in [false, true] {
        // Deliberately different depth: ordered depthless pass must ignore z.
        let red = binding(&gpu, &layout, [255, 0, 0, 255], scalar, 1., 0.1)?;
        for (rgba, alpha, over_white, over_red) in [
            ([128, 128, 128, 255], 1., [128; 3], [128; 3]),
            ([64, 64, 64, 128], 1., [205; 3], [205, 93, 93]),
            ([128, 128, 128, 255], 0.5, [205; 3], [205, 92, 92]),
            ([255, 0, 255, 0], 1., [255; 3], [255, 0, 0]),
        ] {
            let gray = binding(&gpu, &layout, rgba, scalar, alpha, 0.9)?;
            assert_pixel(&draw(&mut gpu, &pipeline, &[&gray])?, over_white);
            assert_pixel(&draw(&mut gpu, &pipeline, &[&red, &gray])?, over_red);
            assert_pixel(&draw(&mut gpu, &pipeline, &[&gray, &red])?, [255, 0, 0]);
        }
    }
    let colors: [[u8; 4]; 4] = [
        [255, 0, 0, 255],
        [0, 255, 0, 255],
        [0, 0, 255, 255],
        [128, 128, 128, 255],
    ];
    for scalar in [false, true] {
        for upper in [false, true] {
            for flip_x in [false, true] {
                for flip_y in [false, true] {
                    let lut_bytes: Vec<_> =
                        colors.into_iter().chain([[0; 4]; 3]).flatten().collect();
                    let input: Vec<u8> = if scalar {
                        [0_f32, 0.25, 0.5, 0.75]
                            .into_iter()
                            .flat_map(f32::to_le_bytes)
                            .collect()
                    } else {
                        colors.into_iter().flatten().collect()
                    };
                    let request = ImageRequest {
                        dims: (2, 2),
                        extent: [
                            if flip_x { 1. } else { 0. },
                            if flip_x { 0. } else { 1. },
                            if flip_y { 1. } else { 0. },
                            if flip_y { 0. } else { 1. },
                        ],
                        origin: if upper { Origin::Upper } else { Origin::Lower },
                        interp: InterpMode::Nearest,
                        path: if scalar {
                            DataPath::ScalarGpu
                        } else {
                            DataPath::Rgba8User
                        },
                        vmin: 0.,
                        vmax: 1.,
                        clip: false,
                        lut: LutSpec::from_packed(4, lut_bytes).ok_or("spatial fixture LUT")?,
                    };
                    let binding = request_binding(&gpu, &layout, &request, &input, 1., 0.5)?;
                    let image = draw(&mut gpu, &pipeline, &[&binding])?;
                    for row in 0..2 {
                        for col in 0..2 {
                            let x = 20 + col * 24;
                            let y = 20 + row * 24;
                            let index = ((63 - y) * 64 + x) * 4;
                            let source_row = if upper ^ flip_y { 1 - row } else { row };
                            let source_col = if flip_x { 1 - col } else { col };
                            assert_eq!(
                                &image[index..index + 4],
                                &colors[source_row * 2 + source_col],
                                "scalar={scalar}, upper={upper}, flip={flip_x}/{flip_y}, row={row},col={col}"
                            );
                        }
                    }
                }
            }
        }
    }
    assert!(create_pipeline_for_target(&gpu.device, &layout, TARGET_FORMAT, None, 3).is_err());
    Ok(())
}

#[test]
#[ignore = "explicit image depthless sRGB target GPU acceptance"]
fn depthless_image_target_sample1() -> Result<()> {
    render(Antialiasing::None)
}

#[test]
#[ignore = "explicit image depthless sRGB target GPU acceptance"]
fn depthless_image_target_sample4() -> Result<()> {
    render(Antialiasing::Msaa4)
}
