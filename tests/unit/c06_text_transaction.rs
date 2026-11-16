//! C06 text batch transaction state-machine contracts.
//!
//! These tests verify the `TextBatchTransaction` lifecycle without creating a
//! wgpu device. They cover the states reachable without calling `prepare` or
//! `encode_into` (which need a real device). The full prepare → encode →
//! commit path is validated by the GPU integration tests in
//! `gx_t3_text_render_contract`.
//!
//! Requires `--features gpu-text` for compilation.

#![allow(clippy::expect_used, clippy::unwrap_used, dead_code, unused_imports)]

use matplotlib_gx_core::render::primitives::text::{
    BatchState, TextBatchRequest, TextBatchStats, TextBatchTransaction, TextLabelId, TextLabelSpec,
    TextRenderError,
};
use matplotlib_gx_core::text::{TextLimits, TextService, TextStyle, TextWrap};

#[path = "../fixtures/gx-t1-text/manifest.rs"]
mod manifest;

fn service() -> TextService {
    TextService::new(&manifest::latin_and_han(), TextLimits::default())
        .expect("fixture fonts must load")
}

fn shaped_spec(id: TextLabelId) -> TextLabelSpec {
    let mut svc = service();
    let (shaped, _) = svc
        .measure_handle(
            "0",
            TextStyle {
                font_size_pt: 10.0,
                dpi: 100.0,
                weight: 400,
                italic: false,
                wrap: TextWrap::None,
            },
        )
        .expect("shapes");
    use matplotlib_gx_core::render::primitives::text::GlyphonPlacement;
    TextLabelSpec {
        id,
        shaped,
        placement: GlyphonPlacement::from_gx_baseline(0.0, 0.0, 0.0, 480),
        color: [0, 0, 0, 255],
        rotation_degrees: 0.0,
        visible: true,
        clip: None,
        painter_rank: 0,
    }
}

const TARGET_W: u32 = 640;
const TARGET_H: u32 = 480;

// ── Unprepared transaction ────────────────────────────────────────────

#[test]
fn new_transaction_is_not_prepared() {
    let req = TextBatchRequest {
        labels: vec![shaped_spec(TextLabelId::new(0, 0))],
        target_width_px: TARGET_W,
        target_height_px: TARGET_H,
    };
    let txn = TextBatchTransaction::new(req);
    assert!(!txn.is_prepared());
    assert!(!txn.is_encoded());
}

#[test]
fn abort_before_prepare_returns_aborted() {
    let req = TextBatchRequest {
        labels: vec![shaped_spec(TextLabelId::new(0, 0))],
        target_width_px: TARGET_W,
        target_height_px: TARGET_H,
    };
    let txn = TextBatchTransaction::new(req);
    let result = txn.abort();
    assert!(result.is_state(BatchState::Aborted));
    assert_eq!(result.stats, TextBatchStats::default());
}

#[test]
fn commit_without_prepare_or_encode_returns_not_initialized() {
    let req = TextBatchRequest {
        labels: vec![shaped_spec(TextLabelId::new(0, 0))],
        target_width_px: TARGET_W,
        target_height_px: TARGET_H,
    };
    let txn = TextBatchTransaction::new(req);
    let err = txn.commit_after_encode().unwrap_err();
    assert!(matches!(err, TextRenderError::NotInitialized));
}

#[test]
fn commit_without_encode_returns_not_initialized() {
    // Even if prepare were called (which we can't do without a device),
    // commit without encode should fail. We verify the flag logic by
    // checking that a fresh transaction has encoded == false.
    let req = TextBatchRequest {
        labels: vec![shaped_spec(TextLabelId::new(0, 0))],
        target_width_px: TARGET_W,
        target_height_px: TARGET_H,
    };
    let txn = TextBatchTransaction::new(req);
    assert!(!txn.is_encoded());
    // commit_after_encode checks is_encoded() first
    let err = txn.commit_after_encode().unwrap_err();
    assert!(matches!(err, TextRenderError::NotInitialized));
}

// ── Empty request ─────────────────────────────────────────────────────

#[test]
fn empty_request_preserves_ids_in_abort() {
    let req = TextBatchRequest {
        labels: vec![],
        target_width_px: TARGET_W,
        target_height_px: TARGET_H,
    };
    let txn = TextBatchTransaction::new(req);
    let result = txn.abort();
    assert!(result.is_state(BatchState::Aborted));
    assert!(result.ids.is_empty());
}

// ── Request inspection ────────────────────────────────────────────────

#[test]
fn transaction_exposes_request() {
    let req = TextBatchRequest {
        labels: vec![shaped_spec(TextLabelId::new(3, 1))],
        target_width_px: TARGET_W,
        target_height_px: TARGET_H,
    };
    let txn = TextBatchTransaction::new(req);
    assert_eq!(txn.request().label_count(), 1);
    assert_eq!(txn.request().ids()[0], TextLabelId::new(3, 1));
}
