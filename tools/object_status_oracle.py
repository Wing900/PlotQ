"""Fixed Windows NumPy object-loop FENV and callback lifetime contract."""
from pathlib import Path
import ctypes,json,warnings
import numpy as np
CRT=ctypes.CDLL('ucrtbase')
for name in ('fetestexcept','feclearexcept','fesetround'):
    getattr(CRT,name).argtypes=[ctypes.c_int];getattr(CRT,name).restype=ctypes.c_int
CRT.fegetround.restype=ctypes.c_int
for name in ('sqrt','log','exp'):
    getattr(CRT,name).argtypes=[ctypes.c_double];getattr(CRT,name).restype=ctypes.c_double
class Environment(ctypes.Structure):
    _fields_=[('control',ctypes.c_ulong),('status',ctypes.c_ulong)]
CRT.fegetenv.argtypes=[ctypes.POINTER(Environment)]
CRT.fesetenv.argtypes=[ctypes.POINTER(Environment)]
def raise_flags(bits):
    # Explicit user CRT math produces the observed status; no NumPy fallback.
    if bits&16:CRT.sqrt(-1.)
    if bits&8:CRT.log(0.)
    if bits&4:CRT.exp(1000.)
MASK=0x1e

def run(spec,operation=None):
    calls=[]
    class Probe:
        def __sub__(self,other):
            calls.append(['operand',CRT.fetestexcept(MASK),CRT.fegetround()])
            raise_flags(spec['flags'])
            if spec['round']:CRT.fesetround(0x200)
            if spec['mutation']:np.seterr(all='raise')
            if spec['failure']:raise LookupError('operand stopped')
            return 0.
    left=np.array([Probe() for _ in range(spec['count'])],dtype=object)
    right=np.array([0 for _ in range(spec['count'])],dtype=object)
    saved=Environment();CRT.fegetenv(ctypes.byref(saved))
    def diagnostic(message,flags):
        calls.append(['diagnostic',message,flags,np.geterr(),CRT.fetestexcept(MASK),CRT.fegetround()])
        raise_flags(8)
        if spec['reentrant']:
            with np.errstate(all='ignore'):np.add(np.array([1.]),np.array([2.]))
    result={}
    try:
        with warnings.catch_warnings(record=True) as records,np.errstate(all=spec['policy'],call=diagnostic):
            warnings.simplefilter('always')
            CRT.feclearexcept(0x1f);CRT.fesetround(0);raise_flags(4)
            try:(operation or np.subtract)(left,right);result['completed']=True
            except Exception as e:result['error']=[type(e).__name__,str(e)]
            result['after']=[CRT.fetestexcept(MASK),CRT.fegetround(),np.geterr()]
            result['warnings']=[[type(w.message).__name__,str(w.message)] for w in records]
    finally:
        CRT.fesetenv(ctypes.byref(saved))
    result['calls']=calls
    return result
if __name__=='__main__':
    assert np.__version__=='2.5.4'
    cases=[]
    for count in (0,1,3):
        for flags in (0,8,16,24):
            for policy in ('ignore','warn','raise','call'):
                for mode in ('ordinary','failure','round','mutation','reentrant'):
                    spec=dict(count=count,flags=flags,policy=policy,failure=mode=='failure',round=mode=='round',mutation=mode=='mutation',reentrant=mode=='reentrant')
                    cases.append(dict(spec=spec,expected=run(spec)))
    Path('tests/fixtures/object-status.json').write_text(json.dumps(cases,indent=2)+'\n',newline='\n')
    print(len(cases))
