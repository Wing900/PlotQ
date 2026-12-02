"""Frozen M5 cold/stable/view/data CPU endpoints, three complete rounds."""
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
    parser.add_argument('--rounds', type=int, choices=(1, 3), default=3,
                        help='One round permits process-isolated paired measurements')
    args = parser.parse_args()
    if args.output.exists():
        parser.error('preserve previous evidence')
    import matplotlib
    matplotlib.use('module://matplotlib_gx.frontend.backend' if args.backend == 'gx' else 'Agg')
    import numpy as np
    from matplotlib import pyplot as plt
    root = Path(__file__).resolve().parents[1]
    sys.path.insert(0, str(root/'examples'))
    from interactive_math.logarithmic import create_scene
    report = dict(card='math-m5-log-v1', backend=args.backend, rows=[],
                  endpoint='setter-through-submit' if args.backend == 'gx' else 'setter-through-cpu-raster',
                  gpu_completion='NOT_MEASURED', present='NOT_MEASURED',
                  rounds_per_process=args.rounds,
                  scene_sha256=hashlib.sha256((root/'examples/interactive_math/logarithmic.py').read_bytes()).hexdigest())
    if args.backend == 'gx':
        from matplotlib_gx import _native
        report['native_sha256'] = hashlib.sha256(Path(_native.__file__).read_bytes()).hexdigest()
    try:
        for round_index in range(args.rounds):
            scene = create_scene()
            for phase, count in (('cold', 1), ('stable', 60), ('view', 60), ('data', 120)):
                for i in range(count):
                    start = perf_counter_ns()
                    if phase == 'view':
                        factor = 1 + .2*np.sin(i*np.pi/30)
                        scene.axes.set_xlim(.8*factor, 1250*factor)
                    elif phase == 'data':
                        scene.set_exponent(.45 + .05*np.sin(i*np.pi/60))
                    evaluated = perf_counter_ns()
                    scene.figure.canvas.draw()
                    end = perf_counter_ns()
                    report['rows'].append(dict(round=round_index, phase=phase, index=i,
                        total_ns=end-start, evaluate_ns=evaluated-start, draw_ns=end-evaluated,
                        receipt=getattr(scene.figure.canvas, '_gx_receipt', None)))
            plt.close(scene.figure)
        report['summary'] = {}
        for phase in ('cold', 'stable', 'view', 'data'):
            values = np.array([r['total_ns']/1e6 for r in report['rows'] if r['phase']==phase])
            report['summary'][phase] = dict(count=len(values), over_budget=int(np.sum(values>1000/60)),
                **{f'p{p}_ms': float(np.percentile(values,p)) for p in (50,95,99)})
        report['status'] = 'MEASURED_NOT_ACCEPTED'
    except BaseException as error:
        report.update(status='FAILED', error=repr(error)); raise
    finally:
        plt.close('all')
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(json.dumps(report,indent=2),encoding='utf-8')


if __name__ == '__main__':
    main()
