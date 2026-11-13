//! Device-free pool budget regressions.

use super::super::{MAX_SLOT_BYTES, MAX_SLOTS, MAX_TOTAL_BYTES, MIN_SLOT_BYTES};
use super::*;

fn meta(id: u64, capacity: u64, state: SlotState) -> SlotMeta {
    SlotMeta {
        id,
        capacity,
        state,
    }
}

#[test]
fn budget_reuses_a_free_slot_that_fits() {
    let metas = [meta(1, MIN_SLOT_BYTES, SlotState::Free)];
    assert_eq!(make_room(&metas, MIN_SLOT_BYTES), Room::Ready);
}

#[test]
fn budget_evicts_the_oldest_lost_slot_first() {
    let mut metas = Vec::new();
    for id in 1..=MAX_SLOTS as u64 {
        metas.push(meta(id, MIN_SLOT_BYTES, SlotState::Lost));
    }
    assert_eq!(make_room(&metas, MIN_SLOT_BYTES), Room::Evict(0));
}

#[test]
fn budget_prefers_lost_over_free_at_the_slot_limit() {
    let mut metas = Vec::new();
    for id in 1..=4 {
        metas.push(meta(id, MIN_SLOT_BYTES, SlotState::Free));
    }
    for id in 5..=MAX_SLOTS as u64 {
        metas.push(meta(id, MIN_SLOT_BYTES, SlotState::Lost));
    }
    assert_eq!(make_room(&metas, MIN_SLOT_BYTES), Room::Evict(4));
}

#[test]
fn budget_is_full_when_every_slot_is_submitted() {
    let mut metas = Vec::new();
    for id in 1..=MAX_SLOTS as u64 {
        metas.push(meta(id, MIN_SLOT_BYTES, SlotState::Submitted));
    }
    assert_eq!(make_room(&metas, MIN_SLOT_BYTES), Room::Full);
}

#[test]
fn lost_capacity_counts_towards_the_total_budget() {
    // A lost slot and an in-flight slot consume the whole 16 MiB budget.
    // The lost capacity must count even though only two slot records exist.
    let metas = [
        meta(1, MAX_SLOT_BYTES, SlotState::Lost),
        meta(2, MAX_SLOT_BYTES, SlotState::Submitted),
    ];
    assert_eq!(make_room(&metas, MIN_SLOT_BYTES), Room::Evict(0));
}

#[test]
fn budget_accepts_an_exact_fill() {
    let metas = [meta(1, MAX_SLOT_BYTES, SlotState::Free)];
    let needed = MAX_TOTAL_BYTES - MAX_SLOT_BYTES;
    assert_eq!(make_room(&metas, needed), Room::Ready);
}

#[test]
fn budget_refuses_when_no_evictable_slot_exists() {
    let metas = [
        meta(1, MAX_SLOT_BYTES, SlotState::Submitted),
        meta(2, MAX_SLOT_BYTES, SlotState::Submitted),
    ];
    assert_eq!(make_room(&metas, MIN_SLOT_BYTES), Room::Full);
}

#[test]
fn slot_capacity_bounds_stay_ordered() {
    assert!(MIN_SLOT_BYTES <= MAX_SLOT_BYTES);
    assert!(MAX_SLOT_BYTES <= MAX_TOTAL_BYTES);
    assert!(MAX_SLOTS > 0);
}
