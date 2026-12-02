"""Compare two independently rendered Quiver matrices without image tolerance."""
import argparse
import hashlib
import json
from pathlib import Path
import numpy as np


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('native', type=Path)
    parser.add_argument('reference', type=Path)
    parser.add_argument('output', type=Path)
    args = parser.parse_args()
    native = json.loads((args.native / 'manifest.json').read_text())
    reference = json.loads((args.reference / 'manifest.json').read_text())
    assert native['binary_sha256'] == reference['binary_sha256']
    assert native['reference_sha256'] == reference['reference_sha256']
    assert len(native['frames']) == len(reference['frames']) == 36
    frames = []
    for left, right in zip(native['frames'], reference['frames']):
        assert left['file'] == right['file']
        a = np.load(args.native / left['file'])
        b = np.load(args.reference / right['file'])
        assert a.shape == b.shape
        assert hashlib.sha256(a.tobytes()).hexdigest() == left['sha256']
        assert hashlib.sha256(b.tobytes()).hexdigest() == right['sha256']
        delta = np.abs(a.astype(np.int16) - b.astype(np.int16))
        frames.append(dict(file=left['file'], native_sha256=left['sha256'],
                           reference_sha256=right['sha256'], shape=list(a.shape),
                           different_channels=int(np.count_nonzero(delta)),
                           max_difference=int(delta.max())))
    result = dict(binary_sha256=native['binary_sha256'],
                  reference_adapter_sha256=native['reference_sha256'],
                  frames=frames, identical=sum(row['different_channels'] == 0 for row in frames))
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(result, indent=2) + '\n', encoding='utf-8', newline='\n')
    print(f"Quiver pixel identity: {result['identical']}/{len(frames)}")
    assert result['identical'] == len(frames)


if __name__ == '__main__':
    main()
