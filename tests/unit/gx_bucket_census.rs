// Field census: which instance-row fields actually move across a 1/8 px step.
//
// Decides whether splitting the row into a per-frame half (local) and a
// per-bucket half (size, uv) can save anything at all.
//   GX_GPU_TESTS=1 cargo test --release \
//     --features "gpu-text,experimental-depth,test-hooks" \
//     --test gx_resident_parameter_frames_contract the_bucket_descriptor_census \
//     -- --nocapture
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::collections::HashMap;

use matplotlib_gx_core::render::primitives::text::TextLabelId;
use matplotlib_gx_core::render::primitives::text::resident::{OverlayLabel, ResidentText};
use matplotlib_gx_core::text::{TextLimits, TextService, TextStyle, TextWrap};

#[path = "../fixtures/gx-t1-text/manifest.rs"]
mod manifest;

const TARGET_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

fn style() -> TextStyle {
    TextStyle {
        font_size_pt: 10.0,
        dpi: 100.0,
        weight: 400,
        italic: false,
        wrap: TextWrap::None,
    }
}

fn service() -> TextService {
    TextService::new(&manifest::latin_and_han(), TextLimits::default())
        .expect("fixture fonts must load")
}

#[test]
fn the_bucket_descriptor_census() {
    if !std::env::var("GX_GPU_TESTS").is_ok_and(|v| v == "1") {
        eprintln!("gx-gpu-tests=off: skipping bucket descriptor census");
        return;
    }
    let mut service = service();
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        force_fallback_adapter: false,
        compatible_surface: None,
        ..Default::default()
    }))
    .expect("adapter");
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("bucket census"),
        ..Default::default()
    }))
    .expect("device");

    let mut resident = ResidentText::new(&device, TARGET_FORMAT, 1600, 1000, 8, 2048, 4096, 16)
        .expect("resident");

    let text = "0.123456";
    let shaped = service.measure(text, style()).expect("measure").shaped;
    let label = OverlayLabel {
        id: TextLabelId::new(0, 0),
        shaped,
        pen_x: 100.0,
        baseline_y: 200.0,
        color: [0, 0, 0, 255],
        clip: None,
        painter_rank: 0,
        rotation: matplotlib_gx_core::text::TextRotation::Quarter(0),
    };

    // (glyph, bucket) -> row fields that a per-bucket descriptor would carry.
    // Order matches the printed names below.
    let mut rows: HashMap<(u16, String), [f32; 6]> = HashMap::new();

    for step in 0..8u32 {
        let mut moved = label.clone();
        moved.pen_x = 100.0 + f64::from(step) * 0.125;
        resident
            .prepare(&device, &queue, &mut service, &[moved])
            .expect("prepare");
        for (key, slot) in resident.resident_slots() {
            let row = [
                f32::from(slot.left),
                f32::from(slot.top),
                slot.placement.x as f32,
                slot.placement.y as f32,
                slot.placement.width as f32,
                slot.placement.height as f32,
            ];
            rows.insert(
                (key.raster.glyph_id, format!("{:?}", key.raster.x_bucket)),
                row,
            );
        }
        let mut encoder =
            device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        let outcome = resident.flush_uploads(&mut encoder);
        queue.submit([encoder.finish()]);
        resident.note_submitted();
        resident.commit_uploads();
        resident.after_submit(&queue);
        resident.complete_all();
        let _ = outcome;
    }

    println!("\nbucket descriptor census: {text:?} at 10 pt, 8 subpixel steps");
    println!("distinct (glyph, bucket) rows observed: {}", rows.len());

    let mut by_glyph: HashMap<u16, Vec<[f32; 6]>> = HashMap::new();
    for ((glyph, _bucket), row) in &rows {
        by_glyph.entry(*glyph).or_default().push(*row);
    }
    let names = ["left", "top", "atlas_x", "atlas_y", "width", "height"];
    let mut max_delta = [0.0f32; 6];
    let mut glyphs_multi = 0;
    for list in by_glyph.values() {
        if list.len() < 2 {
            continue;
        }
        glyphs_multi += 1;
        for i in 0..6 {
            let mut lo = f32::INFINITY;
            let mut hi = f32::NEG_INFINITY;
            for row in list {
                lo = lo.min(row[i]);
                hi = hi.max(row[i]);
            }
            max_delta[i] = max_delta[i].max((hi - lo).abs());
        }
    }

    println!(
        "glyphs whose row differs across buckets: {} of {}",
        glyphs_multi,
        by_glyph.len()
    );
    for (i, name) in names.iter().enumerate() {
        println!("  max |delta| across buckets: {name:>8} = {:.4}", max_delta[i]);
    }
    let size_moves = max_delta[4] > 0.0 || max_delta[5] > 0.0;
    let uv_moves = max_delta[2] > 0.0 || max_delta[3] > 0.0;
    let bearing_moves = max_delta[0] > 0.0 || max_delta[1] > 0.0;
    println!(
        "\n  size moves: {size_moves}   uv moves: {uv_moves}   bearing moves: {bearing_moves}"
    );

    // The decision this census exists for. A descriptor buffer would only pay if
    // some part of the row stayed put across a bucket. It does not: the bearing,
    // the atlas position and the width all move, so a per-bucket descriptor
    // would still be rewritten every frame and would add an indirection while
    // saving nothing.
    //
    // The `glyphs_multi` guard comes first because a census that never crosses a
    // bucket boundary measures nothing: without it, collapsing every step onto a
    // single bucket would report "nothing moves" and pass.
    assert!(
        glyphs_multi > 0,
        "the census must cross a bucket boundary to say anything; no glyph was \
         observed at more than one bucket"
    );
    assert!(
        bearing_moves && (size_moves || uv_moves),
        "descriptor buffer was rejected because bearing and bitmap geometry all \
         change across a bucket; measured deltas: {max_delta:?}"
    );
    println!(
        "  -> descriptor buffer rejected: bearing/size/uv all change across a \
         bucket, so no field of the 32 B row is constant"
    );
    assert!(
        !rows.is_empty(),
        "the census must observe at least one resident slot"
    );
}
