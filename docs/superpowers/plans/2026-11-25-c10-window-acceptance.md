# C10 Window Acceptance and Closure Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Produce an auditable C10.1–C10.7 acceptance matrix, close remaining supported-domain input/resource failures, and close C10 only when mandatory evidence is present.

**Architecture:** Reuse the real GX window and instrument test-only event/submit markers. A Windows harness targets only the new test process. Serial lifecycle runs combine existing exact API counters with available OS memory telemetry; final documentation distinguishes measured support, missing metrics and deferred features.

**Tech Stack:** Existing Rust/winit/wgpu, installed Windows PowerShell/.NET/Win32. No downloads, new Python bridge or system display-setting changes.

**Spec:** `docx/32-c10-native-interaction.md`; shared-reference and scale-picking plans dated 2026-11-25; `reports/c10-closure-readiness.md`.

## Global Constraints

- C09 remains closed; do not reopen Agg/Painter compatibility.
- Preserve unrelated text experiments and existing user demo processes.
- Rust core has no window, timer, Python callback or synchronous GPU readback dependency.
- Submission, queue completion, timer observation and physical display latency remain distinct.
- Missing memory/GPU-time/physical-display telemetry is marked missing, never estimated from API payload.
- No scope reduction or C10 CLOSED label to bypass a failed mandatory stage.

## Review Focus

- Button release outside the client area must end capture: Task 1 real OS test.
- Losing focus, resize, DPI changes, minimization or close must not replay pending motion: Task 1.
- Unknown/cancelled replies during a new edit must not replace its preview: Tasks 1/2.
- Repeated replacement/destruction must not grow logical caches or queues without bound: Task 2.
- OS exposure may request frames, while controlled idle must stop application requests: Tasks 1/2.

---

### Task 1: Input matrix and OS adapter evidence

**Files (implementation result):** Modify the native window and picking modules; create `native3d_window/{input,input_tests,trace}.rs`, `tools/c10_window_input.{ps1,cs}` and input report. Scene responsibilities stay private in Demo, per scale-plan adjustment.

**Interfaces:** Add an acceptance-only trace option to log monotonically numbered received input/boundary events, selected ID, Editor phase, cancellation and actual submit timestamps. Never log coordinate proposals as committed owner data. A trace summary exposes input-handler-to-submit latency samples and counts. Physical pixel inputs are consumed once; DPI scale is metadata, not multiplied into physical positions again.

- [x] Add failing adapter tests for scale factors 1/1.5/2, zero viewport, capture cancellation and cleared mailbox at focus/resize/scale/occlusion/close boundaries. Require no old motion on new capture and no admission into zero viewport.
- [x] Implement the minimum shared cancellation/viewport handling needed by those tests and bind it to actual winit event branches.
- [x] Implement a Win32 harness that identifies the test HWND by its new PID, guards target identity before each action, restores pointer/focus afterwards and never closes another process. It temporarily activates the test window and injects pointer/key input; it must not change system DPI settings.
- [x] Run real OS press/move/release including release outside the client, focus transfer, resize, minimize/restore, owner pending/cancel/late reply and close. Correlate OS injection, received winit events and submitted states; event injection is explicitly labelled, not physical mouse hardware latency.
- [x] Record current monitor DPI and distinguish unit/injected ScaleFactorChanged coverage from actual multi-DPI hardware traversal. Unsupported or unavailable conditions stay visible; do not claim a full hardware matrix from synthetic messages.
- [x] Commit adapter fixes, tests, harness and matrix evidence.

### Task 1 recovery: live CSV snapshot reader

**Files:** Create `tools/c10_trace_reader.ps1` and `tools/c10_trace_reader_tests.ps1`; replace harness `Rows` implementation in `tools/c10_window_input.ps1`.

**Interfaces:** `Read-C10TraceRows([string]$Path)` returns complete trace rows. Missing file/unfinished header returns no rows. Read a shared file into one text snapshot; discard only its final non-newline-terminated record. Require the exact 19-column trace header, valid record/phase and UInt64 sequence; complete malformed rows fail loudly. No GUI, downloads or Rust core dependencies.

- [x] Red: test every byte prefix of a header plus two records, including quoted comma/quote and UTF-8 status; expect only newline-complete rows. Test missing file and rejection of complete invalid sequence/header.
- [x] Implement snapshot reader and run the pure PowerShell tests to green.
- [x] Bind harness Rows to the reader; repeat final million-point ChecksOnly matrix under authorized desktop exclusivity, preserving all failed runs.
- [x] Archive final script evidence, rerun scope regressions/idle and audit C10.1–C10.7 before CLOSED.

### Task 2: Resource and scheduling acceptance

**Files (implementation result):** GPU lifecycle probe is in `examples/c10_drag_probe/lifecycle.rs`, sampled by `tools/c10_lifecycle_sample.ps1`; native window supplies internal mixed-operation mode. Keep GPU dependencies out of the pure CPU picker probe; report in `reports/c10-resource-acceptance.md`.

**Interfaces:** Probe performs 8 warmup +32 measured scene install/update/remove/drop cycles with queue completion at sample boundaries, plus a 60-second real-window mixed-input run. Sample process private/working bytes; query available per-process Windows GPU memory counters without requiring installation. Record unavailable counters and reason. Emit scene size, cache storage estimates, queue peak/rejections, API transfers/resource creations and start/mid/end memory samples.

- [x] Write failing resource assertions: queue <=8, one pending edit/mailbox, index cache replaced rather than accumulated, no source buffer/binding creation on pure resident dragging, remove/reinstall clears stale selection and shared references.
- [x] Implement instrumentation and bounded probe lifetime; separate successful-object API accounting from failed-construction temporaries and driver allocations.
- [x] Run serial release probes, outside compilation. Use a separate `CARGO_TARGET_DIR=output/build/c10-acceptance` for the real-window release binary if the user's original release executable is locked; never terminate that process to build.
- [x] Execute the 60-second mixed-input run and lifecycle cycles. Investigate repeated unexplained growth or failed invariants before acceptance; plateau observations alone do not prove absence of all leaks.
- [x] Recheck controlled idle and timer-driven confirmation after the input harness; record available memory/GPU measurements and missing endpoints.
- [x] Commit resource evidence and any scoped fixes.

### Task 3: Final gate and documents

**Files:** Create `reports/c10-native-interaction-closure.md`; update `reports/c10-closure-readiness.md`, `docx/{32-c10-native-interaction,02-architecture-and-modules,08-one-month-delivery-plan,README}.md`.

**Interfaces:** Closure table maps each C10.1–C10.7 row to implementation/tests/real-window or scale evidence and declared support. Deferred scope stays perspective dragging, advanced selection/widgets/multi-view, transparent surface picking, Python/IPC owner and browser productization. These do not erase required million-point experiments or shared-reference/input/resource gates.

- [x] Run core/window/camera/GPU regressions including new million-point tests, all-features check, no-GPU strict core Clippy and real small/dense window smoke. Report full-GPU strict lint's unresolved historical issues separately; never label it passed without a successful run.
- [x] Review C10.1–C10.7 against logs and support declarations. Publish pick/input/submit/complete latency separately, and explicitly mark physical scanout latency and unavailable GPU telemetry missing.
- [x] If a mandatory row fails or has no evidence, publish BLOCKED with the exact gap and keep C10 open. If all required rows pass in the declared domain, mark C10 CLOSED and link the report from all plan entry points.
- [x] Commit final evidence and status independently; only then advance execution order to C07 Python product integration using the existing owner protocol.

## Completion review

**COMPLETE / declared native v1 domain.** Final 69 scope tests, three scales each with 12 final OS checks, reader prefix tests, lifecycle and soak evidence reviewed. Scene/module placement and strategy adjustments are documented, not represented as exported APIs. Actual OS DPI144, numerical1/1.5/2, unavailable cross-monitor hardware, GPU time/scanout and 35 full-GPU lint diagnostics remain separate.

Final gate: [C10 closure report](../../../reports/c10-native-interaction-closure.md). C09 stays closed; next is C07 using the existing owner protocol.
