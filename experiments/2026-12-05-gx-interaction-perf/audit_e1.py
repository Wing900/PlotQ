"""Audit E1 whole matrix and materialize attribution without filtering frames."""
from collections import defaultdict
import hashlib
import json
from pathlib import Path
import sys
import numpy as np

def main():
    baseline,diagnostic,out=map(Path,sys.argv[1:4]); out.mkdir(parents=True,exist_ok=False)
    report={}; summaries=[]
    for name,root in [('baseline',baseline),('diagnostic',diagnostic)]:
        groups=defaultdict(list); count=0
        with (root/'frames.jsonl').open() as stream:
            for line in stream:
                row=json.loads(line); count+=1
                if row['phase']!='hot': continue
                action=row['action']; n=row['N']; receipt=row.get('receipt')
                groups[(row['batch'],row['style'],n,action)].append(row)
                if action in ('stable','color','idle'): assert row['native_admission_bytes']==0
                if action=='idle': assert receipt is None; continue
                if action in ('stable','color'):
                    assert receipt['marker_points_scanned']==receipt['marker_point_bytes']==0
                if action=='stable': assert receipt['marker_upload_bytes']==0
                if action=='control':
                    assert receipt['marker_points_scanned']==1 and receipt['marker_point_bytes']==8
                    assert row['native_admission_bytes']==16
                if action=='background':
                    assert receipt['marker_points_scanned']==n and receipt['marker_point_bytes']==8*n
                    assert row['native_admission_bytes']==16*n
        assert len(groups)==120 and count==28920
        for key,rows in groups.items():
            assert len(rows)==240
            item=dict(build=name,batch=key[0],style=key[1],N=key[2],action=key[3],samples=len(rows))
            for metric in ('total_ns','setter_ns','draw_ns'):
                item[metric.replace('_ns','_ms')]={f'p{p}':float(np.percentile([r[metric]/1e6 for r in rows],p)) for p in (50,95,99)}
            if name=='diagnostic':
                keys={k for r in rows for k in r['probe']}
                item['probe']={k:dict(min=min(r['probe'].get(k,0) for r in rows),max=max(r['probe'].get(k,0) for r in rows),mean=float(np.mean([r['probe'].get(k,0) for r in rows]))) for k in keys}
            summaries.append(item)
        manifest=json.loads((root/'manifest.json').read_text())
        assert manifest['status']=='MEASURED_NOT_ACCEPTED'
        for check in manifest['idle_checks']:
            assert check['before']==check['after']
            assert check['after']['readback_count']==0
        report[name]=dict(rows=count,hot_rows=28800,groups=len(groups),idle_checks=len(manifest['idle_checks']))
    images=[]
    for p in baseline.glob('*.png'):
        other=diagnostic/p.name
        assert p.read_bytes()==other.read_bytes(),p.name
        images.append(dict(name=p.name,sha256=hashlib.sha256(p.read_bytes()).hexdigest()))
    report.update(status='PASS_E1_MATRIX_COUNTERS_AND_DIAGNOSTIC_PIXEL_PARITY',images=images,
        probe_timing='DIAGNOSTIC_ONLY; concurrent M6 compile observed, controlled perturbation pairing remains required',
        interpretation='Native background rescan/reupload NOT_REPRODUCED; Python finite/mask/style checks scale with N and require separate attribution; summed nested times are invalid')
    (out/'audit.json').write_text(json.dumps(report,indent=2),encoding='utf-8')
    (out/'attribution.json').write_text(json.dumps(summaries,indent=2),encoding='utf-8')
    print(report['status'])

if __name__=='__main__': main()
