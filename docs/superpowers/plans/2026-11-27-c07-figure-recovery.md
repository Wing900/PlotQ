# C07 Figure recovery single-submit plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** Recover abandoned stroke uploads in the same Queue::submit call as a Figure frame.

**Architecture:** Preserve the existing required ordering: prepare current frame, flush/encode its uploads, claim parked work only after current staging slot acquisition. Encode recovery as a command-buffer prefix, then submit `[recovery, frame]` in one Queue::submit call. Existing ordinary draw wrapper keeps its behavior. This deliberately uses two encoders when recovery exists; main Task2's stronger one-encoder objective remains open. Combining after-frame recovery commands in the frame encoder would overwrite current revisions after drawing; moving recovery acquisition ahead of current flush would change the staging ownership invariant. A separate ordered prefix avoids both changes.

**Tech Stack:** Rust/wgpu, existing recovery pool and direct-write fallback; no dependencies.

**Spec:** `docs/superpowers/plans/2026-11-27-c07-python-drawing-integration.md` Task2, `reports/c07-figure-integration.md`.

## Global Constraints
- No unsafe, Python callbacks, GUI, waits or readback in product draw.
- No changes to ordinary line/depth recovery behavior or staging budgets.
- Queue-native write fallback remains allowed at backend-controlled submit boundary; count it separately from encoded command buffers.
- Explicit receipt counts are submit calls and command buffers, not completion or scanout.

## Review Focus
- Recovery must execute before current uploads, including overwritten uniforms and point buffers.
- Empty/no recovery must use one command buffer.
- Repeated dropped encoders cannot alias staging slots; subsequent identical frame must retain correct pixels.
- Failure before submit must not claim/lose parked work.
- Arena and independent-storage routes both recover correctly.

### Task1: prefix assembly and Figure submission

**Files:** modify `render/backends/upload_recovery.rs`, `render/backends/offscreen/figure.rs`, `render/chart/figure/types.rs`; create `render/backends/offscreen/figure_recovery_tests.rs` and register as unit module; report/plan updates.

**Interfaces:** backend helper `prepare_upload_recovery(line,device,queue)->Option<wgpu::CommandBuffer>` encodes or performs existing native-write fallback, never submits. Existing `submit_upload_recovery` delegates and submits its returned prefix. Figure finishes all fallible frame encoding first, calls helper, collects optional prefix followed by frame buffer, calls Queue::submit once. Receipt `command_buffers:u64` reports actual collected length; `frame_submissions=1` now includes recovery.

- [x] Add ignored-but-explicitly-run required DX12 unit tests for independent/arena routes: abandon encoded A, abort; draw B via public Figure, compare exact pixels against cold B; repeat cached B; assert receipts one submission and two buffers on recovery, one buffer after explicit readback/recycle.
- [x] Capture red missing receipt.command_buffers; implement helper and use Figure submission vector.
- [x] Run new hardware tests with --ignored; required Figure9 and selection3 GPU tests, all-features/gpu,text checks, existing upload abort tests, scoped strict Clippy historical-message comparison.
- [x] Archive evidence and commit; retain one-encoder, resize and resident publication risks in report. Self-review only, no independent reviewer available.

## Execution outcome

Implementation004:2 new recovery GPU tests PASS,9 Figure and3 selection tests PASS; all-features/gpu,text compilation PASS. Ordinary upload abort regression2 FAIL, original-wrapper control same2 FAIL/hashes; recorded without suppressions. Strict Clippy remains33 historical messages. Stronger single-encoder architecture, resize and baseline-failure diagnosis remain pending. Test plan execution complete does not mean all regression tests green.
