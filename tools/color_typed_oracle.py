"""Independent typed real color arithmetic oracle."""
import hashlib
import json
from pathlib import Path
import numpy as np
assert np.__version__ == '2.5.4'
ROOT=Path(__file__).resolve().parents[1]
names=['bool','int8','int16','int32','int64','uint8','uint16','uint32','uint64','float16','float32','float64']

def storage(name):
    if name=='bool':return 'Storage::Bool'
    if name.startswith('uint'):return f'Storage::Unsigned({name[4:]})'
    if name.startswith('int'):return f'Storage::Signed({name[3:]})'
    return f'Storage::Float(Precision::F{name[5:]})'

def value(v):
    if isinstance(v,(int,np.integer,bool,np.bool_)):return f'Scalar::Integer({int(v)})'
    v=float(v)
    s='f64::NAN' if np.isnan(v) else ('f64::INFINITY' if v==np.inf else ('f64::NEG_INFINITY' if v==-np.inf else repr(v)))
    return f'Scalar::Float({s})'

def data(name):
    dtype=np.dtype(name)
    if dtype.kind=='b':values=[False,True,True]
    elif dtype.kind in 'iu':
        info=np.iinfo(dtype);values=[info.min,info.max,1]
    else:values=[.1,.5,1.1]
    return np.array(values,dtype=dtype)

lines=['use super::typed::{Operation, Scalar, Storage};','use super::Precision;','fn equal(a: Scalar,b: Scalar) { match (a,b) { (Scalar::Float(a),Scalar::Float(b)) => assert!(a==b || (a.is_nan() && b.is_nan()), "{a:?} != {b:?}"), _=>assert_eq!(a,b) } }','#[test]','fn independent_typed_arithmetic() {']
count=0
for left in names:
 for right in names:
  for opname,op in [('Add',np.add),('Subtract',np.subtract),('Multiply',np.multiply)]:
   a=data(left);b=data(right);out=a.copy()
   try:
    with np.errstate(all='ignore'):op(a,b,out=out)
    expected=list(out);error=False
   except (TypeError,OverflowError):expected=[None]*len(a);error=True
   for x,y,z in zip(a,b,expected):
    call=f'{storage(left)}.inplace({value(x)},{value(y)},{storage(right)},Operation::{opname})'
    lines.append(f'assert!({call}.is_err());' if error else f'equal({call}.unwrap(),{value(z)});')
    count+=1
lines+=['}','#[test]','fn independent_typed_byte_cast() {']
for name in names:
 a=data(name)
 try:
  with np.errstate(all='ignore'):out=(a*255).astype(np.uint8)
  error=False
 except (TypeError,OverflowError):out=[0]*len(a);error=True
 for x,z in zip(a,out):
  call=f'{storage(name)}.byte({value(x)})'
  lines.append(f'assert!({call}.is_err());' if error else f'assert_eq!({call}.unwrap(),{int(z)});')
  count+=1
for x in np.array([np.nan,np.inf,-np.inf,-2147483649.,-2147483648.,-1.1,0.,255.999,256.,2147483647.,2147483648.,1e10+1]):
 with np.errstate(all='ignore'):out=np.array([x]).astype(np.uint8)[0]
 literal=value(x).removeprefix('Scalar::Float(')[:-1]
 lines.append(f'assert_eq!(super::typed::byte_cast({literal}),{int(out)});')
 count+=1
lines+=['}','#[test]','fn independent_typed_assignments() {']
for name in names:
 a=np.array([np.nan,np.inf,-np.inf,-1.,.1,1.,1e10,1e25])
 with np.errstate(all='ignore'):out=a.astype(name)
 for x,z in zip(a,out):
  lines.append(f'equal({storage(name)}.cast({value(x)}),{value(z)});')
  count+=1
lines+=['}']
path=ROOT/'src-core/gx-engine/src/color/typed_reference.rs'
path.write_text('\n'.join(lines)+'\n',newline='\n')
(ROOT/'reports/native-color-typed-oracle.json').write_text(json.dumps(dict(numpy=np.__version__,cases=count,fixture_sha256=hashlib.sha256(path.read_bytes()).hexdigest()),indent=2)+'\n',newline='\n')
print(count,'typed arithmetic/cast cases')
