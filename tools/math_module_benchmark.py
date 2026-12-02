"""Three-round M3/M4 gallery replay with separate official-solver/draw costs."""
import argparse
import hashlib
import json
from pathlib import Path
import sys
from time import perf_counter_ns


def main():
    parser = argparse.ArgumentParser(__doc__)
    parser.add_argument('--backend', choices=('gx', 'agg'), required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    if args.output.exists():
        parser.error('preserve existing evidence; choose a fresh output')
    import matplotlib
    matplotlib.use('module://matplotlib_gx.frontend.backend' if args.backend == 'gx' else 'Agg')
    import numpy as np
    from matplotlib import pyplot as plt
    root = Path(__file__).resolve().parents[1]
    sys.path.insert(0, str(root / 'examples'))
    from interactive_math import fields, statistics
    report = dict(card='math-gallery-v1', backend=args.backend, rounds=3,
                  endpoint='setter-through-submit' if args.backend == 'gx' else 'setter-through-cpu-raster',
                  gpu_completion='NOT_MEASURED', present='NOT_MEASURED', rows=[],
                  scene_sha256={m: hashlib.sha256((root / f'examples/interactive_math/{m}.py').read_bytes()).hexdigest()
                                for m in ('fields', 'statistics')})
    if args.backend == 'gx':
        from matplotlib_gx import _native
        report['native_sha256'] = hashlib.sha256(Path(_native.__file__).read_bytes()).hexdigest()
    try:
        for module in (statistics, fields):
            for round_index in range(3):
                scene = module.create_scene()
                for phase, count in (('cold', 1), ('stable', 30), ('view', 10), ('update', 10)):
                    for index in range(count):
                        start = perf_counter_ns()
                        solver = None
                        if phase == 'view':
                            if module is fields:
                                scene.axes[1, 0].set_xlim((-2, 2) if index % 2 else (2, -2))
                            else:
                                scene.set_view(-4 + index * .1, 4 - index * .1)
                        elif phase == 'update':
                            if module is fields:
                                solver = scene.update(index * .2)
                            else:
                                solver = dict(statistics_ns=scene.set_samples(
                                    np.random.default_rng(704 + index).normal(size=512)))
                        prepared = perf_counter_ns()
                        scene.figure.canvas.draw()
                        end = perf_counter_ns()
                        report['rows'].append(dict(module=module.__name__, round=round_index,
                            phase=phase, index=index, total_ns=end-start,
                            solver=solver, evaluate_ns=prepared-start, draw_ns=end-prepared,
                            receipt=getattr(scene.figure.canvas, '_gx_receipt', None)))
                plt.close(scene.figure)
        report['summary'] = {}
        for module in ('statistics', 'fields'):
            for phase in ('cold', 'stable', 'view', 'update'):
                rows = [r for r in report['rows'] if r['module'].endswith(module) and r['phase'] == phase]
                report['summary'][module + '-' + phase] = {
                    key: dict(count=len(rows), **{f'p{p}_ms': float(np.percentile([r[key]/1e6 for r in rows], p))
                                                 for p in (50, 95, 99)})
                    for key in ('total_ns', 'evaluate_ns', 'draw_ns')}
        report['status'] = 'MEASURED_NOT_ACCEPTED'
    except BaseException as error:
        report.update(status='FAILED', error=repr(error))
        raise
    finally:
        plt.close('all')
        args.output.parent.mkdir(parents=True, exist_ok=True)
        with args.output.open('x', encoding='utf-8') as stream:
            json.dump(report, stream, indent=2, allow_nan=False)


if __name__ == '__main__':
    main()
