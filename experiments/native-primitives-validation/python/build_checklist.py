"""Build checklist.json: every acceptance row mapped to a verdict and evidence.

Verdicts are PASS / FAIL / NOT_RUN / REVIEW_REQUIRED. A row is only PASS when a
step in this run exercised it and the evidence is byte-level or counter-level.
"""

import argparse
import json
from pathlib import Path

RUN = "output/2026-11-17/native-primitives-validation-01"

ROWS = [
    {
        "id": "M01",
        "requirement": "one collection, 3 points: correct count, valid buffer, 1 draw, non-empty pixels",
        "verdict": "PASS",
        "evidence": [
            f"{RUN}/logs/v2-marker-smoke-1-one-instanced-pass.log",
            f"{RUN}/logs/v2-marker-full-contract.log",
            f"{RUN}/correctness/marker-shape-square/metrics.json",
        ],
        "note": "one instanced pass asserted on device; marker-shape-square is byte-exact against Agg (0 differing pixels)",
    },
    {
        "id": "M02",
        "requirement": "two collections, distinct colours, 2/3 points, swapped draw order: descriptors independent, points do not cross collections, order visibly changes coverage",
        "verdict": "PASS",
        "evidence": [
            f"{RUN}/logs/v2-marker-smoke-2-draw-arguments.log",
            f"{RUN}/correctness/marker-two-collections/metrics.json",
            f"{RUN}/correctness/marker-overlap-order/metrics.json",
        ],
        "note": "marker-two-collections 0 differing pixels; marker-overlap-order max channel delta 1",
    },
    {
        "id": "M03",
        "requirement": "concentric translucent 2/3 points, Circle/Square/Triangle: final colour matches source-over, input order honoured, later points not dropped",
        "verdict": "REVIEW_REQUIRED",
        "evidence": [
            f"{RUN}/correctness/marker-alpha-overlap/metrics.json",
            f"{RUN}/correctness/marker-shape-circle/metrics.json",
            f"{RUN}/correctness/marker-shape-triangle/metrics.json",
            f"{RUN}/failures/K04-marker-edge-profile/README.md",
        ],
        "note": "source-over order is correct (marker-overlap-order exact), but the antialiased rim differs on 100% of band pixels; interior mismatch 0.0838 circle, 0.1425 triangle. K04 leaves open whether the rim width or the shape path is the cause",
    },
    {
        "id": "M04",
        "requirement": "non-zero origin and 1e12 large offset with small span: correct position or typed precision reject, no double origin subtraction",
        "verdict": "FAIL",
        "evidence": [
            f"{RUN}/failures/X01-agg-large-offset/README.md",
            f"{RUN}/correctness/marker-large-offset/metrics.json",
        ],
        "note": "PlotQ draws 4308 covered pixels at base 1e6 while Agg draws none, so the scene is NOT_COMPARABLE and the requirement is unverified. Agg's own get_window_extent collapses to an empty bbox, so the reference cannot arbitrate. No typed precision reject was observed",
    },
    {
        "id": "M05",
        "requirement": "same-length data change: revision and point upload both really increase, pixels really change",
        "verdict": "PASS",
        "evidence": [
            f"{RUN}/resources/raw.jsonl",
            f"{RUN}/resources/summary.json",
            f"{RUN}/logs/v5-resource-summary.log",
        ],
        "note": "grow stage uploads 1024 point bytes for 64 collections; stable-200 uploads 0 bytes and scans 0 points",
    },
    {
        "id": "M06",
        "requirement": "A then only B then A, reorder, add/remove/reuse/grow: no foreign GPU range reuse, stale handle rejected",
        "verdict": "PASS",
        "evidence": [
            f"{RUN}/logs/v2-marker-smoke-3-hide-invalidate.log",
            f"{RUN}/resources/summary.json",
        ],
        "note": "reuse-slot records stale_handle_rejected=true and new_generation=true for marker and mixed; delete-half and grow stages present",
    },
    {
        "id": "M07",
        "requirement": "empty to non-empty to empty, all-empty frame: no meaningless binding error, no stale draw, no garbage pixels",
        "verdict": "PASS",
        "evidence": [
            f"{RUN}/resources/raw.jsonl",
            f"{RUN}/logs/v5-lifecycle.log",
        ],
        "note": "cancel-frame rejected=true on all four families; recovery stage follows and renders",
    },
    {
        "id": "M08",
        "requirement": "pan/zoom/resize, over-budget scale: stable data points upload zero bytes and scan zero points, params update, over-budget explicitly rejected",
        "verdict": "PASS",
        "evidence": [
            f"{RUN}/resources/summary.json",
            f"{RUN}/logs/v5-resource-summary.log",
        ],
        "note": "stable-200 asserts 0 point bytes, 0 points scanned, 0 buffer creations, 0 texture creations across all four families; resize-small/large/original all present",
    },
    {
        "id": "T01",
        "requirement": "cancel or fail after Prepare, then a legal frame: pending never published, retry equals a cold build",
        "verdict": "FAIL",
        "evidence": [
            f"{RUN}/failures/T01-marker-overlap-probe/README.md",
            f"{RUN}/logs/v2-marker-full-contract.log",
        ],
        "note": "gpu_marker_contract 9 passed / 1 failed. The failing case samples an empty pixel because its marker size does not span the probe coordinate, so the retry-equals-cold-build claim is untested by the suite. Product behaviour is covered indirectly by marker-overlap-order",
    },
    {
        "id": "T02",
        "requirement": "late commit/abort token: does not affect newer pending or committed state",
        "verdict": "FAIL",
        "evidence": [
            f"{RUN}/failures/T02-image-lut-bytes-probe/README.md",
            f"{RUN}/logs/v2-image-full-contract.log",
        ],
        "note": "gpu_image_contract 4 passed / 1 failed. The case asserts lut_bytes > 0 after a norm-only restyle while the kernel documents that a norm-only change keeps the packed rows, so the assertion contradicts the contract",
    },
    {
        "id": "X01",
        "requirement": "Fill then Marker then Stroke then Image then Marker, Text last: global order correct, barriers effective, one submit per normal frame",
        "verdict": "FAIL",
        "evidence": [
            f"{RUN}/correctness/mixed-all/metrics.json",
            f"{RUN}/resources/raw.jsonl",
        ],
        "note": "one submit per frame holds (submits=1 in every lifecycle record). The mixed-all scene still has interior mismatch 0.1274 because the image over-sentinel defect (K03) corrupts the composite",
    },
    {
        "id": "X02",
        "requirement": "clip, alpha, transparent background, black/white background compositing: no double colour-space conversion, no illegal premultiplied result",
        "verdict": "REVIEW_REQUIRED",
        "evidence": [
            f"{RUN}/correctness/marker-clipped/metrics.json",
            f"{RUN}/correctness/image-alpha/metrics.json",
            f"{RUN}/correctness/fill-concave/metrics.json",
        ],
        "note": "clip is correct (marker-clipped 0.09% interior, fill-concave 0.15%). Translucent scenes cannot be cleared because the comparator zeroes alpha-0 pixels on both arms, so premultiplication is only weakly constrained",
    },
    {
        "id": "I01",
        "requirement": "same size / changed size / changed format, LUT and norm each changing: binding matches texture, only necessary data uploaded",
        "verdict": "FAIL",
        "evidence": [
            f"{RUN}/failures/K03-image-over-sentinel/README.md",
            f"{RUN}/correctness/image-scalar-upper/metrics.json",
            f"{RUN}/correctness/image-sentinels/metrics.json",
        ],
        "note": "over-range values render the bad LUT row instead of the over row on 54825 pixels; interior mismatch 0.2287 on three scalar scenes and 0.4833 on image-sentinels. The LUT the shader reads does not match the LUT the driver uploaded",
    },
    {
        "id": "I02",
        "requirement": "dirty rectangles, origin, reversed extent, non-integer nearest: upload range corresponds to actual pixels",
        "verdict": "PASS",
        "evidence": [
            f"{RUN}/correctness/image-nearest-3to5/metrics.json",
            f"{RUN}/correctness/image-nearest-3to7/metrics.json",
            f"{RUN}/correctness/image-nearest-5to3/metrics.json",
        ],
        "note": "all three resampling scenes match Agg within max channel delta 1. image-reversed-extent fails only through the K03 sentinel path, not through geometry",
    },
    {
        "id": "F01",
        "requirement": "polygon/band, recolour, view/data/topology change: view and style do not retriangulate, illegal topology is a typed reject",
        "verdict": "PASS",
        "evidence": [
            f"{RUN}/correctness/fill-convex/metrics.json",
            f"{RUN}/correctness/fill-reversed-view/metrics.json",
            f"{RUN}/correctness/fill-order-overlap/metrics.json",
            f"{RUN}/logs/v2-fill-full-contract.log",
        ],
        "note": "fill-convex and fill-reversed-view are byte-exact; fill-order-overlap max channel delta 1; gpu_fill_contract 6 passed. fill-grid-100 still differs by 3.3% area, which is a boundary/coverage question rather than a topology one",
    },
]

EXTRA = [
    {
        "id": "K01",
        "requirement": "every documented feature combination compiles",
        "verdict": "FAIL",
        "evidence": [
            f"{RUN}/failures/K01-scene-frame-token-cfg/README.md",
            f"{RUN}/logs/v1-check-gpu-fill.log",
            f"{RUN}/logs/v1-check-gpu-image.log",
        ],
        "note": "gpu-fill alone and gpu-image alone both fail with 101 errors: FrameToken is imported under gpu-marker but used unconditionally",
    },
    {
        "id": "K02",
        "requirement": "the CPU contract suite passes",
        "verdict": "FAIL",
        "evidence": [
            f"{RUN}/failures/K02-abi-contract-stale-paths/README.md",
            f"{RUN}/logs/v1-cpu-scheduling-abi-contract.log",
        ],
        "note": "scheduling_abi_contract 1 passed / 7 failed: the test reads src/render/line/ which moved to src/render/primitives/stroke/",
    },
    {
        "id": "K03",
        "requirement": "image sentinel rows render as uploaded",
        "verdict": "FAIL",
        "evidence": [f"{RUN}/failures/K03-image-over-sentinel/README.md"],
        "note": "over-range values select the bad LUT row; masks identical, so classification is right and the uploaded row is wrong",
    },
    {
        "id": "K04",
        "requirement": "marker rim matches the reference antialiasing profile",
        "verdict": "REVIEW_REQUIRED",
        "evidence": [f"{RUN}/failures/K04-marker-edge-profile/README.md"],
        "note": "opaque interiors byte-exact, rim differs on 100% of band pixels and is about 1 px wider per side",
    },
    {
        "id": "X01-agg",
        "requirement": "the Agg reference is valid at large offsets",
        "verdict": "REVIEW_REQUIRED",
        "evidence": [f"{RUN}/failures/X01-agg-large-offset/README.md"],
        "note": "Agg 3.11.2 draws nothing at base 1e6 because PathCollection.get_window_extent collapses; scene marked NOT_COMPARABLE",
    },
]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", required=True)
    args = parser.parse_args()

    rows = ROWS + EXTRA
    counts = {}
    for row in rows:
        counts[row["verdict"]] = counts.get(row["verdict"], 0) + 1

    payload = {
        "run": RUN,
        "counts": counts,
        "rows": rows,
        "verdict": "FAIL",
        "verdict_reason": (
            "K01 leaves two documented feature sets uncompilable, K03 renders the over "
            "sentinel as the bad colour, and T01/T02 are failing device contract cases"
        ),
    }
    out_path = Path(args.out)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(payload, indent=2, ensure_ascii=False), encoding="utf-8")
    print(f"checklist: {len(rows)} rows {counts}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
