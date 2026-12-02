"""M6/M5 frontend attribution; profiling results are not performance acceptance."""
import argparse
import cProfile
import pstats
from pathlib import Path
import sys
import json
from time import perf_counter_ns, thread_time_ns


def main():
    parser=argparse.ArgumentParser(__doc__)
    parser.add_argument('--output',type=Path,required=True)
    args=parser.parse_args()
    args.output.mkdir(parents=True,exist_ok=False)
    sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'examples'))
    import matplotlib
    matplotlib.use('module://matplotlib_gx.frontend.backend')
    from matplotlib import pyplot as plt
    from interactive_math.logarithmic import create_scene
    scene=create_scene()
    scene.figure.canvas.draw()
    profiler=cProfile.Profile()
    rows=[]
    try:
        profiler.enable()
        for i in range(30):
            wall, cpu = perf_counter_ns(), thread_time_ns()
            scene.axes.set_xlim(.8*(1+i*.002),1250*(1+i*.002))
            scene.figure.canvas.draw()
            rows.append(dict(wall_ns=perf_counter_ns()-wall,thread_ns=thread_time_ns()-cpu,
                             receipt=scene.figure.canvas._gx_receipt))
        profiler.disable()
        profiler.dump_stats(args.output/'cpu.pstats')
        with (args.output/'cpu.txt').open('w',encoding='utf-8') as stream:
            pstats.Stats(profiler,stream=stream).sort_stats('cumulative').print_stats(60)
            pstats.Stats(profiler,stream=stream).sort_stats('tottime').print_stats(40)
        (args.output/'thread-time.json').write_text(json.dumps(rows,indent=2),encoding='utf-8')
    finally:
        plt.close('all')


if __name__=='__main__':main()
