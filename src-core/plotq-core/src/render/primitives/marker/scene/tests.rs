//! Scene identity, revision and anchor contracts.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use super::{MarkerGeometry, MarkerScene};
use crate::render::primitives::marker::error::MarkerError;
use crate::render::primitives::marker::style::{MarkerColor, MarkerShape, MarkerStyle};

fn geometry() -> MarkerGeometry {
    MarkerGeometry {
        shape: MarkerShape::Circle,
        size: 36.0,
        dpi: 100.0,
    }
}

fn style() -> MarkerStyle {
    MarkerStyle::filled(MarkerColor::new(255, 0, 0, 255))
}

#[test]
fn insert_returns_a_live_handle() {
    let mut scene = MarkerScene::new();
    let id = scene
        .insert(vec![[0.0, 0.0], [1.0, 1.0]], geometry(), style())
        .expect("insert");
    assert_eq!(scene.points(id).expect("points").len(), 2);
    assert_eq!(scene.geometry(id).expect("geometry"), geometry());
}

#[test]
fn non_finite_position_is_rejected() {
    let mut scene = MarkerScene::new();
    let error = scene
        .insert(vec![[0.0, f64::NAN]], geometry(), style())
        .expect_err("non-finite");
    assert_eq!(error, MarkerError::NonFinitePosition { index: 0 });
}

#[test]
fn negative_size_is_rejected() {
    let mut scene = MarkerScene::new();
    let bad = MarkerGeometry {
        size: -1.0,
        ..geometry()
    };
    assert!(matches!(
        scene.insert(vec![], bad, style()),
        Err(MarkerError::InvalidSize { .. })
    ));
}

#[test]
fn revisions_separate_data_style_and_shape() {
    let mut scene = MarkerScene::new();
    let id = scene
        .insert(vec![[0.0, 0.0]], geometry(), style())
        .expect("insert");
    let data = scene.data_revision(id).expect("data");
    let style_rev = scene.style_revision(id).expect("style");
    let shape = scene.shape_revision(id).expect("shape");

    scene
        .set_style(id, MarkerStyle::filled(MarkerColor::new(0, 0, 255, 255)))
        .expect("restyle");
    assert_eq!(scene.data_revision(id).expect("data"), data);
    assert!(scene.style_revision(id).expect("style") > style_rev);
    assert_eq!(scene.shape_revision(id).expect("shape"), shape);

    let moved = MarkerGeometry {
        size: 64.0,
        ..geometry()
    };
    scene.set_geometry(id, moved).expect("resize");
    assert_eq!(scene.data_revision(id).expect("data"), data);
    assert!(scene.shape_revision(id).expect("shape") > shape);

    let before = scene.data_revision(id).expect("data");
    scene
        .set_positions(id, vec![[1.0, 2.0], [3.0, 4.0]])
        .expect("move");
    assert!(scene.data_revision(id).expect("data") > before);
}

#[test]
fn removed_handle_is_stale_and_slot_is_reused() {
    let mut scene = MarkerScene::new();
    let first = scene
        .insert(vec![[0.0, 0.0]], geometry(), style())
        .expect("insert");
    scene.remove(first).expect("remove");
    assert_eq!(scene.points(first), Err(MarkerError::StaleHandle));
    let second = scene
        .insert(vec![[1.0, 1.0]], geometry(), style())
        .expect("insert");
    assert_eq!(second.slot(), first.slot());
    assert_ne!(second.generation_key(), first.generation_key());
    assert_eq!(scene.points(first), Err(MarkerError::StaleHandle));
}

#[test]
fn a_handle_from_another_scene_is_stale() {
    let mut a = MarkerScene::new();
    let mut b = MarkerScene::new();
    let id = a.insert(vec![[0.0, 0.0]], geometry(), style()).expect("a");
    b.insert(vec![[0.0, 0.0]], geometry(), style()).expect("b");
    assert_eq!(b.points(id), Err(MarkerError::StaleHandle));
}

#[test]
fn empty_collection_is_legal() {
    let mut scene = MarkerScene::new();
    let id = scene.insert(vec![], geometry(), style()).expect("empty");
    assert!(scene.points(id).expect("points").is_empty());
}
