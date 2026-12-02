"""Diagnose cross-round M5 CPU/GC state; never an acceptance benchmark."""
import argparse
import cProfile
import gc
import json
from pathlib import Path
import pstats
import sys
from time import perf_counter_ns,thread_time_ns


def main():
    parser=argparse.ArgumentParser(__doc__)
    parser.add_argument('--output',type=Path,required=True)
    parser.add_argument('--collect',action='store_true')
    parser.add_argument('--profile-third',action='store_true')
    args=parser.parse_args()
    args.output.mkdir(parents=True,exist_ok=False)
    sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'examples'))
    import matplotlib
    matplotlib.use('module://matplotlib_gx.frontend.backend')
    import numpy as np
    from matplotlib import pyplot as plt
    from interactive_math.logarithmic import create_scene
    report=dict(diagnostic_only=True,collect_between_rounds=args.collect,profile_third=args.profile_third,rows=[],gc=[])
    current={}
    starts={}
    def collection(phase,info):
        gen=info['generation']
        if phase=='start': starts[gen]=perf_counter_ns()
        else: report['gc'].append(dict(**current,generation=gen,elapsed_ns=perf_counter_ns()-starts[gen],collected=info['collected']))
    gc.callbacks.append(collection)
    profiler=cProfile.Profile()
    try:
        for trial in range(3):
            if args.collect: gc.collect()
            scene=create_scene()
            for phase,count in [('cold',1),('stable',60),('view',60),('data',120)]:
                if args.profile_third and trial==2 and phase=='view': profiler.enable()
                for i in range(count):
                    current.update(trial=trial,phase=phase,index=i)
                    wall,cpu=perf_counter_ns(),thread_time_ns()
                    if phase=='view':
                        factor=1+.2*np.sin(i*np.pi/30)
                        scene.axes.set_xlim(.8*factor,1250*factor)
                    elif phase=='data':scene.set_exponent(.45+.05*np.sin(i*np.pi/60))
                    scene.figure.canvas.draw()
                    report['rows'].append(dict(**current,wall_ns=perf_counter_ns()-wall,cpu_ns=thread_time_ns()-cpu,receipt=scene.figure.canvas._gx_receipt))
                if args.profile_third and trial==2 and phase=='view':profiler.disable()
            plt.close(scene.figure)
            del scene
        if args.profile_third:
            profiler.dump_stats(args.output/'third.pstats')
            with (args.output/'third.txt').open('w',encoding='utf-8') as stream:
                pstats.Stats(profiler,stream=stream).sort_stats('cumulative').print_stats(60)
                pstats.Stats(profiler,stream=stream).sort_stats('tottime').print_stats(40)
    finally:
        gc.callbacks.remove(collection)
        plt.close('all')
        (args.output/'diagnostic.json').write_text(json.dumps(report,indent=2),encoding='utf-8')


if __name__=='__main__':main()
