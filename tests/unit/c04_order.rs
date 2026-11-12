//! C04 unified draw order contracts.
//!
//! These cases are source only and have not been executed. `draw/order` is not
//! declared by `draw/mod.rs` yet, so the workspace build does not compile it;
//! the standalone driver under `tmp/c04-order/driver/` compiles the module and
//! this file, and its tests stay unrun.
//!
//! The ordering rule under test: ascending finite `zorder`, then ascending
//! `insertion_index`, then ascending `slot`. One slot is one drawable, so the
//! plan never reorders an Artist's segment/join/cap sub-passes separately.

use matplotlib_gx_core::draw::order::{OrderEntry, OrderError, OrderPlan, plan_order};

fn entry(slot: u32, zorder: f64, insertion_index: u64) -> OrderEntry {
    OrderEntry {
        slot,
        zorder,
        insertion_index,
    }
}

fn ordered(entries: &[OrderEntry]) -> Result<Vec<u32>, Box<dyn std::error::Error>> {
    Ok(plan_order(entries)?.slots().to_vec())
}

#[test]
fn empty_frame_yields_empty_plan() -> Result<(), Box<dyn std::error::Error>> {
    let plan: OrderPlan = plan_order(&[])?;
    assert!(plan.is_empty());
    assert_eq!(plan.len(), 0);
    assert!(plan.slots().is_empty());
    Ok(())
}

#[test]
fn lower_zorder_draws_first() -> Result<(), Box<dyn std::error::Error>> {
    let entries = [entry(0, 2.0, 0), entry(1, 0.5, 1), entry(2, 1.0, 2)];
    assert_eq!(ordered(&entries)?, vec![1, 2, 0]);
    Ok(())
}

#[test]
fn negative_zorder_draws_before_positive() -> Result<(), Box<dyn std::error::Error>> {
    let entries = [entry(0, 0.0, 0), entry(1, -3.5, 1), entry(2, -0.25, 2)];
    assert_eq!(ordered(&entries)?, vec![1, 2, 0]);
    Ok(())
}

#[test]
fn equal_zorder_keeps_insertion_order() -> Result<(), Box<dyn std::error::Error>> {
    let entries = [entry(3, 1.0, 30), entry(4, 1.0, 10), entry(5, 1.0, 20)];
    assert_eq!(ordered(&entries)?, vec![4, 5, 3]);
    Ok(())
}

#[test]
fn negative_zero_zorder_equals_positive_zero() -> Result<(), Box<dyn std::error::Error>> {
    let entries = [entry(0, -0.0, 5), entry(1, 0.0, 1)];
    assert_eq!(ordered(&entries)?, vec![1, 0]);
    Ok(())
}

#[test]
fn line_and_path_slots_interleave_by_zorder() -> Result<(), Box<dyn std::error::Error>> {
    // slot 0 Line2D z=2.0, slot 1 Path2D z=1.0, slot 2 Line2D z=1.0,
    // slot 3 Path2D z=0.5, slot 4 Line2D z=3.0. A type-grouped renderer would
    // draw 0,2,4 then 1,3; the unified plan draws 3,1,2,0,4.
    let entries = [
        entry(0, 2.0, 0),
        entry(1, 1.0, 1),
        entry(2, 1.0, 2),
        entry(3, 0.5, 3),
        entry(4, 3.0, 4),
    ];
    assert_eq!(ordered(&entries)?, vec![3, 1, 2, 0, 4]);
    Ok(())
}

#[test]
fn sparse_slots_need_no_dense_remap() -> Result<(), Box<dyn std::error::Error>> {
    let entries = [entry(10, 0.0, 0), entry(7, 1.0, 1), entry(42, 0.0, 2)];
    assert_eq!(ordered(&entries)?, vec![10, 42, 7]);
    Ok(())
}

#[test]
fn duplicate_slot_is_rejected() -> Result<(), Box<dyn std::error::Error>> {
    let entries = [entry(2, 0.0, 0), entry(2, 1.0, 1)];
    assert_eq!(
        plan_order(&entries),
        Err(OrderError::DuplicateSlot { slot: 2 })
    );
    Ok(())
}

#[test]
fn non_finite_zorder_is_rejected() -> Result<(), Box<dyn std::error::Error>> {
    for zorder in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let entries = [entry(9, zorder, 0)];
        match plan_order(&entries) {
            Err(OrderError::NonFiniteZOrder {
                slot: 9,
                zorder: rejected,
            }) => assert!(!rejected.is_finite()),
            other => return Err(format!("unexpected result for {zorder}: {other:?}").into()),
        }
    }
    Ok(())
}

#[test]
fn input_is_never_mutated() -> Result<(), Box<dyn std::error::Error>> {
    let entries = vec![entry(4, 1.0, 4), entry(1, 2.0, 1), entry(0, 2.0, 0)];
    let before = entries.clone();
    let plan = plan_order(&entries)?;
    assert_eq!(entries, before);
    assert_eq!(plan, plan_order(&before)?);
    Ok(())
}

#[test]
fn duplicate_insertion_index_is_tie_broken_by_slot() -> Result<(), Box<dyn std::error::Error>> {
    let entries = [entry(9, 0.0, 7), entry(2, 0.0, 7), entry(5, 0.0, 7)];
    assert_eq!(ordered(&entries)?, vec![2, 5, 9]);
    Ok(())
}

#[test]
fn every_slot_appears_exactly_once() -> Result<(), Box<dyn std::error::Error>> {
    let entries: Vec<OrderEntry> = (0..64)
        .map(|slot| entry(slot, (slot % 4) as f64, 63 - u64::from(slot)))
        .collect();
    let plan = plan_order(&entries)?;
    let mut seen = plan.slots().to_vec();
    seen.sort_unstable();
    assert_eq!(seen, (0..64).collect::<Vec<u32>>());
    assert_eq!(plan.len(), entries.len());
    Ok(())
}

#[test]
fn large_equal_zorder_block_follows_insertion_order() -> Result<(), Box<dyn std::error::Error>> {
    let entries: Vec<OrderEntry> = (0..1024)
        .map(|slot| entry(slot, 1.0, 1023 - u64::from(slot)))
        .collect();
    let plan = plan_order(&entries)?;
    assert_eq!(plan.slots()[0], 1023);
    assert_eq!(plan.slots()[1023], 0);
    assert!(plan.slots().windows(2).all(|pair| pair[0] > pair[1]));
    Ok(())
}

#[test]
fn errors_name_the_offending_slot() -> Result<(), Box<dyn std::error::Error>> {
    let duplicate = OrderError::DuplicateSlot { slot: 7 }.to_string();
    assert!(duplicate.contains('7'), "{duplicate}");
    let non_finite = OrderError::NonFiniteZOrder {
        slot: 3,
        zorder: f64::NAN,
    }
    .to_string();
    assert!(non_finite.contains('3'), "{non_finite}");
    Ok(())
}
