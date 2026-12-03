"""One float line with visible axes/text: CPU draw latency and Python call audit.

This diagnostic uses offscreen range changes matching pan/zoom inputs. It does
not measure window input-to-display or GPU completion latency.
"""
import argparse
import cProfile
import hashlib
import json
import pstats
import time
from pathlib import Path
import numpy as np
import matplotlib
from matplotlib.figure import Figure
from matplotlib_gx.frontend.backend import FigureCanvasGX
from matplotlib_gx import _native


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output',type=Path,required=True)
    parser.add_argument('--frames',type=int,default=60)
    args=parser.parse_args()
    args.output.mkdir(parents=True,exist_ok=True)
    figure=Figure(figsize=(8,6),dpi=100)
    canvas=FigureCanvasGX(figure)
    ax=figure.add_subplot()
    x=np.linspace(0.,100.,100000)
    ax.plot(x,np.sin(x),linewidth=1.)
    ax.set(xlim=(0.,100.),ylim=(-1.2,1.2),xlabel='Time',ylabel='Value',title='Float interaction')
    start=time.perf_counter_ns();canvas.draw();cold=(time.perf_counter_ns()-start)/1e6
    canvas.buffer_rgba()
    rows={}
    def update(mode,i):
        if mode=='pan':
            offset=(i%20)*.1
            ax.set_xlim(offset,100.+offset)
        elif mode=='zoom':
            width=80.+(i%20)
            ax.set_xlim(50.-width/2,50.+width/2)
    for mode in ['stable','pan','zoom']:
        samples=[];prepare=[];native=[]
        for i in range(args.frames+5):
            start=time.perf_counter_ns()
            update(mode,i);canvas.draw()
            elapsed=(time.perf_counter_ns()-start)/1e6
            if i>=5:
                samples.append(elapsed)
                prepare.append(canvas._gx_receipt.get('frontend_prepare_ns',0)/1e6)
                native.append(canvas._gx_receipt.get('native_draw_ns',0)/1e6)
        np.save(args.output/(mode+'.npy'),np.asarray(canvas.buffer_rgba()))
        profile=cProfile.Profile();profile.enable()
        update(mode,123);canvas.draw()
        profile.disable();profile.dump_stats(str(args.output/(mode+'.prof')))
        calls=[]
        for (file,line,name),(primitive,total,own,cumulative,_) in pstats.Stats(profile).stats.items():
            if 'matplotlib' in file.replace('\\','/'):
                calls.append(dict(file=file,line=line,name=name,calls=total,own_ms=own*1000,cumulative_ms=cumulative*1000))
        calls.sort(key=lambda row:row['cumulative_ms'],reverse=True)
        rows[mode]=dict(cpu_ms=dict(p50=float(np.median(samples)),p95=float(np.percentile(samples,95)),max=max(samples)),
                        prepare_p50_ms=float(np.median(prepare)),native_p50_ms=float(np.median(native)),samples_ms=samples,python_calls=calls)
    result=dict(endpoint='setter plus CPU canvas.draw return; excludes readback, GPU completion and window display',
                points=len(x),size=[800,600],frames=args.frames,cold_cpu_ms=cold,
                matplotlib=matplotlib.__version__,native=_native.__file__,
                native_sha256=hashlib.sha256(Path(_native.__file__).read_bytes()).hexdigest(),rows=rows)
    (args.output/'result.json').write_text(json.dumps(result,indent=2)+'\n',encoding='utf-8')
    print(json.dumps({name:row['cpu_ms'] for name,row in rows.items()}))


if __name__=='__main__':main()
