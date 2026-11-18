import numpy as np

base = "output/2026-11-17/native-primitives-validation-01/correctness/image-scalar-upper/"
a = np.frombuffer(open(base + "agg.rgba", "rb").read(), dtype=np.uint8).reshape(600, 800, 4)
g = np.frombuffer(open(base + "gx.rgba", "rb").read(), dtype=np.uint8).reshape(600, 800, 4)
print("gx row300 520-700 unique:", np.unique(g[300, 520:700], axis=0))
print("agg row300 520-700 unique:", np.unique(a[300, 520:700], axis=0))
print("gx col530 rows 100-500 unique:", np.unique(g[100:500, 530], axis=0))
print("agg col530 rows 100-500 unique:", np.unique(a[100:500, 530], axis=0))
print("gx 159 count:", int(((g[:, :, 0] == 159) & (g[:, :, 1] == 191)).sum()))
print("agg yellow count:", int(((a[:, :, 0] == 255) & (a[:, :, 1] == 255) & (a[:, :, 2] == 0)).sum()))
