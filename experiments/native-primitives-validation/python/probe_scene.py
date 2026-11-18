import json
import sys

import numpy as np

base = sys.argv[1]
a = np.frombuffer(open(base + "/agg.rgba", "rb").read(), dtype=np.uint8).reshape(600, 800, 4)
g = np.frombuffer(open(base + "/gx.rgba", "rb").read(), dtype=np.uint8).reshape(600, 800, 4)
d = np.abs(a.astype(int) - g.astype(int)).max(axis=2)

print("agg uniq", np.unique(a.reshape(-1, 4), axis=0).tolist()[:20])
print("gx uniq", np.unique(g.reshape(-1, 4), axis=0).tolist()[:20])
print("diff pixels", int((d > 2).sum()))
ys, xs = np.nonzero(d > 2)
if len(ys):
    print("diff bbox rows", ys.min(), ys.max(), "cols", xs.min(), xs.max())
    print("sample", [(int(y), int(x), a[y, x].tolist(), g[y, x].tolist()) for y, x in list(zip(ys, xs))[:8]])
