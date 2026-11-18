"""Write correctness-summary.json from the comparator output."""

import argparse
import json
from pathlib import Path


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--compare", required=True)
    parser.add_argument("--out", required=True)
    args = parser.parse_args()

    compare = json.loads(Path(args.compare).read_text(encoding="utf-8"))
    scenes = compare["scenes"]

    rows = []
    for item in scenes:
        metrics = item["metrics"]
        rows.append(
            {
                "scene": item["scene"],
                "area_ratio": metrics["area_ratio"],
                "interior_mismatch": metrics["interior_mismatch"],
                "boundary_mismatch": metrics["boundary_mismatch"],
                "max_channel_delta": metrics["max_channel_delta"],
                "rmse": metrics["rmse"],
                "reference_covered": metrics["reference_covered"],
                "candidate_covered": metrics["candidate_covered"],
                "semantic_failure": metrics["semantic_failure"],
            }
        )

    comparable = [row for row in rows if row["reference_covered"] > 0]
    exact = [row for row in rows if row["interior_mismatch"] == 0.0 and row["max_channel_delta"] == 0]
    one_step = [
        row
        for row in rows
        if row["interior_mismatch"] == 0.0 and 0 < row["max_channel_delta"] <= 1
    ]
    failing = [row["scene"] for row in rows if row["semantic_failure"]]
    not_comparable = [row["scene"] for row in rows if row["reference_covered"] == 0]

    payload = {
        "scenes_total": len(rows),
        "scenes_comparable": len(comparable),
        "scenes_not_comparable": not_comparable,
        "byte_exact": [row["scene"] for row in exact],
        "within_one_channel_step": [row["scene"] for row in one_step],
        "semantic_failures": failing,
        "semantic_failure_count": len(failing),
        "comparator": compare["summary"],
        "rows": rows,
    }
    out_path = Path(args.out)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(payload, indent=2), encoding="utf-8")
    print(
        f"correctness: {len(rows)} scenes, {len(comparable)} comparable, "
        f"{len(failing)} semantic failures, {len(exact)} byte-exact, {len(one_step)} within one step"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
