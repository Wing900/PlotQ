"""Capture NumPy binary32 -> half finite midpoint boundaries independently."""
import hashlib
import json
from pathlib import Path
import struct
import numpy as np

root = Path(__file__).resolve().parents[1]
result = bytearray()
cases = set([0, 0x80000000, 1, 0x80000001, 0x7f7fffff, 0xff7fffff])
halves = np.arange(0x7c00, dtype=np.uint16).view(np.float16)
wide = halves.astype(np.float32)
# Adjacent finite-half midpoints are exactly representable as float32.
for left, right in zip(wide[:-1], wide[1:]):
    midpoint = np.float32((np.float64(left) + np.float64(right)) / 2)
    bits = int(midpoint.view(np.uint32))
    for delta in [-1, 0, 1]:
        for sign in [0, 0x80000000]:
            cases.add((bits + delta) | sign)
# Overflow rounding boundary has no finite half successor.
for bits in [0x477fefff, 0x477ff000, 0x477ff001, 0x47800000]:
    cases.update([bits, bits | 0x80000000])
flags = [0]
def callback(message, status):
    flags[0] |= status
with np.errstate(all='call'):
    previous = np.geterrcall()
    np.seterrcall(callback)
    try:
        for bits in sorted(cases):
            value = np.array([bits], dtype=np.uint32).view(np.float32)
            flags[0] = 0
            output = value.astype(np.float16)
            result.extend(struct.pack('<IHB', bits, int(output.view(np.uint16)[0]), flags[0]))
    finally:
        np.seterrcall(previous)
path = root / 'src-core/gx-engine/src/numeric/transcendental/half_cast_reference.bin'
path.write_bytes(result)
report = dict(numpy=np.__version__, cases=len(cases), sha256=hashlib.sha256(result).hexdigest())
(root / 'reports/native-half-storage-oracle.json').write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8', newline='\n')
print(json.dumps(report))
