import json
import sys
import collections

path = sys.argv[1]
d = json.load(open(path, encoding="utf-8"))
for s in d["scenes"]:
    m = s["metrics"]
    print(
        f"{s['scene']:24s} area={m['area_ratio']:.4f} int={m['interior_mismatch']:.5f} "
        f"bnd={m['boundary_mismatch']:.4f} max={m['max_channel_delta']:3d} "
        f"ref={m['reference_covered']:6d} cand={m['candidate_covered']:6d} "
        f"fail={m['semantic_failure']}"
    )
print()
c = collections.Counter((x["control"], x["detected"]) for x in d["negative_controls"])
for key in sorted(c):
    print(key, c[key])
print()
missing = [x for x in d["negative_controls"] if not x["detected"]]
for x in missing:
    print("UNDETECTED", x["scene"], x["control"])
