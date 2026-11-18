import json
import sys

import numpy as np

base = sys.argv[1]
d = json.load(open(base + "/input.json", encoding="utf-8"))
img = d["image"]
v = np.array(
    [np.nan if x == "nan" else float(x) for x in img["values"]], dtype=np.float64
).reshape(int(img["rows"]), int(img["cols"]))
a = np.frombuffer(open(base + "/agg.rgba", "rb").read(), dtype=np.uint8).reshape(600, 800, 4)
g = np.frombuffer(open(base + "/gx.rgba", "rb").read(), dtype=np.uint8).reshape(600, 800, 4)

rows, cols = v.shape
x0, x1, y0, y1 = img["extent"]
upper = img["origin"] == "upper"
print("rows", rows, "cols", cols, "extent", img["extent"], "origin", img["origin"])
for row in range(rows):
    line = []
    for col in range(cols):
        val = v[row, col]
        px = int(x0 + (col + 0.5) * (x1 - x0) / cols)
        if upper:
            py = int(y1 - (row + 0.5) * (y1 - y0) / rows)
        else:
            py = int(y0 + (row + 0.5) * (y1 - y0) / rows)
        agg = tuple(int(c) for c in a[py, px])
        gxp = tuple(int(c) for c in g[py, px])
        tag = "."
        if np.isnan(val):
            tag = "N"
        elif agg != gxp:
            tag = "X"
        line.append(f"{tag}{val:5.2f}")
    print(f"r{row:2d} " + " ".join(line))
