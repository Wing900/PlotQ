//! Required hardware contracts for selecting resident labels in painter order.
//! No opt-out: this target must fail if a hardware adapter is unavailable.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use matplotlib_gx_core::render::primitives::text::{
    TextLabelId,
    resident::{OverlayLabel, ResidentText},
};
use matplotlib_gx_core::render::{Antialiasing, OffscreenRenderer, RendererConfig, TARGET_FORMAT};
use matplotlib_gx_core::text::{TextLimits, TextService, TextStyle, TextWrap};

#[path = "../fixtures/gx-t1-text/manifest.rs"]
mod manifest;

fn setup() -> (OffscreenRenderer, ResidentText, TextService) {
    let renderer = OffscreenRenderer::new(RendererConfig {
        width: 128,
        height: 64,
        antialiasing: Antialiasing::None,
        background_srgb8: [255; 4],
        ..RendererConfig::default()
    })
    .expect("required hardware renderer");
    eprintln!("c07-selection adapter={:?}", renderer.info());
    let overlay = ResidentText::new(renderer.device(), TARGET_FORMAT, 128, 64, 8, 512, 2048, 8)
        .expect("overlay");
    let service =
        TextService::new(&manifest::latin_and_han(), TextLimits::default()).expect("fonts");
    (renderer, overlay, service)
}

fn labels(service: &mut TextService) -> Vec<OverlayLabel> {
    let shaped = service
        .measure(
            "MMMM",
            TextStyle {
                font_size_pt: 18.,
                dpi: 100.,
                weight: 400,
                italic: false,
                wrap: TextWrap::None,
            },
        )
        .expect("shape")
        .shaped;
    vec![
        OverlayLabel {
            id: TextLabelId::new(0, 0),
            shaped: shaped.clone(),
            pen_x: 12.,
            baseline_y: 25.,
            color: [255, 0, 0, 255],
            clip: None,
            painter_rank: 0,
            rotation: matplotlib_gx_core::text::TextRotation::Quarter(0),
        },
        OverlayLabel {
            id: TextLabelId::new(1, 0),
            shaped,
            pen_x: 12.,
            baseline_y: 25.,
            color: [0, 0, 255, 255],
            clip: None,
            painter_rank: 1,
            rotation: matplotlib_gx_core::text::TextRotation::Quarter(0),
        },
    ]
}

fn draw(
    renderer: &mut OffscreenRenderer,
    overlay: &mut ResidentText,
    ids: &[TextLabelId],
) -> Vec<u8> {
    overlay
        .validate_selection(ids)
        .expect("validate before encode");
    let bindings = overlay.bindings(renderer.device(), renderer.queue());
    let mut encoder = renderer
        .device()
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    overlay.flush_uploads(&mut encoder);
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("c07 selected labels"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: renderer.target_view(),
                depth_slice: None,
                resolve_target: None,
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
        overlay
            .encode_selected(&mut pass, &bindings, ids)
            .expect("selected encode");
    }
    renderer.queue().submit([encoder.finish()]);
    overlay.note_submitted();
    assert!(overlay.commit_uploads());
    overlay.after_submit(renderer.queue());
    renderer
        .readback()
        .expect("explicit evidence readback")
        .rgba
}

fn dominant(rgba: &[u8], channel: usize) -> usize {
    rgba.chunks_exact(4)
        .filter(|p| p[channel] > 180 && p[(channel + 2) % 4] < 100)
        .count()
}

#[test]
fn selection_reorders_and_omits_labels_without_rebuilding_glyphs() {
    let (mut renderer, mut overlay, mut service) = setup();
    let labels = labels(&mut service);
    let a = labels[0].id;
    let b = labels[1].id;
    overlay
        .prepare(renderer.device(), renderer.queue(), &mut service, &labels)
        .expect("prepare");
    let blue = draw(&mut renderer, &mut overlay, &[a, b]);
    assert!(dominant(&blue, 2) > 40);
    let stable = overlay
        .prepare(renderer.device(), renderer.queue(), &mut service, &labels)
        .expect("stable");
    assert_eq!(stable.staged_bytes(), 0);
    let red = draw(&mut renderer, &mut overlay, &[b, a]);
    assert!(dominant(&red, 0) > 40);
    assert_ne!(red, blue);
    overlay
        .prepare(renderer.device(), renderer.queue(), &mut service, &labels)
        .expect("stable");
    let only_red = draw(&mut renderer, &mut overlay, &[a]);
    assert!(dominant(&only_red, 0) > 40);
    // Opaque authored color still has fractional glyph-edge coverage. Compare
    // selection against a frame that prepares only red, not red-over-blue.
    overlay
        .prepare(
            renderer.device(),
            renderer.queue(),
            &mut service,
            &labels[..1],
        )
        .expect("only red prepared");
    let reference_red = draw(&mut renderer, &mut overlay, &[a]);
    assert!(
        only_red == reference_red,
        "selection must match independently preparing only the selected label"
    );
    overlay
        .prepare(renderer.device(), renderer.queue(), &mut service, &labels)
        .expect("restore both");
    let empty = draw(&mut renderer, &mut overlay, &[]);
    assert!(empty.chunks_exact(4).all(|p| p == [255, 255, 255, 255]));
}

#[test]
fn unknown_stale_and_closed_frame_selections_are_refused_before_encoding() {
    let (renderer, mut overlay, mut service) = setup();
    let labels = labels(&mut service);
    assert!(
        overlay.validate_selection(&[]).is_err(),
        "no prepared frame"
    );
    overlay
        .prepare(renderer.device(), renderer.queue(), &mut service, &labels)
        .expect("prepare");
    assert!(overlay.validate_selection(&[labels[0].id]).is_ok());
    assert!(
        overlay
            .validate_selection(&[TextLabelId::new(7, 0)])
            .is_err()
    );
    assert!(
        overlay
            .validate_selection(&[TextLabelId::new(0, 1)])
            .is_err()
    );
    overlay.abort_uploads();
    assert!(overlay.validate_selection(&[labels[0].id]).is_err());
    overlay
        .prepare(
            renderer.device(),
            renderer.queue(),
            &mut service,
            &labels[1..],
        )
        .expect("retire first");
    assert!(overlay.validate_selection(&[labels[0].id]).is_err());
    assert!(overlay.validate_selection(&[labels[1].id]).is_ok());
    overlay.abort_uploads();
}

#[test]
fn empty_label_selection_is_legal_and_duplicate_selection_is_deterministic() {
    let (mut renderer, mut overlay, _) = setup();
    let mut service =
        TextService::new(&manifest::latin_only(), TextLimits::default()).expect("latin fonts");
    let mut labels = labels(&mut service);
    let mut empty = labels[0].clone();
    empty.id = TextLabelId::new(2, 0);
    empty.shaped = service
        .measure(
            "",
            TextStyle {
                font_size_pt: 18.,
                dpi: 100.,
                weight: 400,
                italic: false,
                wrap: TextWrap::None,
            },
        )
        .expect("empty shape")
        .shaped;
    labels.push(empty);
    overlay
        .prepare(renderer.device(), renderer.queue(), &mut service, &labels)
        .expect("prepare");
    let blank = draw(&mut renderer, &mut overlay, &[labels[2].id]);
    assert!(blank.chunks_exact(4).all(|p| p == [255, 255, 255, 255]));
    overlay
        .prepare(renderer.device(), renderer.queue(), &mut service, &labels)
        .expect("prepare");
    let ids = [labels[0].id, labels[1].id, labels[0].id];
    let repeated = draw(&mut renderer, &mut overlay, &ids);
    assert!(dominant(&repeated, 0) > 40);
    overlay
        .prepare(renderer.device(), renderer.queue(), &mut service, &labels)
        .expect("prepare");
    assert!(repeated == draw(&mut renderer, &mut overlay, &ids));
}
