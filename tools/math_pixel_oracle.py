"""Compare scalar colour interiors against separately rendered official Agg."""
import argparse
import json
from pathlib import Path
import numpy as np
from PIL import Image


def main():
    parser = argparse.ArgumentParser(__doc__)
    parser.add_argument('--reference', type=Path, required=True)
    parser.add_argument('--candidate', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    if args.output.exists():
        parser.error('preserve existing evidence')
    results = {}
    for name in ('fields', 'fields-update', 'fields-reverse-resize'):
        reference = np.asarray(Image.open(args.reference / (name + '.png')).convert('RGB'), dtype=np.int16)
        candidate = np.asarray(Image.open(args.candidate / (name + '.png')).convert('RGB'), dtype=np.int16)
        assert reference.shape == candidate.shape
        interior = np.ones(reference.shape[:2], dtype=bool)
        for delta in ((-2, 0), (2, 0), (0, -2), (0, 2)):
            interior &= np.all(reference == np.roll(reference, delta, (0, 1)), axis=2)
        row = np.indices(interior.shape)[0]
        interior &= (np.ptp(reference, axis=2) > 30) & (row > int(.13*len(row))) & (row < int(.46*len(row)))
        difference = np.abs(reference-candidate).max(axis=2)[interior]
        assert len(difference) > 30000, 'oracle must cover scalar/contour colour interiors'
        results[name] = dict(pixels=len(difference), maximum_channel_error=int(difference.max()),
                             p99_channel_error=float(np.percentile(difference, 99)),
                             nonzero=int(np.count_nonzero(difference)))
    args.output.write_text(json.dumps(results, indent=2), encoding='utf-8')
    assert all(r['maximum_channel_error'] == 0 for r in results.values()), results
    print('Scalar colour interiors exactly match Agg; edge AA and font pixels excluded.')


if __name__ == '__main__':
    main()
