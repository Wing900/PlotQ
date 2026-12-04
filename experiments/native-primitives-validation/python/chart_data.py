"""Extract whatever round data is complete enough to chart.

Writes a small JSON the HTML page embeds. Agg samples are only used where a
matching PlotQ frame with the same input digest exists, so a partial Agg arm still
produces honest pairs.
"""

import argparse
import json
import statistics
from collections import defaultdict
from pathlib import Path

SCENE_LABEL = {
    "marker-1k": "1 千个散点",
    "marker-100k": "10 万个散点",
    "image-256": "256×256 图像",
    "image-1024": "1024×1024 图像",
}

WORKLOAD_LABEL = {
    "static": "不动（同一帧反复画）",
    "view": "只移动视野（缩放平移）",
    "color": "只换颜色",
    "size": "只改点的大小",
    "positions": "只挪动点的位置",
    "norm_only": "只改数值范围",
    "lut_only": "只换配色表",
    "data_region": "只改一小块像素",
    "data_full": "整张图都换掉",
}


def percentile(values, fraction):
    if not values:
        return 0
    ordered = sorted(values)
    index = min(int(round(fraction * (len(ordered) - 1))), len(ordered) - 1)
    return ordered[index]


def load(path):
    if not path.exists():
        return {}
    rows = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        row = json.loads(line)
        rows[(row["scene"], row["workload"], int(row["frame"]))] = row
    return rows


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--scheduled", required=True)
    parser.add_argument("--rounds", type=int, default=5)
    parser.add_argument("--out", required=True)
    args = parser.parse_args()

    root = Path(args.scheduled)
    gx_all = defaultdict(list)
    pair_gx = defaultdict(list)
    pair_agg = defaultdict(list)
    rounds_done = []

    for round_index in range(args.rounds):
        gx = load(root / f"round{round_index}-gx" / "gx.jsonl")
        agg = load(root / f"round{round_index}-agg" / "agg.jsonl")
        if not gx:
            continue
        rounds_done.append(round_index)
        for key, row in gx.items():
            scene, workload, _frame = key
            gx_all[(scene, workload)].append(int(row["update_to_completion_ns"]))
        for key in sorted(set(gx) & set(agg)):
            if gx[key]["input_sha"] != agg[key]["input_sha"]:
                continue
            scene, workload, _frame = key
            pair_gx[(scene, workload)].append(int(gx[key]["update_to_completion_ns"]))
            pair_agg[(scene, workload)].append(int(agg[key]["update_to_completion_ns"]))

    scenes = []
    for key in sorted(gx_all):
        scene, workload = key
        gx_values = gx_all[key]
        entry = {
            "scene": scene,
            "scene_label": SCENE_LABEL.get(scene, scene),
            "workload": workload,
            "workload_label": WORKLOAD_LABEL.get(workload, workload),
            "gx_p50_ms": percentile(gx_values, 0.50) / 1e6,
            "gx_p95_ms": percentile(gx_values, 0.95) / 1e6,
            "gx_samples": len(gx_values),
        }
        if pair_gx.get(key):
            agg_p50 = percentile(pair_agg[key], 0.50) / 1e6
            gx_paired = percentile(pair_gx[key], 0.50) / 1e6
            entry["agg_p50_ms"] = agg_p50
            entry["paired_gx_p50_ms"] = gx_paired
            entry["ratio"] = agg_p50 / gx_paired if gx_paired else None
            entry["paired_frames"] = len(pair_gx[key])
        scenes.append(entry)

    payload = {
        "rounds_complete": rounds_done,
        "rounds_requested": args.rounds,
        "partial": len(rounds_done) < args.rounds,
        "scenes": scenes,
    }
    Path(args.out).write_text(json.dumps(payload, indent=2, ensure_ascii=False), encoding="utf-8")
    paired = sum(1 for item in scenes if "ratio" in item)
    print(f"chart data: {len(scenes)} groups, {paired} with a matched Agg pair, rounds {rounds_done}")


if __name__ == "__main__":
    raise SystemExit(main())
