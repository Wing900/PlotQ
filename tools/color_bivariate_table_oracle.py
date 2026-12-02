"""Independent Matplotlib bivariate table initialization fixtures."""
from pathlib import Path
import hashlib
import json
import numpy as np
import matplotlib
from matplotlib.colors import BivarColormapFromImage, SegmentedBivarColormap
assert matplotlib.__version__ == '3.11.2'


def storage(dtype):
    dtype=np.dtype(dtype)
    if dtype.kind=='b':return 'Storage::Bool'
    if dtype.kind in 'iu':return f'Storage::{"Signed" if dtype.kind=="i" else "Unsigned"}({dtype.itemsize*8})'
    return f'Storage::Float(Precision::F{dtype.itemsize*8})'


def number(v):
    v=float(v)
    if np.isnan(v):return 'f64::NAN'
    if np.isposinf(v):return 'f64::INFINITY'
    if np.isneginf(v):return 'f64::NEG_INFINITY'
    return repr(v)


def buffer(a):
    vals=','.join(f'Scalar::Float({number(v)})' if a.dtype.kind=='f' else f'Scalar::Integer({int(v)})' for v in a.flat)
    return f'Buffer{{storage:{storage(a.dtype)},shape:vec!{list(a.shape)!r},values:vec![{vals}]}}'


out=['// Independently captured from unchanged Matplotlib 3.11.2 / NumPy 2.5.4.',
     'use crate::color::{Precision, typed::{Buffer,Storage,Scalar}};',
     'use super::table;',
     'fn compare(a:Buffer,b:Buffer){assert_eq!(a.storage,b.storage);assert_eq!(a.shape,b.shape);for (a,b) in a.values.into_iter().zip(b.values){match (a,b){(Scalar::Float(a),Scalar::Float(b))=>assert!(a==b || (a.is_nan()&&b.is_nan()),"{a:?} != {b:?}"),_=>assert_eq!(a,b)}}}',
     '#[test] fn independent_bivariate_tables(){']
count=0
for dtype in ['bool','int8','uint8','int16','uint16','int32','uint32','int64','uint64','float16','float32','float64']:
    for shape in [(0,2,3),(2,0,4),(1,1,3),(2,3,4)]:
        a=(np.arange(np.prod(shape))%7).astype(dtype).reshape(shape)
        if dtype=='uint64' and a.size:a.flat[-1]=2**64-1
        expected=BivarColormapFromImage(a)._lut
        out.append(f'compare(table::from_image(&{buffer(a)}).unwrap(),{buffer(expected)});')
        count+=1
    for shape in [(1,1,3),(2,3,3),(3,2,3)]:
        for n in [0,1,2,5]:
            a=(np.arange(np.prod(shape))*.173).astype(dtype).reshape(shape)
            cm=SegmentedBivarColormap(a,N=n);cm._init()
            out.append(f'compare(table::segmented(&{buffer(a)},{n}).unwrap(),{buffer(cm._lut)});')
            count+=1
out.append('}')
p=Path('src-core/gx-engine/src/color/bivariate/table_reference.rs')
p.write_text('\n'.join(out)+'\n',encoding='utf-8',newline='\n')
Path('reports/native-color-bivariate-table-oracle.json').write_text(json.dumps(dict(cases=count,matplotlib=matplotlib.__version__,numpy=np.__version__,sha256=hashlib.sha256(p.read_bytes()).hexdigest()),indent=2)+'\n',newline='\n')
print(f'captured {count} bivariate table cases')
