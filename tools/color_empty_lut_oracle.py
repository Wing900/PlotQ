"""Independent zero-size LUT and sentinel-transition oracle."""
import json
from pathlib import Path
import matplotlib
from matplotlib import colors
import numpy as np


def make(kind):
    if kind == 'listed': return colors.ListedColormap([])
    if kind == 'segments': return colors.LinearSegmentedColormap.from_list('empty', ['red','blue'], N=0)
    data = dict(red=lambda x:x, green=lambda x:x, blue=lambda x:x)
    if kind == 'callable_alpha': data['alpha'] = lambda x:x
    if kind == 'scalar_callable': data = dict(red=lambda x:.2, green=lambda x:.4, blue=lambda x:.6)
    return colors.LinearSegmentedColormap('empty', data, N=0)


def capture(cmap, dtype, alpha, byte, masked):
    value = np.array([0,1,-1],dtype=dtype) if dtype != 'uint8' else np.array([0,1,255],dtype=dtype)
    if dtype.startswith('float'): value = np.append(value,np.array([np.nan,np.inf],dtype=dtype))
    mask = np.zeros(value.shape, dtype=bool)
    if masked: mask[1] = True
    source = np.ma.array(value, mask=mask) if masked else value
    result, bad = cmap._get_rgba_and_mask(source,alpha=alpha,bytes=byte)
    return dict(values=value.tolist(),mask=mask.tolist(),result=result.tolist(),bad_mask=np.asarray(bad).tolist(),dtype=str(result.dtype),lut=cmap._lut.tolist())


if __name__ == '__main__':
    assert matplotlib.__version__ == '3.11.2'
    cases=[]
    for kind in ['listed','segments','callable','callable_alpha','scalar_callable']:
        for dtype in ['float16','float32','float64','int64','uint8']:
            for alpha in [None,.3]:
                for byte in [False,True]:
                    for masked in [False,True]:
                        cmap=make(kind)
                        case=dict(kind=kind,input_dtype=dtype,alpha=alpha,bytes=byte,masked=masked)
                        try:
                            with np.errstate(all='ignore'):
                                case['initial']=capture(cmap,dtype,alpha,byte,masked)
                                cmap.set_bad('red')
                                case['bad_red']=capture(cmap,dtype,alpha,byte,masked)
                                cmap.set_bad('blue')
                                case['bad_blue']=capture(cmap,dtype,alpha,byte,masked)
                        except Exception as error:case['error']=type(error).__name__
                        cases.append(case)
    path=Path(__file__).resolve().parents[1]/'tests/fixtures/color-empty-lut.json'
    path.write_text(json.dumps(dict(upstream=matplotlib.__version__,cases=cases),indent=2)+'\n',newline='\n')
    print(len(cases),'zero-size colormap declarations')
