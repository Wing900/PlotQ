import numpy as np

base = "output/2026-11-17/native-primitives-validation-01/correctness/image-scalar-upper/"
a = np.frombuffer(open(base + "agg.rgba", "rb").read(), dtype=np.uint8).reshape(600, 800, 4)
g = np.frombuffer(open(base + "gx.rgba", "rb").read(), dtype=np.uint8).reshape(600, 800, 4)
d = np.abs(a.astype(int) - g.astype(int)).max(axis=2)
print("diff pixels", int((d > 2).sum()))
print("agg 525-535", a[300, 525:535].tolist())
print("gx 525-535", g[300, 525:535].tolist())
print("diff 525-535", d[300, 525:535].tolist())
my = (a[:, :, 0] == 255) & (a[:, :, 1] == 255) & (a[:, :, 2] == 0) & (a[:, :, 3] == 255)
mg = (g[:, :, 0] == 159) & (g[:, :, 1] == 191)
print("masks equal", bool((my == mg).all()))
print("agg yellow", int(my.sum()), "gx 159", int(mg.sum()))
