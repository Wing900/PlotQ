use super::*;

fn model() -> FigureInputs<Vec<f64>> {
    FigureInputs::new(7, 4).unwrap()
}
fn add(model: &mut FigureInputs<Vec<f64>>, value: f64) -> ViewId {
    model.create_view(model.revision(), vec![value]).unwrap()
}
fn consume(id: ViewId, domains: Domains) -> Consumption {
    Consumption { id, domains }
}

#[test]
fn hidden_view_and_unconsumed_domains_remain_dirty() {
    let mut model = model();
    let visible = add(&mut model, 1.0);
    let hidden = add(&mut model, 2.0);
    let snapshot = model.snapshot().unwrap();
    model
        .accept(&snapshot, &[consume(visible, Domains::one(Domain::Data))])
        .unwrap();
    let next = model.snapshot().unwrap();
    assert!(!next.get(visible).unwrap().pending().contains(Domain::Data));
    assert!(
        next.get(visible)
            .unwrap()
            .pending()
            .contains(Domain::Layout)
    );
    assert_eq!(next.get(hidden).unwrap().pending(), Domains::ALL);
}

#[test]
fn late_data_update_survives_accepting_older_snapshot() {
    let mut model = model();
    let id = add(&mut model, 1.0);
    let old = model.snapshot().unwrap();
    model
        .update(model.revision(), id, Domains::one(Domain::Data), vec![2.0])
        .unwrap();
    model.accept(&old, &[consume(id, Domains::ALL)]).unwrap();
    let current = model.snapshot().unwrap();
    assert_eq!(old.get(id).unwrap().input(), &[1.0]);
    assert_eq!(current.get(id).unwrap().input(), &[2.0]);
    assert_eq!(
        current.get(id).unwrap().pending(),
        Domains::one(Domain::Data)
    );
    assert_eq!(
        old.get(id).unwrap().revisions().get(Domain::Range),
        current.get(id).unwrap().revisions().get(Domain::Range)
    );
    assert_eq!(model.accepted_revision(), Some(old.revision()));
    assert!(model.revision() > old.revision());
}

#[test]
fn dropped_frame_and_query_do_not_publish() {
    let mut model = model();
    let id = add(&mut model, 1.0);
    {
        let query = model.snapshot().unwrap();
        assert_eq!(query.get(id).unwrap().input(), &[1.0]);
    }
    assert_eq!(model.accepted_revision(), None);
    assert_eq!(
        model.snapshot().unwrap().get(id).unwrap().pending(),
        Domains::ALL
    );
}

#[test]
fn consumed_stale_generation_rejects_entire_frame() {
    let mut model = model();
    let first = add(&mut model, 1.0);
    let second = add(&mut model, 2.0);
    let snapshot = model.snapshot().unwrap();
    model.remove(model.revision(), second).unwrap();
    let replacement = add(&mut model, 3.0);
    assert_eq!(second.slot, replacement.slot);
    assert_ne!(second.generation, replacement.generation);
    assert_eq!(
        model.accept(
            &snapshot,
            &[consume(first, Domains::ALL), consume(second, Domains::ALL)]
        ),
        Err(FigureInputError::Identity(second))
    );
    assert_eq!(model.accepted_revision(), None);
    assert_eq!(
        model.snapshot().unwrap().get(first).unwrap().pending(),
        Domains::ALL
    );
    assert_eq!(snapshot.get(second).unwrap().input(), &[2.0]);
    assert_eq!(
        model.update(model.revision(), second, Domains::ALL, vec![]),
        Err(FigureInputError::Identity(second))
    );
}

#[test]
fn independent_shared_owner_outlives_member() {
    let mut model = model();
    let member = add(&mut model, 1.0);
    let shared = model
        .create_shared(model.revision(), SharedKind::Range, vec![0.0, 5.0])
        .unwrap();
    model.remove(model.revision(), member).unwrap();
    let snapshot = model.snapshot().unwrap();
    assert_eq!(
        snapshot.get(shared.0).unwrap().kind(),
        InputKind::Shared(SharedKind::Range)
    );
    model
        .accept(&snapshot, &[consume(shared.0, Domains::ALL)])
        .unwrap();
    model
        .update(
            model.revision(),
            shared.0,
            Domains::one(Domain::Range),
            vec![0.0, 10.0],
        )
        .unwrap();
    assert_eq!(
        model.snapshot().unwrap().get(shared.0).unwrap().pending(),
        Domains::one(Domain::Range)
    );
}

#[test]
fn foreign_id_snapshot_and_out_of_order_frame_are_rejected() {
    let mut model = model();
    let id = add(&mut model, 1.0);
    let foreign = ViewId { owner: 8, ..id };
    assert_eq!(
        model.remove(model.revision(), foreign),
        Err(FigureInputError::Identity(foreign))
    );
    // Even accidental same-owner model construction cannot publish its snapshot.
    let mut other = FigureInputs::new(7, 4).unwrap();
    add(&mut other, 3.0);
    assert_eq!(
        model.accept(&other.snapshot().unwrap(), &[]),
        Err(FigureInputError::Snapshot)
    );
    let old = model.snapshot().unwrap();
    model
        .update(
            model.revision(),
            id,
            Domains::one(Domain::Camera),
            vec![4.0],
        )
        .unwrap();
    let latest = model.snapshot().unwrap();
    model.accept(&latest, &[consume(id, Domains::ALL)]).unwrap();
    assert_eq!(
        model.accept(&old, &[consume(id, Domains::ALL)]),
        Err(FigureInputError::Snapshot)
    );
    assert_eq!(
        model.snapshot().unwrap().get(id).unwrap().pending(),
        Domains::NONE
    );
}

#[test]
fn bounded_slots_are_reused_without_aba() {
    let mut model = FigureInputs::new(7, 1).unwrap();
    let first = add(&mut model, 1.0);
    let revision = model.revision();
    assert_eq!(
        model.create_view(revision, vec![2.0]),
        Err(FigureInputError::Capacity)
    );
    assert_eq!(model.revision(), revision);
    model.remove(revision, first).unwrap();
    for generation in 2..100 {
        let id = add(&mut model, 1.0);
        assert_eq!(id.generation, generation);
        assert_eq!(model.slots.len(), 1);
        model.remove(model.revision(), id).unwrap();
    }
}

#[test]
fn exhaustion_and_conflict_leave_payload_and_revision_unchanged() {
    let mut model = model();
    let id = add(&mut model, 1.0);
    assert_eq!(
        model.update(Revision::default(), id, Domains::ALL, vec![2.0]),
        Err(FigureInputError::Conflict)
    );
    assert_eq!(
        model.update(model.revision(), id, Domains::NONE, vec![2.0]),
        Err(FigureInputError::EmptyChange)
    );
    model.revision = Revision::from_committed(u64::MAX);
    assert_eq!(
        model.update(model.revision(), id, Domains::ALL, vec![2.0]),
        Err(FigureInputError::Exhausted)
    );
    assert_eq!(
        model.remove(model.revision(), id),
        Err(FigureInputError::Exhausted)
    );
    assert_eq!(
        model.create_view(model.revision(), vec![2.0]),
        Err(FigureInputError::Exhausted)
    );
    assert_eq!(model.snapshot().unwrap().get(id).unwrap().input(), &[1.0]);
}

#[test]
fn exhausted_generation_tombstone_is_never_reused() {
    let mut model = FigureInputs::new(7, 1).unwrap();
    let id = add(&mut model, 1.0);
    model.remove(model.revision(), id).unwrap();
    model.slots[0].generation = u64::MAX;
    let revision = model.revision();
    assert_eq!(
        model.create_view(revision, vec![2.0]),
        Err(FigureInputError::Capacity)
    );
    assert_eq!(model.revision(), revision);
    assert_eq!(model.slots[0].generation, u64::MAX);
}

#[test]
fn duplicate_consumption_does_not_partially_accept() {
    let mut model = model();
    let id = add(&mut model, 1.0);
    let snapshot = model.snapshot().unwrap();
    assert_eq!(
        model.accept(
            &snapshot,
            &[consume(id, Domains::ALL), consume(id, Domains::ALL)]
        ),
        Err(FigureInputError::DuplicateConsumption)
    );
    assert_eq!(
        model.snapshot().unwrap().get(id).unwrap().pending(),
        Domains::ALL
    );
}

#[test]
fn close_releases_owned_payload_but_snapshots_keep_their_values() {
    let mut model = model();
    let id = add(&mut model, 1.0);
    let snapshot = model.snapshot().unwrap();
    model.close();
    assert_eq!(model.slots.capacity(), 0);
    assert!(matches!(model.snapshot(), Err(FigureInputError::Closed)));
    assert_eq!(model.accept(&snapshot, &[]), Err(FigureInputError::Closed));
    assert_eq!(snapshot.get(id).unwrap().input(), &[1.0]);
    assert_eq!(
        model.create_view(model.revision(), vec![]),
        Err(FigureInputError::Closed)
    );
}

#[test]
fn atomic_batch_rejects_last_invalid_owner_and_uses_one_stamp() {
    let mut model = model();
    let a = add(&mut model, 1.0);
    let b = add(&mut model, 2.0);
    let invalid = ViewId { owner: 8, ..b };
    let update = |id, value| InputUpdate {
        id,
        changes: Domains::one(Domain::Style),
        input: vec![value],
    };
    let before = model.revision();
    assert_eq!(
        model.update_batch(before, vec![update(a, 3.0), update(invalid, 4.0)]),
        Err(FigureInputError::Identity(invalid))
    );
    assert_eq!(model.revision(), before);
    assert_eq!(model.snapshot().unwrap().get(a).unwrap().input(), &[1.0]);
    assert_eq!(
        model.update_batch(before, vec![update(a, 3.0), update(a, 4.0)]),
        Err(FigureInputError::DuplicateUpdate)
    );
    let after = model
        .update_batch(before, vec![update(a, 3.0), update(b, 4.0)])
        .unwrap();
    assert_eq!(after.value(), before.value() + 1);
    let snapshot = model.snapshot().unwrap();
    assert_eq!(
        snapshot.get(a).unwrap().revisions().get(Domain::Style),
        after.value()
    );
    assert_eq!(
        snapshot.get(b).unwrap().revisions().get(Domain::Style),
        after.value()
    );
    assert_eq!(model.update_batch(after, vec![]).unwrap(), after);
    assert_eq!(
        model.update_batch(before, vec![]),
        Err(FigureInputError::Conflict)
    );
}

#[test]
fn prepared_acknowledgement_drop_preserves_dirty_then_commit_publishes() {
    let mut model = model();
    let id = add(&mut model, 1.0);
    let snapshot = model.snapshot().unwrap();
    {
        let _deferred = model
            .prepare_accept(&snapshot, &[consume(id, Domains::ALL)])
            .unwrap();
    }
    assert_eq!(model.accepted_revision(), None);
    assert_eq!(
        model.snapshot().unwrap().get(id).unwrap().pending(),
        Domains::ALL
    );
    model
        .prepare_accept(&snapshot, &[consume(id, Domains::ALL)])
        .unwrap()
        .commit();
    assert_eq!(model.accepted_revision(), Some(snapshot.revision()));
    assert_eq!(
        model.snapshot().unwrap().get(id).unwrap().pending(),
        Domains::NONE
    );
}

#[test]
fn structural_batch_rolls_back_allocations_and_removals() {
    let mut model = model();
    let a = add(&mut model, 1.0);
    let b = add(&mut model, 2.0);
    let old = model.snapshot().unwrap();
    let invalid = ViewId { owner: 8, ..b };
    let result = model.apply_batch(
        model.revision(),
        vec![
            InputMutation::Remove(a),
            InputMutation::Create {
                kind: InputKind::View,
                input: vec![3.0],
            },
            InputMutation::Remove(invalid),
        ],
    );
    assert!(matches!(result, Err(FigureInputError::Identity(id)) if id == invalid));
    assert_eq!(model.revision(), old.revision());
    assert_eq!(model.snapshot().unwrap().get(a).unwrap().input(), &[1.0]);
    let next = model
        .apply_batch(
            model.revision(),
            vec![
                InputMutation::Remove(a),
                InputMutation::Create {
                    kind: InputKind::View,
                    input: vec![3.0],
                },
                InputMutation::Update(InputUpdate {
                    id: b,
                    changes: Domains::one(Domain::Data),
                    input: vec![4.0],
                }),
            ],
        )
        .unwrap();
    assert_eq!(next.revision.value(), old.revision().value() + 1);
    assert_eq!(next.created[0].slot, a.slot);
    assert_eq!(next.created[0].generation, a.generation + 1);
    assert_eq!(
        model
            .snapshot()
            .unwrap()
            .get(b)
            .unwrap()
            .revisions()
            .get(Domain::Data),
        next.revision.value()
    );
}

#[test]
fn shared_range_query_tracks_native_updates_and_rejects_deleted_members() {
    use super::declarations::*;
    use crate::model::composition::ViewKind;
    use crate::solve::{AxisRange, scale::Scale};
    let mut model = FigureInputs::new(7, 4).unwrap();
    let mut view = ViewDeclaration::empty(ViewKind::Cartesian2d);
    view.axes[0] = AxisData::from_values([1.0, 2.0, f64::NAN], Arc::from([]));
    let id = model
        .create_view(model.revision(), Declaration::View(view.clone()))
        .unwrap();
    let group = model
        .create_shared(
            model.revision(),
            SharedKind::Range,
            Declaration::SharedRange(SharedRangeDeclaration {
                members: vec![AxisMember {
                    view: id,
                    coordinate: Coordinate::X,
                }],
                current: AxisRange::new(0.0, 1.0).unwrap(),
                autoscale: true,
                explicit_view: false,
                scale: Scale::Linear,
                margin: 0.0,
            }),
        )
        .unwrap();
    let before = model.snapshot().unwrap();
    assert_eq!(
        before.query_range(group).unwrap().solution.view,
        AxisRange::new(1.0, 2.0).unwrap()
    );
    assert_eq!(model.accepted_revision(), None);
    view.axes[0] = AxisData::from_values([3.0, 4.0], Arc::from([]));
    model
        .update(
            model.revision(),
            id,
            Domains::one(Domain::Data),
            Declaration::View(view),
        )
        .unwrap();
    assert_eq!(
        model
            .snapshot()
            .unwrap()
            .query_range(group)
            .unwrap()
            .solution
            .view,
        AxisRange::new(3.0, 4.0).unwrap()
    );
    assert_eq!(
        before.query_range(group).unwrap().solution.view,
        AxisRange::new(1.0, 2.0).unwrap()
    );
    model.remove(model.revision(), id).unwrap();
    assert!(
        matches!(model.snapshot().unwrap().query_range(group), Err(QueryError::Identity(missing)) if missing==id)
    );
}
