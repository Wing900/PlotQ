# Native Figure input transaction contract

Implementation: `src-core/gx-engine/src/model/figure/`. This is the C2
device-independent input foundation. Frontend integration, typed range/layout
declarations and solver query publication remain subsequent work; this module
alone does not remove any Python solver call.

## Ownership

`FigureInputs<T>` owns a bounded registry of immutable declarations. `T` is the
consumer's declaration type or enum. Large owned arrays can be held by `Arc`
inside `T`; snapshots clone the outer `Arc<T>` and never scan array elements.
No mutable frontend array references enter snapshots.

The nonzero Figure owner is supplied by the native session allocator. `ViewId`
is shared with the composition planner, with the same owner/slot/generation
representation. `SharedOwnerId` gives range, formatter and alignment groups
independent lifetimes. The model allocates slots and increments generation upon
reuse. The explicit capacity bounds live records and generation tombstones;
exhausted generation slots are permanently unavailable. Snapshot identity also
contains a private authority token, so even accidental duplicate numeric owners
cannot accept another model's snapshot.

View-to-group relationships belong in typed declarations. This foundation does
not infer or validate such relationships, propagate shared constraints or keep
solver results. Those operations must use these shared owners when their typed
schemas are connected.

## Input mutation and dependency stamps

`create_view`, `create_shared`, `update`, `update_batch` and `remove` require the
observed Figure `Revision`. A stale expected revision fails before mutation.
New declarations are dirty in all eight domains: data, style, range, camera,
layout, font, structure and target. Replacing a declaration requires explicit
changed domains and only advances those stamps. `update_batch` validates every
owner first and assigns one revision to all replacements. An invalid last owner
or duplicate owner leaves the entire batch unchanged. Empty batches preserve
the revision, but still reject stale callers.

Structural creation/removal currently use individual transactions; an atomic
mixed create/remove/update batch is not yet exposed. The integrating Figure
controller must not capture intermediate structure until that protocol is added.

Data updates do not automatically dirty ranges. The native range solver must
compare updated data bounds and autoscale policy, then update its range owner
when the range actually changes. A style-only update likewise does not change
font or layout stamps. The caller is responsible for truthful domain declarations.
Existing layout/axis caches use the stamps; this module adds no solver cache.

## Snapshot, query and publication

`snapshot()` captures all live declarations, including hidden views and shared
owners. `get(id)` validates the exact identity with binary search over slots.
Read-only queries never clear pending domains. A snapshot remains valid for
reading after later updates/removal/close because it owns its immutable payloads.
This API supplies query inputs; typed `get_xlim`, text extents and camera matrix
query outputs still need solver integration.

The GPU acceptance sequence is:

1. Capture and solve an immutable snapshot.
2. Build `Consumption` entries for only the owners/domains actually consumed.
3. Call `prepare_accept` before the backend submission boundary. It validates
   every consumed identity and reserves metadata. Its guard exclusively borrows
   the model so identities cannot change during submission.
4. Submit the complete backend transaction. On failure/defer, drop the guard.
5. On successful acceptance, call guard `commit()`. It allocates nothing and
   cannot fail. It records exactly the consumed snapshot stamps.

Omitted hidden/deferred owners retain dirty state. Updates committed after
snapshot capture retain newer stamps and remain dirty even if the older
snapshot is accepted. A frame older than an already accepted frame is rejected.
Removed/reused consumed identities reject the whole acknowledgement before
submission. CPU-only consumers may use `accept` as a convenience operation.

Snapshot capture is O(registry capacity), independent of artist point counts.
Lookup is O(log live owners); acceptance duplicate detection uses a reserved
HashSet, and lookup/validation is O(consumed owners * log live owners). No
pairwise owner scan remains. Close releases the registry; outstanding immutable
snapshots release their payloads when their final owner drops. GPU resource
retirement stays with the existing completion-driven backend protocol.

## Verification

`cargo test --locked -p matplotlib-gx-core --lib model::figure` exercises dirty
domain isolation, hidden views, late updates, query/drop behavior, last-owner
failure atomicity, shared-owner lifetime, owner and snapshot authority, stale
frame order, bounded ABA-safe slot reuse, stamp/generation exhaustion,
duplicate acknowledgements, atomic replacement batches and prepare/drop/commit.
This unit scope does not establish frontend cutover or the 5 ms end-to-end gate.
