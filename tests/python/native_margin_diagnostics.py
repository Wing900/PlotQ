"""Freeze source scalar margin operations independently of the native provider."""
import argparse
import json
from pathlib import Path
import warnings
import numpy as np

FIXTURE=Path(__file__).resolve().parents[1]/'fixtures/margin-diagnostics.json'


def evaluate(case, native=False):
    dtype=getattr(np,case['dtype'])
    integer=np.dtype(dtype).kind in 'iu'
    info=np.iinfo(dtype) if integer else np.finfo(dtype)
    pairs=[[1.,1.5],[-info.max,info.max],[info.tiny,float(info.tiny)*1.5],
           [np.inf,np.inf],[-np.inf,np.inf],[np.nan,1.],[0.,info.smallest_subnormal],[0.,0.]] if not integer else [[0,1],[info.min,info.max],[info.max//2,info.max]]
    with np.errstate(all='ignore'):
        values=np.asarray(pairs[case['pair']],dtype=dtype)
    margin=([.05,1e300,0.,np.inf,np.float32(.1)] if not integer else [0,2,10,np.int64(2),np.float32(.1)])[case['margin']]
    if case.get('raw'):
        values=[0.,1e300]
        margin=case.get("margin_value",1.)
    if case.get('mutable'):
        margin=np.array(margin,dtype=case.get('margin_dtype')).reshape(case.get('shape', []))
    events=[]
    def callback(description,flags):
        events.append([description,flags])
        if case.get('callback_mutates'):np.seterr(all='raise')
        if case.get('callback_raises'):raise RuntimeError('margin callback stopped')
        if len(events)==1 and case.get('mutation'):
            mutation=case['mutation']
            if mutation=='zero':margin[...]=0
            elif mutation=='one_dim':margin.shape=(1,)
            elif mutation=='two':margin.resize((2,),refcheck=False)
            elif mutation=='large':margin.resize((4096,),refcheck=False)
            elif mutation=='empty':margin.resize((0,),refcheck=False)
            elif mutation=='dtype':margin.dtype=np.int64 if margin.dtype.kind=='f' else np.float64
            elif mutation=='dtype_same':margin.dtype=np.dtype(('i' if margin.dtype.kind=='f' else 'f')+str(margin.dtype.itemsize))
    oldcall=np.seterrcall(callback)
    error=None;result=None
    with np.errstate(all=case['mode']),warnings.catch_warnings(record=True) as caught:
        warnings.simplefilter('always')
        try:
            if native:
                from matplotlib_gx import _native
                from matplotlib_gx.facade_autoscale import margin_values
                session=_native.NativeFigureSession()
                if case.get('query_budget'):
                    underlying=session
                    class CountedSession:
                        count=0
                        def query_autoscale(self,declaration):
                            self.count+=1
                            assert self.count<=case['query_budget'],'element-wise bridge calls exceeded stage budget'
                            return underlying.query_autoscale(declaration)
                    session=CountedSession()
                expanded,finite=margin_values(values,margin,session,zero_nonfinite=case['zero'],raw_scalars=case.get('raw',False))
            else:
                low,high=values
                delta=margin*(high-low)
                finite=bool(np.isfinite(delta))
                if case['zero'] and not finite:delta=0
                expanded=np.asarray([low-delta,high+delta])
            expanded=np.asarray(expanded)
            result=dict(values=expanded.astype(np.float64).tolist(),dtype=expanded.dtype.name,finite=finite)
            if expanded.dtype.kind in 'iu':result['bits']=expanded.tobytes().hex()
        except Exception as exc:error=[type(exc).__name__,str(exc)]
    np.seterrcall(oldcall)
    output=dict(result=result,error=error,events=events,warnings=[str(w.message) for w in caught])
    if case.get('mutable'):output['margin']=dict(shape=list(margin.shape),head=margin.reshape(-1)[:2].tolist()) if case.get('query_budget') else margin.tolist()
    return output


def main():
    parser=argparse.ArgumentParser();parser.add_argument('--capture',action='store_true');args=parser.parse_args()
    if args.capture:
        import itertools
        rows=[]
        for dtype,pair,margin,zero,mode in itertools.product(('float16','float32','float64'),range(8),range(5),(False,True),('ignore','warn','raise','call')):
            case=dict(dtype=dtype,pair=pair,margin=margin,zero=zero,mode=mode)
            rows.append(dict(case=case,expected=evaluate(case)))
        for dtype,pair,margin,zero,mode in itertools.product(('int8','uint8','int16','uint16','int32','uint32','int64','uint64'),range(3),range(5),(False,True),('ignore','warn','raise','call')):
            case=dict(dtype=dtype,pair=pair,margin=margin,zero=zero,mode=mode)
            rows.append(dict(case=case,expected=evaluate(case)))
        for dtype,behavior,zero in itertools.product(('float16','float32','float64'),('callback_mutates','callback_raises'),(False,True)):
            case=dict(dtype=dtype,pair=1,margin=1,zero=zero,mode='call',**{behavior:True})
            rows.append(dict(case=case,expected=evaluate(case)))
        for dtype,mode,mutation,shape in itertools.product(('float16','float32','float64','int8','uint8'),('warn','call'),(None,'zero','one_dim','two','empty','dtype'),([], [1])):
            case=dict(dtype=dtype,pair=1,margin=1,zero=True,mode=mode,mutable=True,mutation=mutation,shape=shape)
            rows.append(dict(case=case,expected=evaluate(case)))
        for mode,mutation,zero,margin_value in itertools.product(('warn','call'),(None,'zero','one_dim','two','empty','dtype_same'),(False,True),(1.,-0.)):
            case=dict(dtype='float64',pair=0,margin=0,zero=zero,mode=mode,mutable=True,mutation=mutation,raw=True,margin_dtype='float32',margin_value=margin_value)
            rows.append(dict(case=case,expected=evaluate(case)))
        case=dict(dtype='float64',pair=1,margin=1,zero=True,mode='call',mutable=True,mutation='large',query_budget=2)
        rows.append(dict(case=case,expected=evaluate(case)))
        for dtype,margin_dtype,shape in itertools.product(('float32','int16'),('>f2','>f4','>f8','>i2','>u2','>i4','>u4','>i8','>u8'),([], [1])):
            case=dict(dtype=dtype,pair=0,margin=4,zero=True,mode='call',mutable=True,margin_dtype=margin_dtype,shape=shape)
            rows.append(dict(case=case,expected=evaluate(case)))
        FIXTURE.write_text(json.dumps(rows,indent=2,allow_nan=True)+'\n',encoding='utf-8',newline='\n')
        print('captured',len(rows),'source scalar margin cases');return
    rows=json.loads(FIXTURE.read_text(encoding='utf-8'))
    for index,row in enumerate(rows):
        actual=evaluate(row['case'],True);expected=row['expected']
        if actual['result'] is not None and expected['result'] is not None:
            np.testing.assert_equal(actual['result']['values'],expected['result']['values'],err_msg=str(index))
            actual['result']['values']=expected['result']['values']=None
        assert actual==expected,(index,row['case'],actual,expected)
    print('verified',len(rows),'source scalar margin cases including errors/callbacks')


if __name__=='__main__':main()
