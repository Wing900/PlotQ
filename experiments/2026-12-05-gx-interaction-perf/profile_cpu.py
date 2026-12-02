"""CPU call-stack attribution, separate from official lightweight frame timings."""
import argparse
import cProfile
import json
from pathlib import Path
import pstats
import sys

def main():
    p=argparse.ArgumentParser(__doc__)
    p.add_argument('--artifact',type=Path,required=True)
    p.add_argument('--output',type=Path,required=True)
    args=p.parse_args(); args.output.mkdir(parents=True,exist_ok=False)
    sys.path.insert(0,str(args.artifact.resolve()))
    import matplotlib
    matplotlib.use('module://matplotlib_gx.frontend.backend')
    from matplotlib import pyplot as plt
    from scene import create_scene
    for style in ('uniform','vector'):
        for n in (0,100000):
            scene=create_scene(n,style)
            for i in range(20): scene.update('control',i); scene.figure.canvas.draw()
            profile=cProfile.Profile(); profile.enable()
            for i in range(120): scene.update('control',i); scene.figure.canvas.draw()
            profile.disable()
            name=f'{style}-{n}'
            profile.dump_stats(str(args.output/(name+'.pstats')))
            stats=pstats.Stats(profile)
            (args.output/(name+'.json')).write_text(json.dumps([dict(file=k[0],line=k[1],function=k[2],primitive_calls=v[0],calls=v[1],self_seconds=v[2],cumulative_seconds=v[3]) for k,v in stats.stats.items()],indent=2),encoding='utf-8')
            with (args.output/(name+'.txt')).open('w',encoding='utf-8') as out:
                pstats.Stats(profile,stream=out).sort_stats('cumulative').print_stats(50)
            plt.close(scene.figure)

if __name__=='__main__': main()
