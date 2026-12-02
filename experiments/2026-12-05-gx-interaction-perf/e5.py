"""E5 frozen labels comparison; independent baseline/candidate processes."""
import argparse
import csv
import gc
from collections import defaultdict
import hashlib
import json
from pathlib import Path
import sys
from time import perf_counter_ns, thread_time_ns

def main():
    p=argparse.ArgumentParser(__doc__)
    p.add_argument('--artifact',type=Path,required=True)
    p.add_argument('--output',type=Path,required=True)
    p.add_argument('--batch',type=int,required=True)
    p.add_argument('--probe',action='store_true')
    p.add_argument('--cold-only',action='store_true')
    p.add_argument('--cpu-clock',action='store_true')
    p.add_argument('--gc-probe',action='store_true')
    p.add_argument('--counts',type=int,nargs='+',default=[0,100000])
    p.add_argument('--modes',nargs='+',choices=('static','position','text'),default=['static','position','text'])
    args=p.parse_args(); args.output.mkdir(parents=True,exist_ok=False)
    driver_sha256=hashlib.sha256(Path(__file__).read_bytes()).hexdigest()
    scene_sha256=hashlib.sha256(Path(__file__).with_name('scene.py').read_bytes()).hexdigest()
    sys.path.insert(0,str(args.artifact.resolve()))
    import matplotlib
    matplotlib.use('module://matplotlib_gx.frontend.backend')
    import numpy as np
    from matplotlib import pyplot as plt
    from matplotlib.axis import Axis
    from matplotlib.text import Text
    from matplotlib import font_manager
    from scene import create_scene,trajectory
    counts=defaultdict(int); label=None
    if args.probe:
        for cls,name in ((Axis,'_update_ticks'),(Text,'_get_layout')):
            method=getattr(cls,name)
            def wrap(original,key):
                def measured(obj,*a,**kw):
                    start=perf_counter_ns()
                    try: return original(obj,*a,**kw)
                    finally:
                        group='dynamic' if obj is label else 'static'
                        counts[group+'.'+key+'.calls']+=1
                        counts[group+'.'+key+'.ns']+=perf_counter_ns()-start
                return measured
            setattr(cls,name,wrap(method,name))
        original_findfont=font_manager.findfont
        def findfont(*a,**kw):
            counts['frame.font_lookup.calls']+=1
            return original_findfont(*a,**kw)
        font_manager.findfont=findfont
    gc_events=[]; gc_started={}
    def gc_callback(phase,info):
        generation=info['generation']
        if phase=='start': gc_started[generation]=perf_counter_ns()
        elif generation in gc_started:
            gc_events.append(dict(start_ns=gc_started.pop(generation),end_ns=perf_counter_ns(),generation=generation,collected=info['collected']))
    if args.gc_probe: gc.callbacks.append(gc_callback)
    rows=[]; cold=[]; modes=list(args.modes)
    if args.batch%2: modes.reverse()
    try:
        for n in args.counts:
            for mode in modes:
                scene=create_scene(n,'uniform'); canvas=scene.figure.canvas
                label=scene.axes.text(.82,.54,'x=0.820',fontsize=10)
                started=perf_counter_ns(); canvas.draw()
                cold.append(dict(batch=args.batch,N=n,mode=mode,total_ns=perf_counter_ns()-started))
                if args.cold_only:
                    plt.close(scene.figure)
                    continue
                points=trajectory()
                for i in range(260):
                    point=points[i]; counts.clear()
                    previous=dict(canvas._gx_receipt)
                    cpu_start=thread_time_ns() if args.cpu_clock else None
                    gc_index=len(gc_events)
                    started=perf_counter_ns()
                    scene.control.set_offsets([point])
                    if mode!='static': label.set_position((point[0],point[1]+.04))
                    if mode=='text': label.set_text(f'x={point[0]:.3f}')
                    canvas.draw(); ended=perf_counter_ns()
                    cpu_elapsed=thread_time_ns()-cpu_start if args.cpu_clock else None
                    if i>=20:
                        delta={k.removesuffix('_cumulative'):v-previous[k] for k,v in canvas._gx_receipt.items() if k.endswith('_cumulative')}
                        gc_pause=sum(e['end_ns']-e['start_ns'] for e in gc_events[gc_index:])
                        rows.append(dict(batch=args.batch,N=n,mode=mode,frame=i-20,total_ns=ended-started,thread_cpu_ns=cpu_elapsed,gc_ns=gc_pause if args.gc_probe else None,receipt=dict(canvas._gx_receipt),native_delta=delta,probe=dict(counts)))
                plt.close(scene.figure)
        status='MEASURED_NOT_ACCEPTED'
    finally:
        plt.close('all')
        if args.gc_probe: gc.callbacks.remove(gc_callback)
        (args.output/'gc-events.json').write_text(json.dumps(gc_events,indent=2),encoding='utf-8')
        (args.output/'frames.jsonl').write_text(''.join(json.dumps(r)+'\n' for r in rows),encoding='utf-8')
        (args.output/'cold.json').write_text(json.dumps(cold,indent=2),encoding='utf-8')
        with (args.output/'frames.csv').open('w',newline='',encoding='utf-8') as stream:
            writer=csv.DictWriter(stream,fieldnames=list(rows[0]) if rows else ['status']); writer.writeheader()
            for row in rows: writer.writerow({k:json.dumps(v) if isinstance(v,dict) else v for k,v in row.items()})
    from matplotlib_gx import _native
    (args.output/'manifest.json').write_text(json.dumps(dict(status=status,command=sys.argv,probe=args.probe,cpu_clock=args.cpu_clock,driver_sha256=driver_sha256,scene_sha256=scene_sha256,seed=20261205,physical_size=[960,720],dpi=100,msaa=4,baseline_provenance='output/interaction-perf-e1-original/manifest.json',environment='output/interaction-perf-20261205-build/environment.json',artifact=str(args.artifact.resolve()),native_sha256=hashlib.sha256(Path(_native.__file__).read_bytes()).hexdigest(),samples=len(rows),cold_samples=len(cold),cold_only=args.cold_only,endpoint='setter to async submit return',scene='E5-v1: uniform N=0/100k; fixed/follow-position/follow-numeric-text; 20 warmup,240samples',atlas_upload='ONLY_AVAILABLE_IN_DIAGNOSTIC_NATIVE_RECEIPTS'),indent=2),encoding='utf-8')

if __name__=='__main__': main()
