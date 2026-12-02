import json
from pathlib import Path
import subprocess
import sys
import hashlib
root=Path(__file__).resolve().parents[2]
out=root/'output/layout-revalidation-v1'
out.mkdir(exist_ok=False)
driver=root/'experiments/2026-12-05-gx-interaction-perf/e5.py'
artifacts={'A':root/'output/math-m6/release-v7/artifact','B':root/'output/layout-revalidation-candidate-v1/artifact'}
ledger=[]
for batch in range(3):
    for n in (0,100000):
        for mode in ('static','position','text'):
            for build in ('AB' if batch%2==0 else 'BA'):
                name=f'{build}{batch}-{n}-{mode}'
                cmd=[sys.executable,str(driver),'--artifact',str(artifacts[build]),'--output',str(out/name),'--batch',str(batch),'--counts',str(n),'--modes',mode]
                with (out/f'{name}.log').open('w',encoding='utf-8') as log:
                    proc=subprocess.run(cmd,cwd=root,stdout=log,stderr=subprocess.STDOUT)
                ledger.append(dict(name=name,build=build,batch=batch,N=n,mode=mode,command=cmd,returncode=proc.returncode))
                (out/'ledger.json').write_text(json.dumps(ledger,indent=2),encoding='utf-8')
                print(name,proc.returncode,flush=True)
print('FIXED_PASS_COMPLETE',len(ledger),'failures',sum(r['returncode']!=0 for r in ledger),flush=True)
