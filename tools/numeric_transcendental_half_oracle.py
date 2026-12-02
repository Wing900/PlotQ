"""Exhaustive half-storage source values/status, plus whole-array loop evidence."""
from pathlib import Path
import hashlib,json,struct
import numpy as np
ROOT=Path(__file__).resolve().parents[1]

def main():
    destination=ROOT/'src-core/gx-engine/src/numeric/transcendental'
    destination.mkdir(exist_ok=True)
    scalar=bytearray();vectors=bytearray();reports=[]
    bits=np.zeros(1,dtype=np.uint16);source=bits.view(np.float16)
    status=[0]
    def callback(_,flags):status[0]|=flags
    with np.errstate(all='call'):
        previous=np.seterrcall(callback)
        try:
            for function in (np.exp2,np.sinh,np.arcsinh):
                start=len(scalar)
                for pattern in range(65536):
                    bits[0]=pattern;status[0]=0
                    result=function(source)
                    scalar.extend(struct.pack('<HB',int(result.view(np.uint16)[0]),status[0]))
                full=np.arange(65536,dtype=np.uint16).view(np.float16)
                status[0]=0;result=function(full)
                vectors.extend(result.view(np.uint16).astype('<u2',copy=False).tobytes())
                vectors.append(status[0])
                reports.append(dict(operation=function.__name__,scalar_cases=65536,vector_length=65536,vector_flags=status[0],scalar_sha256=hashlib.sha256(scalar[start:]).hexdigest()))
        finally:np.seterrcall(previous)
    (destination/'half_reference.bin').write_bytes(scalar)
    (destination/'half_vector_reference.bin').write_bytes(vectors)
    report=dict(numpy=np.__version__,operations=reports,scalar_sha256=hashlib.sha256(scalar).hexdigest(),vector_sha256=hashlib.sha256(vectors).hexdigest())
    (ROOT/'reports/native-transcendental-half-oracle.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8',newline='\n')
    print('captured',3*65536,'half scalar cases and 3 whole-array cases')
if __name__=='__main__':main()
