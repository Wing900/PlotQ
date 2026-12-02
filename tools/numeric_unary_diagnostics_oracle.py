"""Independent operation-status cases; working results are explicit oracle inputs."""
from pathlib import Path
import numpy as np
import struct,json,hashlib
ROOT=Path(__file__).resolve().parents[1]

def bits(x):return struct.unpack('<Q',struct.pack('<d',float(x)))[0]
def status(function,*args):
    flags=[]
    with np.errstate(all='call'):
        old=np.seterrcall(lambda _,f:flags.append(f))
        try:result=function(*args)[0]
        finally:np.seterrcall(old)
    mask=0
    for f in flags:mask|=f
    return result,mask

def main():
    unary=[];power=[]
    for precision,dtype in enumerate((np.float16,np.float32,np.float64)):
        info=np.finfo(dtype);work=np.float32 if dtype is np.float16 else dtype
        values=[0.,-0.,1.,-1.,np.inf,-np.inf,np.nan,info.smallest_subnormal,info.tiny,info.max,
                -float(info.smallest_subnormal),-float(info.tiny),-float(info.max),.5,2.,10.,-10.,-24.,-149.,-1074.,-700.,700.]
        values.extend(float(info.tiny)*factor for factor in (.5,1.5,2))
        for function,operation in ((np.log,0),(np.log2,0),(np.log10,0),(np.sqrt,1),(np.exp,2)):
            for value in values:
                with np.errstate(all='ignore'):a=np.array([value],dtype=dtype)
                result,flags=status(function,a)
                working,_=status(function,a.astype(work))
                unary.append((precision,operation,bits(a[0]),bits(working),flags))
        exponents=[0.,-0.,1.,-1.,2.,3.,.5,-.5,1.5,np.inf,-np.inf,np.nan,-24.,-149.,-1074.]
        for value in values:
            for exponent in exponents:
                with np.errstate(all='ignore'):a=np.array([value],dtype=dtype);b=np.array([exponent],dtype=dtype)
                result,flags=status(np.power,a,b)
                working,_=status(np.power,a.astype(work),b.astype(work))
                power.append((precision,bits(a[0]),bits(b[0]),bits(working),flags))
    p=ROOT/'src-core/gx-engine/src/numeric/diagnostics/unary_reference_cases.rs'
    text='// Independent NumPy operation status oracle; generated with UTF-8/LF.\n'
    text+='pub(super) const UNARY: &[(u8,u8,u64,u64,u8)] = &[\n'
    text+=''.join(f'    ({p},{op},{x},{r},{f}),\n' for p,op,x,r,f in unary)+'];\n'
    text+='pub(super) const POWER: &[(u8,u64,u64,u64,u8)] = &[\n'
    text+=''.join(f'    ({p},{x},{e},{r},{f}),\n' for p,x,e,r,f in power)+'];\n'
    p.write_text(text,encoding='utf-8',newline='\n')
    report=dict(numpy=np.__version__,unary_cases=len(unary),power_cases=len(power),sha256=hashlib.sha256(p.read_bytes()).hexdigest())
    (ROOT/'reports/native-unary-diagnostics-oracle.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8',newline='\n')
    print(report)
if __name__=='__main__':main()
