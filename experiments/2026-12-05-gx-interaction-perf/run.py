"""Exclusive-output E1 runner; fresh wheel, raw frames, no implicit baseline install."""
import argparse
import csv
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import subprocess
import sys
from time import perf_counter_ns, sleep
import zipfile

ROOT = Path(__file__).resolve().parents[2]

def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()

def main():
    p = argparse.ArgumentParser(__doc__)
    p.add_argument('--wheel', type=Path, required=True)
    p.add_argument('--output', type=Path, required=True)
    p.add_argument('--probe', action='store_true')
    p.add_argument('--backend', choices=('gx','agg'), default='gx')
    p.add_argument('--frames', type=int, default=240)
    p.add_argument('--batches', type=int, default=3)
    p.add_argument('--counts', type=int, nargs='+', default=[0,1000,10000,100000])
    p.add_argument('--styles',nargs='+',choices=('uniform','vector'),default=['uniform','vector'])
    p.add_argument('--actions',nargs='+',choices=('stable','control','background','color','idle'),default=['stable','control','background','color','idle'])
    args = p.parse_args()
    args.output.mkdir(parents=True, exist_ok=False)
    (args.output/'driver-snapshot').mkdir()
    for source in Path(__file__).parent.glob('*.py'):
        shutil.copy2(source,args.output/'driver-snapshot'/source.name)
    artifact = args.output/'artifact'
    with zipfile.ZipFile(args.wheel) as z:
        z.extractall(artifact)
    sys.path.insert(0,str(artifact.resolve()))
    import matplotlib
    matplotlib.use('module://matplotlib_gx.frontend.backend' if args.backend=='gx' else 'Agg')
    import numpy as np
    from matplotlib import pyplot as plt
    from PIL import Image
    from scene import create_scene, SEED
    dirty = subprocess.check_output(['git','diff','--binary','HEAD'],cwd=ROOT)
    (args.output/'dirty.patch').write_bytes(dirty)
    files = subprocess.check_output(['git','ls-files','--others','--exclude-standard'],cwd=ROOT,text=True).splitlines()
    manifest = dict(head=subprocess.check_output(['git','rev-parse','HEAD'],cwd=ROOT,text=True).strip(),
        dirty_status=subprocess.check_output(['git','status','--porcelain'],cwd=ROOT,text=True),
        dirty_diff_sha256=sha(args.output/'dirty.patch'),untracked={f:sha(ROOT/f) for f in files if (ROOT/f).is_file()},
        wheel=str(args.wheel.resolve()),wheel_sha256=sha(args.wheel),command=sys.argv,
        python=sys.version,platform=platform.platform(),numpy=np.__version__,matplotlib=matplotlib.__version__,
        seed=SEED,physical_size=[960,720],dpi=100,probe=args.probe,backend=args.backend,
        endpoint='setter-to-draw-return: async queue submit' if args.backend=='gx' else 'setter-to-draw-return: CPU raster complete',
        warmup=20,samples=args.frames,batches=args.batches,counts=args.counts,styles=args.styles,actions=args.actions,
        gpu_timestamp='NOT_MEASURED',queue_backpressure='NOT_IDENTIFIED_BY_CPU_TIMING_ALONE',
        present='NOT_MEASURED',scanout='NOT_MEASURED',numpy_internal_allocations='UNKNOWN',
        script_hashes={f.name:sha(f) for f in Path(__file__).parent.glob('*.py')})
    environment=ROOT/'output/interaction-perf-20261205-build/environment.json'
    if environment.exists(): manifest['environment']=json.loads(environment.read_text(encoding='utf-8-sig'))
    if args.backend=='gx':
        from matplotlib_gx import _native
        manifest['native_sha256']=sha(_native.__file__)
    probe = None
    if args.probe:
        from probe import Probe
        probe = Probe()
    rows=[]
    try:
        # Pixels are deliberately outside all measurement batches.
        for style in args.styles:
            for n in args.counts:
                scene=create_scene(n,style)
                for i in (0,120,239):
                    scene.update('control',i)
                    scene.figure.canvas.draw()
                    Image.fromarray(np.asarray(scene.figure.canvas.buffer_rgba())).save(args.output/f'{style}-{n}-{i}.png')
                plt.close(scene.figure)
        for batch in range(args.batches):
            for style in args.styles:
                for n in args.counts:
                    actions=list(args.actions)
                    if batch%2: actions.reverse()
                    for action in actions:
                        scene=create_scene(n,style)
                        canvas=scene.figure.canvas
                        if probe: probe.bind(scene)
                        start=perf_counter_ns(); canvas.draw(); cold=perf_counter_ns()-start
                        rows.append(dict(batch=batch,style=style,N=n,action=action,phase='cold',frame=-1,input_seq=-1,total_ns=cold))
                        for i in range(20):
                            scene.update(action,i)
                            if action!='idle': canvas.draw()
                        before_idle = dict(canvas._gx_renderer.stats()) if args.backend=='gx' else None
                        if action=='idle': sleep(.25)
                        for i in range(args.frames):
                            if probe: probe.reset()
                            before = dict(canvas._gx_collections.stats()) if args.backend=='gx' else {}
                            start=perf_counter_ns()
                            scene.update(action,i)
                            updated=perf_counter_ns()
                            if action!='idle': canvas.draw()
                            end=perf_counter_ns()
                            row=dict(batch=batch,style=style,N=n,action=action,phase='hot',frame=i,input_seq=i,
                                     total_ns=end-start,setter_ns=updated-start,draw_ns=end-updated)
                            if args.backend=='gx':
                                after=dict(canvas._gx_collections.stats())
                                row['native_admission_bytes']=after['accepted_data_bytes']-before['accepted_data_bytes']
                                row['receipt']=dict(canvas._gx_receipt) if action!='idle' else None
                            if probe: row['probe']=probe.snapshot()
                            rows.append(row)
                        if args.backend=='gx':
                            manifest['renderer']=dict(canvas._gx_renderer.stats())
                            if action=='idle':
                                manifest.setdefault('idle_checks',[]).append(dict(batch=batch,style=style,N=n,before=before_idle,after=dict(canvas._gx_renderer.stats())))
                        plt.close(scene.figure)
        manifest['status']='MEASURED_NOT_ACCEPTED'
    except BaseException as exc:
        manifest.update(status='FAILED',error=repr(exc))
        raise
    finally:
        plt.close('all')
        (args.output/'manifest.json').write_text(json.dumps(manifest,indent=2),encoding='utf-8')
        with (args.output/'frames.jsonl').open('x',encoding='utf-8') as f:
            for row in rows: f.write(json.dumps(row)+'\n')
        keys=sorted({k for row in rows for k in row})
        with (args.output/'frames.csv').open('x',newline='',encoding='utf-8') as f:
            writer=csv.DictWriter(f,fieldnames=keys); writer.writeheader()
            for row in rows:
                writer.writerow({k:json.dumps(v) if isinstance(v,dict) else v for k,v in row.items()})

if __name__=='__main__': main()
