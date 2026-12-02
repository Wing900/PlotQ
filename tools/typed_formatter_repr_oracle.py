"""Freeze NumPy scalar representations from the pinned independent oracle."""
import hashlib
import json
from pathlib import Path
import numpy as np

def main():
    assert np.__version__=='2.5.4'
    rng=np.random.default_rng(91723)
    arrays=[np.arange(65536,dtype=np.uint16).view(np.float16),
            np.concatenate([rng.integers(0,2**32,12000,dtype=np.uint32).view(np.float32),
                            np.asarray([.1,.0001,1e-5,1e8,1e16,1.2345678],dtype=np.float32)])]
    cases=[]
    for raw in arrays:
        raw=raw[np.isfinite(raw)]
        cases.append(dict(dtype=raw.dtype.name,values=raw.astype(np.float64).tolist(),labels=[repr(v) for v in raw]))
    out=Path(__file__).resolve().parents[1]/'tests/fixtures/typed-formatter-repr';out.mkdir(parents=True,exist_ok=True)
    text=json.dumps(cases,separators=(',',':'))+'\n';(out/'cases.json').write_text(text,encoding='utf-8',newline='\n')
    manifest=dict(numpy=np.__version__,count=sum(len(c['values']) for c in cases),sha256=hashlib.sha256(text.encode()).hexdigest())
    (out/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n',encoding='utf-8',newline='\n');print(manifest)

if __name__=='__main__':main()
