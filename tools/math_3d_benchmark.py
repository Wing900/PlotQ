"""Frozen M6 v1 geometry/camera workloads; complete samples, no readback."""
import argparse
import hashlib
import json
from pathlib import Path
import sys
from time import perf_counter_ns


def main():
    parser = argparse.ArgumentParser(__doc__)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--scene', choices=('all', 'helix', 'surface'), default='all')
    args = parser.parse_args()
    if args.output.exists(): parser.error('retain old evidence; choose a new path')
    sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'examples'))
    import numpy as np
    import matplotlib
    from math_3d_helix_window import create_scene as helix
    from math_3d_surface_window import create_scene as surface
    from matplotlib import pyplot as plt
    from matplotlib_gx import _native
    report = dict(card='math-m6-v1', endpoint='Setter-through-submit',
        gpu_completion='NOT_MEASURED', present_scanout='NOT_MEASURED',
        python=sys.version, matplotlib=matplotlib.__version__, numpy=np.__version__,
        native_sha256=hashlib.sha256(Path(_native.__file__).read_bytes()).hexdigest(),
        selected_scene=args.scene, rows=[])
    scenes = [(name, create) for name, create in [('helix',helix),('surface',surface)]
              if args.scene in ('all', name)]
    try:
        for name, create in scenes:
            for trial in range(3):
                fig,ax,update = create()
                for phase,count in [('cold',1),('stable',60),('view',60),('data',120)]:
                    for i in range(count):
                        start = perf_counter_ns()
                        if phase == 'view': ax.view_init(25+10*np.sin(i/10),-60+i*2)
                        elif phase == 'data': update(i*.02)
                        evaluated = perf_counter_ns()
                        fig.canvas.draw()
                        end = perf_counter_ns()
                        receipt = fig.canvas._gx_receipt
                        if phase in ('stable','view'):
                            assert receipt['geometry_upload_bytes'] == 0, receipt
                        report['rows'].append(dict(scene=name,trial=trial,phase=phase,index=i,total_ns=end-start,evaluate_ns=evaluated-start,draw_ns=end-evaluated,receipt=receipt))
                assert fig.canvas._gx_renderer.stats()['readback_count'] == 0
                report['hardware'] = fig.canvas._gx_renderer.stats()
                plt.close(fig)
        report['summary'] = {}
        for name, _ in scenes:
            report['summary'][name] = {}
            for phase in ('cold','stable','view','data'):
                values = np.array([r['total_ns']/1e6 for r in report['rows'] if r['scene']==name and r['phase']==phase])
                report['summary'][name][phase] = dict(count=len(values),over_budget=int((values>1000/60).sum()),**{f'p{p}_ms':float(np.percentile(values,p)) for p in (50,95,99)})
        report['status'] = 'MEASURED'
    except BaseException as error:
        report.update(status='FAILED',error=repr(error)); raise
    finally:
        plt.close('all')
        args.output.parent.mkdir(parents=True,exist_ok=True)
        args.output.write_text(json.dumps(report,indent=2),encoding='utf-8')


if __name__ == '__main__': main()
