"""Frozen standard LocationEvent coordinate semantics, including user transforms."""
import argparse
from contextlib import ExitStack
from unittest.mock import patch
import json
from pathlib import Path
import numpy as np
import matplotlib
from matplotlib.figure import Figure
from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.backend_bases import MouseEvent
from matplotlib.transforms import Affine2D

FIXTURE=Path(__file__).resolve().parents[1]/'fixtures/location-event-facade.json'
OPTIONS={'linear':{},'log':{'base':2.},'symlog':{'linthresh':2.,'base':10.,'linscale':1.4},'asinh':{'linear_width':3.},'logit':{},'function':{'functions':(np.cbrt,lambda x:x**3)}}


def query(inputs):
    projection,sx,sy,reverse,dpi,user_transform=inputs
    figure=Figure(figsize=(6,4),dpi=dpi)
    canvas=FigureCanvasAgg(figure)
    axes=figure.add_axes([.13,.17,.64,.71],projection=projection)
    for index,(name,scale) in enumerate(zip('xy',[sx,sy])):
        getattr(axes,'set_'+name+'scale')(scale,**OPTIONS[scale])
        limits={'log':[.2,30.],'logit':[.02,.97]}.get(scale,[-3.,7.])
        getattr(axes,'set_'+name+'lim')(limits[::-1] if reverse and index==0 else limits)
    if user_transform:axes.transData=Affine2D().scale(1.3,.7).translate(.2,-.4)+axes.transData
    events=[]
    with ExitStack() as guards:
        if '+gx.' in matplotlib.__version__ and not user_transform:
            guards.enter_context(patch.object(axes.transData,'inverted',side_effect=AssertionError('old built-in transform inversion used')))
        for x,y in [(150.25,130.75),(300.,200.),(390.125,270.375),(-10.,-10.)]:
            event=MouseEvent('motion_notify_event',canvas,x,y)
            events.append([event.x,event.y,event.xdata,event.ydata,event.inaxes is axes])
            # The public setter's xy=None branch uses integer event coordinates.
            event._set_inaxes(axes)
            events.append([event.x,event.y,event.xdata,event.ydata,event.inaxes is axes])
    return events


if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('--capture',action='store_true');args=p.parse_args()
    if args.capture:
        assert matplotlib.__version__=='3.11.2'
        cases=[]
        for projection in ['rectilinear','3d']:
            for sx in OPTIONS:
                for sy in OPTIONS:
                    for reverse in [False,True]:
                        for dpi in [100.,144.]:
                            inputs=[projection,sx,sy,reverse,dpi,False]
                            cases.append(dict(inputs=inputs,events=query(inputs)))
        for projection in ['rectilinear','3d']:
            inputs=[projection,'linear','linear',False,100.,True]
            cases.append(dict(inputs=inputs,events=query(inputs)))
        FIXTURE.write_text(json.dumps({'version':matplotlib.__version__,'cases':cases},indent=2)+'\n',encoding='utf-8',newline='\n')
    else:
        cases=json.loads(FIXTURE.read_text())['cases']
        for case in cases:
            actual=query(case['inputs'])
            for event,expected in zip(actual,case['events']):
                assert event[:2]==expected[:2] and event[-1]==expected[-1],(case['inputs'],event,expected)
                if expected[2] is None:assert event[2:4]==[None,None]
                else:np.testing.assert_allclose(event[2:4],expected[2:4],rtol=3e-12,atol=3e-12,err_msg=str(case['inputs']))
    print(dict(cases=len(cases),events=8*len(cases),captured=args.capture))
