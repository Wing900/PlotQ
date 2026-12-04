"""Write handoff.json: what the next person needs to pick this up."""

import argparse
import json
from pathlib import Path

RUN = "output/2026-11-17/native-primitives-validation-01"

OPEN_DEFECTS = [
    {
        "id": "K01",
        "severity": "blocker",
        "title": "gpu-fill and gpu-image do not compile on their own",
        "location": "src-core/plotq-core/src/render/backends/scene/mod.rs:14-15 vs :311",
        "detail": (
            "FrameToken is imported under cfg(feature = \"gpu-marker\") but used unconditionally. "
            "cargo check --all-targets --features gpu-fill and --features gpu-image both fail with 101 errors."
        ),
        "suggested_fix": "widen the gate to any(feature = \"gpu-fill\", feature = \"gpu-image\", feature = \"gpu-marker\")",
        "evidence": f"{RUN}/failures/K01-scene-frame-token-cfg/README.md",
        "blocks": ["gpu_fill_contract", "gpu_image_contract", "V1 per-feature matrix"],
    },
    {
        "id": "K03",
        "severity": "retracted",
        "title": "RETRACTED: image over-range sentinel is not a product defect",
        "location": "experiments/native-primitives-validation/src/gx.rs vs python/agg_oracle.py",
        "detail": (
            "The two arms used different colormaps: PlotQ packed over=[50,60,70,80] premultiplied, which "
            "demultiplies to exactly the observed (159,191,223,80), while Agg used opaque yellow. The device "
            "rendered the row it was given. After moving the colormap into the scene JSON and having both arms "
            "consume it, all five image scenes drop to interior mismatch 0.00000."
        ),
        "suggested_fix": "none for the product; the colormap now lives in scenes::shared_lut_rows",
        "evidence": "output/2026-11-18/native-primitives-validation-r02/failures/K03-RETRACTED.md",
        "blocks": [],
    },
    {
        "id": "K02",
        "severity": "medium",
        "title": "scheduling_abi_contract reads stale source paths",
        "location": "tests/unit/scheduling/abi_contract.rs:124,148,159,177,196,197,206,225",
        "detail": "The test reads src/render/line/ but the module moved to src/render/primitives/stroke/. 7 of 8 cases fail with os error 3.",
        "suggested_fix": "update the eight path literals",
        "evidence": f"{RUN}/failures/K02-abi-contract-stale-paths/README.md",
        "blocks": ["cargo test --lib --tests"],
    },
    {
        "id": "T01",
        "severity": "medium",
        "title": "marker overlap test samples an empty pixel",
        "location": "tests/unit/gpu_marker.rs partial_overlap_composites_in_point_order",
        "detail": "s=36 at dpi=72 puts the quads at [45,51] and [61,67]; the assertion samples x=56, the gap between them.",
        "suggested_fix": "use s=144 and sample x=56 and x=64",
        "evidence": f"{RUN}/failures/T01-marker-overlap-probe/README.md",
        "blocks": ["gpu_marker_contract"],
    },
    {
        "id": "T02",
        "severity": "medium",
        "title": "image LUT test contradicts the documented contract",
        "location": "tests/unit/gpu_image.rs stable_frame_uploads_zero_bytes_and_restyle_uploads_zero_matrix",
        "detail": "Asserts lut_bytes > 0 after a norm-only restyle, while prepare.rs:265-268 documents that a norm-only change keeps the same packed rows.",
        "suggested_fix": "assert lut_bytes == 0 and params_bytes > 0",
        "evidence": f"{RUN}/failures/T02-image-lut-bytes-probe/README.md",
        "blocks": ["gpu_image_contract"],
    },
    {
        "id": "K04",
        "severity": "review",
        "title": "marker antialiased rim is about 1 px wider than Agg",
        "location": "marker rasterisation / AA_PX ramp",
        "detail": "Opaque interiors are byte-exact; the rim differs on 100% of band pixels. Two readings open: Agg's Bezier circle path vs the SDF circle, or a genuinely wider ramp.",
        "suggested_fix": "compare the rim alpha profile against a known-good Agg circle at the same radius",
        "evidence": f"{RUN}/failures/K04-marker-edge-profile/README.md",
        "blocks": ["M03", "X02"],
    },
    {
        "id": "X01-agg",
        "severity": "review",
        "title": "Agg 3.11.2 cannot draw at base 1e6",
        "location": "oracle side, Agg PathCollection.get_window_extent",
        "detail": "get_window_extent collapses to Bbox(inf, inf, -inf, -inf) even though ax.transData.transform is exact, so the reference is empty and the scene is NOT_COMPARABLE.",
        "suggested_fix": "build the large-offset reference from a manually transformed PathPatch instead of a collection",
        "evidence": f"{RUN}/failures/X01-agg-large-offset/README.md",
        "blocks": ["M04"],
    },
]

NEXT_ACTIONS = [
    "Fix K01 first: it hides two whole feature combinations from every static gate and from two contract suites.",
    "Then K03: it is the single largest correctness gap and it contaminates mixed-all.",
    "Then T01 and T02: both are test defects, both are small, and both currently mask device coverage.",
    "Re-run V1, V2 and V3 after those four land; expect the per-feature matrix and both contract suites to go green.",
    "K04 and X01-agg need a decision from the owner, not a code change: one is a fidelity question, the other an oracle limitation.",
]

KERNEL_DISCLOSURE = {
    "edit_made": True,
    "file": "src-core/plotq-core/src/render/primitives/image/prepare.rs",
    "what": (
        "During V3 a hypothesis edit was applied to the kernel: three hunks (a redundant bind_group "
        "reset in both the rebuild and rebuild_lut branches, a LUT-change predicate, and a commit(scene) "
        "signature). It did not fix K03."
    ),
    "resolution": (
        "The bind_group and LUT-predicate hunks were reverted to HEAD. The commit(scene) signature was "
        "restored because the pre-existing, pre-freeze resident.rs already requires it; reverting it "
        "breaks the build. Correctness was re-run after the revert and every scene metric is identical "
        "to the pre-revert run, so the edit had no effect on any measured result."
    ),
    "evidence": [
        f"{RUN}/logs/v3-driver-correctness-reverted.log",
        f"{RUN}/logs/v3-compare-reverted.log",
    ],
}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", required=True)
    args = parser.parse_args()

    payload = {
        "task": "native-primitives-validation",
        "run": RUN,
        "verdict": "FAIL",
        "verdict_reason": (
            "K01 leaves gpu-fill and gpu-image uncompilable, K03 renders the over sentinel as the bad "
            "colour, and the device contract suites carry two failing cases (T01, T02)"
        ),
        "open_defects": OPEN_DEFECTS,
        "next_actions": NEXT_ACTIONS,
        "kernel_disclosure": KERNEL_DISCLOSURE,
        "reproduce": {
            "driver_build": "cd experiments/native-primitives-validation && cargo build --release",
            "driver_binary": "output/build/cargo/release/npv-driver.exe",
            "correctness": ".venv-baseline/Scripts/python.exe experiments/native-primitives-validation/python/agg_oracle.py --scene-dir <RUN>/correctness && .venv-baseline/Scripts/python.exe experiments/native-primitives-validation/python/compare.py --scene-dir <RUN>/correctness --out <RUN>/negative-controls/results.json",
            "performance": ".venv-baseline/Scripts/python.exe experiments/native-primitives-validation/python/agg_perf.py --out <RUN>/performance --scale formal && .venv-baseline/Scripts/python.exe experiments/native-primitives-validation/python/pair_perf.py --gx <RUN>/performance --agg <RUN>/performance --out <RUN>/performance/summary.json",
            "self_check": ".venv-baseline/Scripts/python.exe experiments/native-primitives-validation/python/self_check.py --run-dir <RUN> --repo-root . --out <RUN>/self-check.json",
        },
        "not_available": {
            "gpu_ns": "no timestamp wiring in the product; recorded null rather than estimated",
            "throughput": "NOT_AVAILABLE, because Agg has no submit/completion split to pair against",
            "process_memory_bytes": "not wired in the driver; recorded null",
            "second_renderer_isolation": "no lifecycle stage emits it; reported NOT_RUN",
        },
    }
    out_path = Path(args.out)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(payload, indent=2, ensure_ascii=False), encoding="utf-8")
    print(f"handoff: {len(OPEN_DEFECTS)} open defects, {len(NEXT_ACTIONS)} next actions")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
