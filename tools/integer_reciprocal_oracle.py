"""Exact CPython true-division reference for shared native integer reciprocals."""
from pathlib import Path
import random
import struct

values = [0, *range(1, 130), 10**20, 10**30, 10**300, 10**1000]
for bits in (52, 53, 54, 1022, 1023, 1024, 1073, 1074, 1075, 1076):
    values.extend(2**bits + offset for offset in (-3, -1, 0, 1, 3))
rng = random.Random(85301)
values.extend(rng.getrandbits(rng.randrange(1, 1100)) or 1 for _ in range(200))
values = sorted(set(values + [-value for value in values]))
lines = ['// Independent CPython integer true division; generated without native imports.', '&[']
for value in values:
    raw = value.to_bytes(value.bit_length() // 8 + 1, 'little', signed=True)
    result = 'None' if value == 0 else f'Some({struct.unpack("<Q", struct.pack("<d", 1 / value))[0]}u64)'
    lines.append('    (&[' + ','.join(str(b) for b in raw) + '], ' + result + '),')
lines.append(']')
Path('src-core/gx-engine/src/numeric/ratio_reference.rs').write_text('\n'.join(lines)+'\n', encoding='utf-8', newline='\n')
print('captured', len(values), 'exact integer reciprocal cases')
