"""Standard Artist callers with user scale hooks: independent frozen oracle."""
import argparse
import json
from pathlib import Path
import numpy as np
from matplotlib.figure import Figure
from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.backend_bases import MouseEvent

ROOT=Path(__file__).resolve().parents[1]
FIXTURE=ROOT/'tests/fixtures/scale-callers.json'

def execute(case):
    events=[]
    fig=Figure(figsize=(5,4),dpi=100)
    FigureCanvasAgg(fig)
    ax=fig.add_axes([.1,.2,.7,.6],projection='3d' if case['caller']=='camera' else None)
    def forward(values):
        events.append(['function',list(np.shape(values))])
        return np.asarray(values)*2+1
    def backward(values):
        events.append(['function_inverse',list(np.shape(values))])
        return (np.asarray(values)-1)/2
    options={'log':{'base':2},'symlog':{'linthresh':.3},'asinh':{'linear_width':2},
             'logit':{},'functionlog':{'base':2,'functions':(forward,backward)}}
    if 'base' in case:
        options['log']['base'] = (np.dtype(case['base_dtype']).type(case['base']) if case.get('base_dtype') else case['base'])
    ax.set_xscale(case['scale'],**options[case['scale']])
    ax.set_xlim(*([.8,.2] if case['reverse'] else [.2,.8]))
    ax.set_ylim(.3,.9)
    if case['caller']=='camera': ax.set_zlim(.1,.7)
    transform=ax.xaxis.get_transform()
    if case['hook']:
        hook=case['hook']
        def callback(values):
            events.append([hook,list(np.shape(values))])
            return np.asarray(values)*2+1
        if hook == 'map_inplace':
            transform._log_funcs[2] = callback
        elif hook.startswith('map_'):
            class Mapping(dict):
                def get(self, key, default=None):
                    events.append(['mapping.get', dict(np.geterr())])
                    if hook == 'map_lookup_error':
                        raise RuntimeError('mapped lookup stopped')
                    if hook == 'map_clip':
                        transform._clip = False
                    def mapped(values):
                        events.append(['mapped', list(np.shape(values))])
                        if hook == 'map_error':
                            raise RuntimeError('mapped callback stopped')
                        return values if hook == 'map_identity' else callback(values)
                    return mapped
            transform._log_funcs = Mapping(transform._log_funcs)
        elif hook == 'get_affine':
            from matplotlib.transforms import Affine2D
            def affine():
                events.append(['get_affine'])
                return Affine2D().scale(2)
            transform.get_affine = affine
        elif hook == 'inverted':
            from matplotlib.scale import FuncTransform
            def inverse():
                events.append(['inverted'])
                return FuncTransform(callback, callback)
            transform.inverted = inverse
        else:
            setattr(transform,hook,callback)
    events.clear()
    try:
        if case['caller']=='camera':
            matrix=ax.get_proj()
            result=dict(matrix=matrix.tolist(), accepted=ax.M is None)
        elif case['caller']=='aspect':
            ax.set_aspect(1.4,adjustable='box')
            ax.apply_aspect()
            result=dict(position=list(ax.get_position().bounds))
        else:
            points=[]
            for index in range(3):
                if index == 2: ax.set_xlim(.25,.75)
                event=MouseEvent('motion_notify_event',fig.canvas,170+index,190)
                points.append([event.xdata,event.ydata])
            result=dict(point=points)
    except Exception as error:
        return dict(events=events,error=type(error).__name__,message=str(error))
    return dict(events=events, result=result)

def main():
    parser=argparse.ArgumentParser();parser.add_argument('mode',choices=['capture','check']);args=parser.parse_args()
    if args.mode=='capture':
        rows=[]
        for caller in ['camera','aspect','event']:
            for scale in ['log','symlog','asinh','logit','functionlog']:
                for hook in ['', 'transform','transform_non_affine','transform_affine','inverted','get_affine']:
                    for reverse in [False,True]:
                        case=dict(caller=caller,scale=scale,hook=hook,reverse=reverse)
                        rows.append(dict(case=case,expected=execute(case)))
        for caller in ['camera','aspect','event']:
            for hook in ['map_callback','map_identity','map_error','map_lookup_error','map_clip','map_inplace']:
                for reverse in [False,True]:
                    case=dict(caller=caller,scale='log',hook=hook,reverse=reverse)
                    rows.append(dict(case=case,expected=execute(case)))
        FIXTURE.write_text(json.dumps(rows,indent=2)+'\n',encoding='utf-8',newline='\n')
        print('captured',len(rows));return
    rows=json.loads(FIXTURE.read_text(encoding='utf-8'));failures=[]
    for row in rows:
        actual=execute(row['case']);expected=row['expected']
        try:
            assert actual['events']==expected['events']
            assert actual.get('error')==expected.get('error')
            assert actual.get('message')==expected.get('message')
            for key,value in expected.get('result',{}).items():
                np.testing.assert_allclose(actual['result'][key],value,rtol=4e-12,atol=4e-12)
        except (AssertionError, TypeError):
            failures.append(dict(case=row['case'],expected=expected,actual=actual))
    print(json.dumps(dict(cases=len(rows),failures=len(failures),examples=failures[:6]),indent=2))
    if failures:raise SystemExit(1)
if __name__=='__main__':main()
