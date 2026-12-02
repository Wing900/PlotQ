"""Summarize untouched raw samples by independent batch; never trim slow frames."""
import json
from pathlib import Path
import sys
import numpy as np

def main():
    root=Path(sys.argv[1])
    rows=[json.loads(line) for line in (root/'frames.jsonl').read_text().splitlines()]
    groups={}
    for row in rows:
        key=tuple(row[k] for k in ('batch','style','N','action','phase'))
        groups.setdefault(key,[]).append(row)
    summary=[]
    for key,values in groups.items():
        item=dict(zip(('batch','style','N','action','phase'),key),samples=len(values))
        for field in ('total_ns','setter_ns','draw_ns'):
            a=[r[field]/1e6 for r in values if field in r]
            if a: item[field.replace('_ns','_ms')]={f'p{p}':float(np.percentile(a,p)) for p in (50,95,99)}
        receipts=[r['receipt'] for r in values if r.get('receipt')]
        if receipts:
            item['receipt_fields']={k:dict(min=min(r[k] for r in receipts),max=max(r[k] for r in receipts),mean=float(np.mean([r[k] for r in receipts]))) for k in receipts[0] if isinstance(receipts[0][k],(int,float))}
        summary.append(item)
    (root/'summary.json').write_text(json.dumps(summary,indent=2),encoding='utf-8')
    print(f'{len(rows)} raw rows, {len(summary)} groups; status '+json.loads((root/'manifest.json').read_text())['status'])

if __name__=='__main__': main()
