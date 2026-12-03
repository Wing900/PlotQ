"""Official scale base hashing/equality and mutable function-map source order."""
import argparse
import json
from pathlib import Path
import numpy as np
from matplotlib import scale
FIXTURE=Path(__file__).resolve().parents[1]/'tests/fixtures/scale-base-declarations.json'


def execute(case,provider=None):
    events=[]
    class FloatBase(float):
        def __hash__(self):events.append('float.hash');return super().__hash__()
        def __eq__(self,other):events.append('float.eq');return super().__eq__(other)
        def __float__(self):events.append('float.float');return super().__float__()
    class IntBase(int):
        def __hash__(self):events.append('int.hash');return super().__hash__()
        def __eq__(self,other):events.append('int.eq');return super().__eq__(other)
        def __float__(self):events.append('int.float');return super().__float__()
    class FailHash(float):
        def __hash__(self):events.append('hash.raise');raise RuntimeError('base hash stopped')
    kind=case['base']
    base={'float':lambda:2.,'int':lambda:2,'np32':lambda:np.float32(2),
          'np64':lambda:np.float64(2),'array0':lambda:np.array(2.),
          'array1':lambda:np.array([2.]),'array2':lambda:np.array([2.,3.]),
          'float_sub':lambda:FloatBase(2),'int_sub':lambda:IntBase(2),
          'bad_hash':lambda:FailHash(2)}[kind]()
    result=None;error=None
    try:
        transform=scale.InvertedLogTransform(base) if case['inverse'] else scale.LogTransform(base)
        def function(values):
            events.append(['callback',list(values.shape)])
            if case['mapping']=='callback_raise':raise RuntimeError('mapped function stopped')
            return np.asarray(values)+7.
        class Mapping(dict):
            def get(self,key,default=None):
                events.append('mapping.get')
                if case['mapping']=='get_raise':raise RuntimeError('mapping get stopped')
                if case['mapping']=='mutate_clip':transform._clip=False
                return super().get(key,default)
        attr='_exp_funcs' if case['inverse'] else '_log_funcs'
        if case['mapping']!='default':
            mapping=Mapping(getattr(transform,attr))
            if case['mapping'] in ('callback','callback_raise'):mapping[2.]=function
            setattr(transform,attr,mapping)
        events.append('query')
        values=np.array([.5,2.,4.])
        result=transform.transform(values) if provider is None else provider(transform,values)
    except Exception as failure:error=[type(failure).__name__,str(failure)]
    output=None if result is None else dict(dtype=str(np.asarray(result).dtype),shape=list(np.shape(result)),bits=np.asarray(result).tobytes().hex())
    return dict(events=events,error=error,result=output)


def main():
    parser=argparse.ArgumentParser();parser.add_argument('mode',choices=['capture','check']);parser.add_argument('--report',type=Path);args=parser.parse_args()
    if args.mode=='capture':
        rows=[]
        for base in ['float','int','np32','np64','array0','array1','array2','float_sub','int_sub','bad_hash']:
            for inverse in [False,True]:
                for mapping in ['default','get','callback','callback_raise','get_raise','mutate_clip']:
                    case=dict(base=base,inverse=inverse,mapping=mapping)
                    rows.append(dict(case=case,expected=execute(case)))
        FIXTURE.write_text(json.dumps(rows,indent=2)+'\n',encoding='utf-8',newline='\n');print('captured',len(rows));return
    from matplotlib_gx.frontend.scale_transforms import apply
    rows=json.loads(FIXTURE.read_text());bad=[]
    for row in rows:
        actual=execute(row['case'],apply)
        if actual!=row['expected']:bad.append(dict(case=row['case'],actual=actual,expected=row['expected']))
    report=dict(cases=len(rows),failures=len(bad),examples=bad[:10])
    (args.report or FIXTURE.parents[2]/'reports/native-scale-base-audit.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8',newline='\n')
    print(json.dumps(dict(cases=len(rows),failures=len(bad)),indent=2))
    if bad:raise SystemExit(1)


if __name__=='__main__':main()
