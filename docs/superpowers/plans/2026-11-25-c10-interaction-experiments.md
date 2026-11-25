# C10 Interaction Experiments Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** Validate stable picking identity and preview/proposal/owner-confirmation contracts before integrating a native interaction module.

**Architecture:** Keep the first protocol experiments in an independent Rust source file without dependencies. Reuse the existing GX window prototype for GPU presentation, then promote only experimentally validated contracts into `interaction/`; local upload and large-scene picking remain separate gates.

**Tech Stack:** pinned Rust toolchain, existing wgpu/DX12 and winit example; no new dependencies.

**Spec:** `docx/32-c10-native-interaction.md`

## Global Constraints

- Rust 核心不依赖 winit、Python 或同步 GPU 回读。
- 首版同一编辑器最多一个进行中或待确认的编辑。
- 数据身份、CPU 数组位置、GPU 存储位置与 Painter 顺序分离。
- 数据拥有者持权威数据；GX 可保存显示快照及稀疏编辑预览，无权静默修改 Python 原始数组。
- 首轮数值实验使用正交相机，透视支持须另验。

## Review Focus

- Wrong-request/late acknowledgments must not terminate or overwrite a newer edit.
- Replacement/deletion must invalidate old proposals even if array slots are reused.
- Screen Y and physical pixel conversion must match the actual GPU viewport.
- Painter order changes must not mutate stable IDs; empty candidate cycling must be safe.
- Nonfinite preview or owner correction must leave confirmed coordinates intact.

---

### Task 1: Freeze C10 scope and design inputs

**Files:** Create `docx/32-c10-native-interaction.md`, `reports/c10-interaction-design-input.md`; modify `docx/02-architecture-and-modules.md`, `docx/08-one-month-delivery-plan.md`, `docx/README.md`.

**Interfaces:** Consumes user research and C09 closure; produces authoritative C10 boundaries and task order.

- [x] Save user research verbatim outside ignored tmp and link it from the C10 spec.
- [x] Add C10 and defer C07, explicitly superseding historical C09 Agg/Painter gates without rewriting historical evidence.
- [x] Verify links and Git diff scope; preserve unrelated text experiments.

### Task 2: T2 and T7 independent protocol experiment

**Files:** Create `experiments/c10-interaction-contract/main.rs` and `README.md`.

**Interfaces:** Experiment-only `Target { id: u64, revision: u64, xyz: [f64;3] }`, `Proposal { request: u64, target: Target, proposed: [f64;3] }`, `Reply::{Accept([f64;3]), Reject}`. `Editor::{begin, motion, release, resolve, cancel}` handles at most one pending edit. `Candidates::{new, cycle, selected}` uses explicit stable IDs in back-to-front draw order.

- [x] Write tests for preview not changing owner data, accepted corrected coordinates, rejection, stale owner versions, deleted targets, unknown/late replies, invalid values, and safe empty candidates.
- [x] Run the Rust test harness before implementation; verify missing symbols fail compilation.
- [x] Implement the minimal proposal state machine and candidate ordering. No render resources or Python calls.
- [x] Compile with `rustc --edition 2024 --test experiments/c10-interaction-contract/main.rs -o output/c10-interaction/contracts.exe` and run the executable; all tests must pass.
- [x] Compile/run a deterministic textual replay and save evidence in `output/c10-interaction/`.

### Task 3: Recheck the GX window baseline

**Files:** Existing `src-core/gx-engine/examples/native3d_window/{picking.rs,ingress.rs}` and `native3d_window.rs`.

**Interfaces:** Consumes existing `Demo::exercise`, `--picking --smoke`; produces CPU projection and actual GX frame submission evidence, without claiming async protocol integration.

- [x] Run `cargo test -p matplotlib-gx-core --offline --features gpu-text --example native3d_window`; all tests pass including upward-drag viewport regression.
- [x] Run `cargo run -p matplotlib-gx-core --offline --release --features gpu-text --example native3d_window -- --picking --smoke`; accepted/rejected/stale paths submit frames and resize/suspend pass.
- [x] Record that this prototype still replaces the two-point collection; no local-upload claim is allowed.

### Task 4: Review experimental results before module integration

**Files:** Create `reports/c10-interaction-first-experiments.md`; next implementation plan follows the accepted results.

**Interfaces:** Consumes Tasks 2–3 outputs; produces measured findings and explicit missing integration work.

- [x] Record test counts, commands, semantics and missing GPU/upload/latency measurements.
- [x] Confirm future formal module responsibilities against the spec; do not bulk-copy window-specific demo code into the core.
- [x] Keep window async owner confirmation, explicit shared-data references, GPU local updates, DPI and large-scale performance as open gates until tested.
- [x] Commit only C10 documentation and experiment changes; keep unrelated experiments untouched.
