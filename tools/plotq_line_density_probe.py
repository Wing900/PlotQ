"""Diagnostic only: compare full noisy lines with per-bucket endpoint/extrema samples.

Offline reduction is not a production LOD implementation. Original data stays intact.
"""
import argparse
import json
import os
from pathlib import Path
import time
from types import SimpleNamespace

import numpy as np
from PIL import Image, ImageFilter

from gx_interactive_diagnose import main as diagnose
from interactive_agg_compare import Worker, dpi_aware, sha256, view


def main(args):
    dpi_aware()
    args.output.mkdir(parents=True, exist_ok=False)
    original = np.fromfile(args.data, dtype='<f8').reshape(5, 200000, 2)
    started = time.perf_counter_ns()
    buckets = original.reshape(5, 5000, 40, 2)
    y = buckets[:, :, :, 1]
    indices = np.sort(np.stack([np.zeros_like(y.argmin(2)), y.argmin(2),
                               y.argmax(2), np.full_like(y.argmin(2), 39)], axis=2), axis=2)
    reduced = np.take_along_axis(buckets, indices[:, :, :, None], axis=2).reshape(5, 20000, 2)
    preprocessing_ns = time.perf_counter_ns()-started
    reduced_path = args.output / 'endpoint-minmax-100000.bin'
    reduced.astype('<f8').tofile(reduced_path)
    report = dict(method='5000 equal-x buckets/line; first/min/max/last in original order; duplicate indices retained',
                  original_points=1000000, reduced_points=100000, bucket_points=40,
                  preprocessing_ns=preprocessing_ns, preprocessing_timed='extrema, index sorting and gather; excludes file IO',
                  source_sha256=sha256(__file__), native_sha256=sha256(args.gx),
                  original_sha256=sha256(args.data), reduced_sha256=sha256(reduced_path))
    for tag, data, points in [('full', args.data, 1000000), ('reduced', reduced_path, 100000)]:
        diagnose(SimpleNamespace(output=args.output / tag, data=data, gx=args.gx, points=points,
                                 msaa=4, width=1200, height=800, batches=2, samples=120))
        os.environ.update(GX_BENCH_WIDTH='1200', GX_BENCH_HEIGHT='800', GX_BENCH_MSAA='4')
        worker = Worker([str(args.gx), str(data), str(points)], args.output / f'{tag}-snapshot.log')
        try:
            worker.response()
            worker.request('VIEW 0 ' + ' '.join(map(str, view(0, 120))))
            raw = args.output / f'{tag}.rgba'
            worker.request(f'SNAPSHOT {raw}')
            pixels = np.fromfile(raw, dtype=np.uint8).reshape(800, 1200, 4)
            Image.fromarray(pixels).save(args.output / f'{tag}.png')
        finally:
            worker.close()
    full = np.array(Image.open(args.output / 'full.png'))[:, :, :3].astype(np.int16)
    reduced = np.array(Image.open(args.output / 'reduced.png'))[:, :, :3].astype(np.int16)
    mask_full = np.max(255-full, axis=2) > 16
    mask_reduced = np.max(255-reduced, axis=2) > 16
    expanded = np.array(Image.fromarray(mask_reduced.astype(np.uint8)*255).filter(ImageFilter.MaxFilter(3))) > 0
    report.update(rgb_mean_absolute_error=float(np.abs(full-reduced).mean()),
                  pixels_max_channel_error_gt16_percent=float(100*np.mean(np.max(np.abs(full-reduced),axis=2)>16)),
                  full_ink_pixels_outside_reduced_one_pixel_neighborhood_percent=float(100*np.sum(mask_full & ~expanded)/np.sum(mask_full)),
                  quality_scope='one fixed view only; no exact image equivalence claim')
    (args.output / 'density.json').write_text(json.dumps(report, indent=2), encoding='utf-8')
    print(json.dumps(report, indent=2), flush=True)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(__doc__)
    parser.add_argument('--gx', type=Path, required=True)
    parser.add_argument('--data', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    main(parser.parse_args())
