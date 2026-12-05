use crate::render::primitives::text::resident::{FlushOutcome, ResidentFrameReceipt, ResidentText};

pub(super) fn encode(
    overlay: &mut ResidentText,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    view: &wgpu::TextureView,
    encoder: &mut wgpu::CommandEncoder,
    require_uploads: bool,
) -> FlushOutcome {
    let outcome = flush(overlay, queue, encoder);
    if !require_uploads || outcome.is_encoded() {
        draw(overlay, device, queue, view, encoder);
    }
    outcome
}

pub(super) fn flush(
    overlay: &mut ResidentText,
    queue: &wgpu::Queue,
    encoder: &mut wgpu::CommandEncoder,
) -> FlushOutcome {
    // Parked work from an earlier abandoned frame must reach the device
    // before this frame's draw reads the buffers and atlas it targets.
    // Encoding it into the same encoder puts those copies first.
    crate::render::backends::upload_recovery::encode_resident_upload_recovery(
        overlay, queue, encoder,
    );
    overlay.flush_uploads(encoder)
}

pub(super) fn draw(
    overlay: &mut ResidentText,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    view: &wgpu::TextureView,
    encoder: &mut wgpu::CommandEncoder,
) {
    let bindings = overlay.bindings(device, queue);
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("PlotQ resident text"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Load,
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    overlay.encode(&mut pass, &bindings);
}

pub(super) fn finish(overlay: &mut ResidentText, queue: &wgpu::Queue) -> ResidentFrameReceipt {
    overlay.note_submitted();
    let mut published = overlay.commit_uploads();
    // A submission past the in-flight ceiling is refused. The frame was
    // drawn but cannot be pinned, so it is not published: reporting it as
    // published would hand the caller a frame whose glyphs may be evicted
    // before it is sampled. The next frame retries after `recycle` has
    // released a completed batch.
    let id = match overlay.try_after_submit(queue) {
        Ok(id) => Some(id),
        Err(_) => {
            published = false;
            None
        }
    };
    let id = id.unwrap_or(0);
    overlay.recycle();
    ResidentFrameReceipt {
        submission: id,
        published,
        flush: overlay.last_flush(),
    }
}
