"""Summarize every fixed case, retaining incomplete/failed runs."""
import json
from pathlib import Path
import numpy as np
root=Path(__file__).resolve().parents[2]
out=root/'output/layout-revalidation-v1'
ledger=json.loads((out/'ledger.json').read_text())
rows=[]
for item in ledger:
    path=out/item['name']/'frames.jsonl'
    frames=[json.loads(line) for line in path.read_text().splitlines()] if path.exists() else []
    row=dict(item,samples=len(frames))
    for phase,key in [('total','total_ns'),('prepare','frontend_prepare_ns'),('native','native_draw_ns')]:
        values=[(r[key] if key=='total_ns' else r['receipt'][key])/1e6 for r in frames]
        row[phase]={f'p{q}':float(np.percentile(values,q)) for q in (50,95,99)} if values else None
    if item['returncode']:
        row['failure_log']=(out/(item['name']+'.log')).read_text()
    rows.append(row)
pairs=[]
for n in (0,100000):
    for mode in ('static','position','text'):
        selected=[r for r in rows if r['N']==n and r['mode']==mode]
        a=sorted([r for r in selected if r['build']=='A'],key=lambda r:r['batch'])
        b=sorted([r for r in selected if r['build']=='B'],key=lambda r:r['batch'])
        if len(a)!=3 or len(b)!=3 or any(r['returncode'] or r['samples']!=240 for r in a+b):
            pairs.append(dict(N=n,mode=mode,status='INCOMPLETE_OR_FAILED')); continue
        av=[r['total']['p95'] for r in a]; bv=[r['total']['p95'] for r in b]
        differences=[y-x for x,y in zip(av,bv)]
        gain=float(np.median(av)-np.median(bv))
        noise=max(max(av)-min(av),max(bv)-min(bv))
        pairs.append(dict(N=n,mode=mode,A_p95=av,B_p95=bv,percent=[100*(y/x-1) for x,y in zip(av,bv)],median_gain_ms=gain,batch_range_ms=noise,gate=all(y<x*.9 for x,y in zip(av,bv)) and gain>noise))
result=dict(completed_processes=len(rows),planned_processes=36,failures=sum(r['returncode']!=0 for r in rows),pairs=pairs,runs=rows)
(out/'summary.json').write_text(json.dumps(result,indent=2),encoding='utf-8')
print(json.dumps({k:v for k,v in result.items() if k!='runs'},indent=2))
