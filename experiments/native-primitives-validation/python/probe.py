import numpy as np

base = "output/2026-11-17/native-primitives-validation-01/correctness/image-scalar-upper/"
a = np.frombuffer(open(base + "agg.rgba", "rb").read(), dtype=np.uint8).reshape(600, 800, 4)
g = np.frombuffer(open(base + "gx.rgba", "rb").read(), dtype=np.uint8).reshape(600, 800, 4)
print("agg raw", a[300, 531])
print("gx raw", g[300, 531])
m = (a[:, :, 3] > 128) & ~(g[:, :, 3] > 128)
print("mask row300 cols", np.nonzero(m[300])[0][:20])
print("mask row300 count", int(m[300].sum()))
print("agg at mask idx", a[300, np.nonzero(m[300])[0][:3]])
print("gx at mask idx", g[300, np.nonzero(m[300])[0][:3]])
print("agg alpha row300 525-540", a[300, 525:540, 3])
print("gx alpha row300 525-540", g[300, 525:540, 3])
print("agg rgb row300 525-540", a[300, 525:540, 0])
print("gx rgb row300 525-540", g[300, 525:540, 0])
