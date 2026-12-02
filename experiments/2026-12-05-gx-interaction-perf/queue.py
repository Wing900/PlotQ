"""Separate E0 queue-completion diagnosis; ordinary draws never gain a wait."""
import argparse
import csv
import hashlib
import json
from pathlib import Path
import sys
from time import perf_counter_ns,thread_time_ns

def main():
    p=argparse.ArgumentParser(__doc__); p.add_argument('--artifact',type=Path,required=True); p.add_argument('--output',type=Path,required=True)
    args=p.parse_args(); args.output.mkdir(parents=True,exist_ok=False); sys.path.insert(0,str(args.artifact.resolve()))
    import matplotlib
    matplotlib.use('module://matplotlib_gx.frontend.backend')
    from matplotlib import pyplot as plt
    from matplotlib_gx import _native
    from scene import create_scene,trajectory
    rows=[]; failures=[]; inputs=trajectory()
    try:
        for batch in range(3):
            policies=['async','completion'] if batch%2==0 else ['completion','async']
            for style in ('uniform','vector'):
                for n in (0,100000):
                    for policy in policies:
                        scene=create_scene(n,style); canvas=scene.figure.canvas
                        for i in range(-1,260):
                            phase='cold' if i<0 else 'warmup' if i<20 else 'hot'
                            point=inputs[i:i+1] if i>=0 else None
                            before=canvas._gx_renderer.stats()
                            cpu_start=thread_time_ns(); start=perf_counter_ns()
                            try:
                                if i>=0: scene.control.set_offsets(point)
                                setter_end=perf_counter_ns(); canvas.draw(); submitted=perf_counter_ns()
                                if policy=='completion': canvas._gx_renderer.diagnostic_wait()
                                completed=perf_counter_ns(); cpu_ns=thread_time_ns()-cpu_start
                                after=canvas._gx_renderer.stats()
                                rows.append(dict(batch=batch,style=style,N=n,policy=policy,phase=phase,frame=i,input_seq=i,status='SUBMITTED',setter_ns=setter_end-start,submit_ns=submitted-start,completion_ns=completed-start if policy=='completion' else None,wait_ns=completed-submitted if policy=='completion' else None,thread_cpu_ns=cpu_ns,retained_before=before.get('text_retained_submissions'),retained_after=after.get('text_retained_submissions'),pinned_glyph_keys=after.get('text_pinned_glyph_keys'),receipt=dict(canvas._gx_receipt)))
                            except RuntimeError as error:
                                row=dict(batch=batch,style=style,N=n,policy=policy,phase=phase,frame=i,input_seq=i,status='FAILED',elapsed_ns=perf_counter_ns()-start,error=str(error),retained_before=before.get('text_retained_submissions'),retained_after=canvas._gx_renderer.stats().get('text_retained_submissions'))
                                rows.append(row); failures.append(row)
                                if 'GPU Figure busy' not in str(error): raise
                                break
                        assert canvas._gx_renderer.stats()['readback_count']==0
                        plt.close(scene.figure)
    finally:
        plt.close('all')
        (args.output/'frames.jsonl').write_text(''.join(json.dumps(r)+'\n' for r in rows),encoding='utf-8')
        keys=sorted({k for r in rows for k in r})
        with (args.output/'frames.csv').open('w',newline='',encoding='utf-8') as stream:
            writer=csv.DictWriter(stream,fieldnames=keys); writer.writeheader()
            for row in rows: writer.writerow({k:json.dumps(v) if isinstance(v,dict) else v for k,v in row.items()})
        (args.output/'manifest.json').write_text(json.dumps(dict(command=sys.argv,failures=failures,samples=len(rows),native_sha256=hashlib.sha256(Path(_native.__file__).read_bytes()).hexdigest(),endpoint='official control.set_offsets entry to draw return; optional same-policy queue completion',seed=20261205,size=[960,720],dpi=100,msaa=4,gpu_timestamp='NOT_MEASURED; existing stamped probe does not cover full Figure',present='NOT_MEASURED',scanout='NOT_MEASURED',retained_counter='Atlas pins, may include completed callbacks not recycled until next draw',status='DIAGNOSTIC_WITH_FAILURES' if failures else 'DIAGNOSTIC_COMPLETED'),indent=2),encoding='utf-8')

if __name__=='__main__': main()
