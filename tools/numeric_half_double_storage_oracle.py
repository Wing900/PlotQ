"""Capture NumPy binary64 -> half finite midpoint boundaries independently."""
import hashlib
import json
from pathlib import Path
import struct
import numpy as np

root = Path(__file__).resolve().parents[1]
result = bytearray()
cases = set([0, 0x8000000000000000, 1, 0x8000000000000001, 0x7fefffffffffffff, 0xffefffffffffffff])
halves = np.arange(0x7c00, dtype=np.uint16).view(np.float16)
wide = halves.astype(np.float64)
# Adjacent finite-half midpoints are exactly representable as float64.
for left, right in zip(wide[:-1], wide[1:]):
    midpoint = np.float64((np.float64(left) + np.float64(right)) / 2)
    bits = int(midpoint.view(np.uint64))
    for delta in [-1, 0, 1]:
        for sign in [0, 0x8000000000000000]:
            cases.add((bits + delta) | sign)
# Overflow rounding boundary has no finite half successor.
boundary=int(np.float64(65520).view(np.uint64))
for bits in [boundary-1,boundary,boundary+1,0x7ff0000000000000,0x7ff0000000000001,0x7ff8123456789abc]:
    cases.update([bits,bits|0x8000000000000000])
flags = [0]
def callback(message, status):
    flags[0] |= status
with np.errstate(all='call'):
    previous = np.geterrcall()
    np.seterrcall(callback)
    try:
        for bits in sorted(cases):
            value = np.array([bits], dtype=np.uint64).view(np.float64)
            flags[0] = 0
            output = value.astype(np.float16)
            result.extend(struct.pack('<QHB', bits, int(output.view(np.uint16)[0]), flags[0]))
    finally:
        np.seterrcall(previous)
path = root / 'src-core/gx-engine/src/numeric/transcendental/half_double_cast_reference.bin'
path.write_bytes(result)
report = dict(numpy=np.__version__, cases=len(cases), sha256=hashlib.sha256(result).hexdigest())
(root / 'reports/native-half-double-storage-oracle.json').write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8', newline='\n')
print(json.dumps(report))
