# C10 Demand Scheduling Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Stop application-driven idle submissions, coalesce drag motions without losing final input, and bound simulated owner work.

**Architecture:** A device-independent MotionMailbox keeps one finite physical pixel coordinate. An example-local FrameGate permits one queued redraw, waits for owner deadlines, and backs off nonzero skipped surfaces by 16 ms. The window uses winit 0.30.12 Wait/WaitUntil; the example owner queue is bounded to 8 entries and rejects/cancels new edits when full.

**Tech Stack:** pinned Rust, installed winit 0.30.12, existing wgpu/DX12. No added dependencies.

**Spec:** `docx/32-c10-native-interaction.md`, C10.4 scheduling and C10.7 bounded-resource gates.

## Global Constraints

- Rust 核心不依赖 winit、Python 或同步 GPU 回读。
- 首版同一编辑器最多一个进行中或待确认的编辑。
- Continuous motion may merge; press/release/cancel remain ordered discrete events.
- Coordinates remain physical pixels, and release consumes the latest queued motion before creating a proposal.
- Cancelling local preview does not imply undoing an independently committed remote edit.

## Review Focus

- No incoming input while pending still wakes at the next acknowledgment deadline.
- Release/cancel/focus/Resize boundaries must not replay a previous drag's deferred motion.
- Repeated dirty requests coalesce to one redraw; an OS exposure redraw is still honored.
- Zero-sized surfaces must not busy-loop; nonzero skipped acquisition retries no sooner than 16 ms.
- Queue overflow must neither discard a live acknowledgment nor leave an editor permanently pending.

---

### Task 1: Input mailbox and redraw policy

**Files:** Create `src-core/gx-engine/src/interaction/motion.rs`, `examples/native3d_window/scheduling.rs`; modify `interaction/mod.rs`, `examples/native3d_window.rs`.

**Interfaces:** `MotionMailbox::{push,take,discard,stats}` holds at most one `[f64;2]`; stats track accepted inputs, overwritten inputs, consumed coordinates and discarded coordinates. `FrameGate::{mark_dirty,set_drawable,frame_started,frame_finished,plan}` returns `Schedule {request_redraw:bool,wake_at:Option<Instant>}`; `plan(now,animation,deadline)` coalesces requests, while `frame_finished(now,false)` schedules a 16 ms retry. Pure policy has no window/GPU objects.

- [x] Write tests first for a 1000-motion burst, finite validation, discard, dirty coalescing, owner wakeup, animation, zero-size restore and skip backoff; verify compilation fails before implementation.
- [x] Implement mailbox and gate; run core/example tests.

### Task 2: Window and bounded owner integration

**Files:** Modify `examples/native3d_window/{picking.rs,picking_tests.rs}` and `native3d_window.rs`.

**Interfaces:** `Demo::{queue_motion,flush_motion,next_deadline}`; release flushes latest motion; cancel discards it. At most 8 `Scheduled` replies (including cancelled edits); a full queue cancels a newly released preview and reports backpressure. Maintain earliest-deadline order and queue peak/rejected counts. `about_to_wait` ticks due owner replies, marks dirty only for visible changes, and uses gate scheduling rather than unconditional redraw. Cursor/wheel and point-edit discrete interactions mutate CPU state/mark dirty; point-edit GPU upload runs once before a frame. Legacy CSV R reload preserves its discrete transactional install path.

- [x] Add tests for release-before-frame final coordinate, no stale motion after cancel, overflow at the ninth queued edit, drain/recovery and out-of-order test timestamps.
- [x] Route dragging motion to mailbox; flush on frame or release. No source writes in CursorMoved.
- [x] Wire Wait/WaitUntil to owner/retry deadlines; preserve spin, CSV smoke and soak paths. Cancel capture on zero-size/focus/DPI/close; disable new drag when the physical viewport is zero-sized.
- [x] Process late ignored replies without forcing a draw. Never retain a past wake deadline after processing.

### Task 3: Actual idle validation and regression

**Files:** Create `reports/c10-demand-scheduling.md`; update C10 status and checklist.

**Interfaces:** Picking smoke retains deterministic state/GPU checks, adds a synthetic 1000-motion burst and a real deadline-driven confirmation, then observes 350 ms without input/animation. Compare submission count, application redraw requests and line/scatter transfer totals across that idle interval. Extra OS exposure/input invalidates the controlled idle assertion; this is not scanout or end-to-end latency evidence.

- [x] Run tests, all-features check, core strict Clippy and camera/GPU regressions.
- [x] Run real picking smoke and verify idle submissions=0, redraw requests=0, transfer counters unchanged; ordinary smoke watchdog expires at 15 seconds; a soak receives its requested duration plus 15 seconds.
- [x] Recheck non-picking CSV update smoke; no need to repeat a long soak to claim scheduling compatibility.
- [x] Record queue/input high-water and missing physical input/DPI/million-point/Python coverage; commit scoped files, preserving unrelated experiments and user demo.
