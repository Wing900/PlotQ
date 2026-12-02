"""Real standard event sequences, frozen from independent official Matplotlib."""
import argparse
from types import SimpleNamespace
import json
from pathlib import Path
import numpy as np
import matplotlib
from matplotlib import rc_context
from matplotlib.figure import Figure
from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.backend_bases import MouseEvent

ROOT=Path(__file__).resolve().parents[2]
FIXTURE=ROOT/'tests/fixtures/navigation-facade.json'


def scenario(style, scale, button, action='motion'):
    figure=Figure(figsize=(6,4),dpi=100)
    canvas=FigureCanvasAgg(figure)
    axes=figure.add_axes([.1,.1,.7,.8],projection='3d')
    other_figure=Figure(figsize=(3,3),dpi=100)
    other_canvas=FigureCanvasAgg(other_figure)
    other=other_figure.add_subplot(projection='3d',sharex=axes,shareview=axes)
    options={'linear':{},'log':{'base':2.},'symlog':{'linthresh':2.,'base':10.,'linscale':1.4},
             'asinh':{'linear_width':3.},'logit':{},'function':{'functions':(np.cbrt,lambda x:x**3)}}
    ranges={'log':[.2,30.],'logit':[.02,.97]}
    for name in 'xyz':
        getattr(axes,'set_'+name+'scale')(scale,**options[scale])
        getattr(axes,'set_'+name+'lim')(ranges.get(scale,[-3.,7.]))
    axes.view_init(24.,-73.,17.)
    axes.set_box_aspect((2.,3.,5.))
    axes._dist=7.5
    other._dist=12.
    axes.M=axes.get_proj()
    log=[]
    def ranges_of(ax):return [list(getattr(ax,'get_'+name+'lim3d')()) for name in 'xyz']
    canvas.draw_idle=lambda:log.append(['draw','source'])
    other_canvas.draw_idle=lambda:log.append(['draw','other'])
    for name in 'xyz':
        axes.callbacks.connect(name+'lim_changed',lambda ax,name=name:log.append(['notify','source',name,ranges_of(axes),ranges_of(other)]))
        other.callbacks.connect(name+'lim_changed',lambda ax,name=name:log.append(['notify','other',name,ranges_of(axes),ranges_of(other)]))
    class Toolbar:
        def __init__(self):self.saved=False;self.mode=SimpleNamespace(name="NONE")
        def _nav_stack(self):return True if self.saved else None
        def push_current(self):self.saved=True;log.append(['history',ranges_of(axes)])
        def _mouse_event_to_message(self,event):log.append(['message_query',event.name]);return event.name
        def set_message(self,message):log.append(['message',message])
    canvas.toolbar=Toolbar()
    states=[]
    def snapshot():
        states.append(dict(angles=[axes.elev,axes.azim,axes.roll],other_angles=[other.elev,other.azim,other.roll],
            distance=[axes._dist,other._dist],limits=ranges_of(axes),shared=ranges_of(other),
            cursor=[getattr(axes,'_sx',None),getattr(axes,'_sy',None)],button=axes.button_pressed,
            matrix=axes.get_proj().tolist(),log=list(log)))
    with rc_context({'axes3d.mouserotationstyle':style}):
        x,y=280.35,190.65
        press=MouseEvent('button_press_event',canvas,x,y,button=button)
        axes._button_press(press)
        snapshot()
        if action=='motion':
            for px,py,key in [(x,y,None),(x+8.25,y-9.75,None),(x+19.5,y+7.5,'control'),(-10.,-10.,None),(x+20.,y+8.,None)]:
                event=MouseEvent('motion_notify_event',canvas,px,py,key=key)
                axes._on_move(event)
                snapshot()
        elif action=='toolbar':
            axes.start_pan(x,y,2)
            axes.drag_pan(2,'x',x+9.5,y-20.5)
            axes.drag_pan(2,'y',x+12.5,y-15.5)
            axes.end_pan()
            axes._zoom_data_limits(.8,1.1,1.3)
            axes._set_view_from_bbox([120.,90.,350.,280.],direction='out',mode='x')
            snapshot()
        axes._button_release(MouseEvent('button_release_event',canvas,-10.,-10.,button=button))
        snapshot()
    return states


def compare(actual, expected, path='root'):
    if isinstance(expected,dict):
        assert actual.keys()==expected.keys(),path
        for key in expected:compare(actual[key],expected[key],path+'.'+key)
    elif isinstance(expected,list):
        assert len(actual)==len(expected),(path,len(actual),len(expected))
        for index,(a,b) in enumerate(zip(actual,expected)):compare(a,b,path+f'[{index}]')
    elif isinstance(expected,(int,float)) and not isinstance(expected,bool):
        assert np.isclose(actual,expected,atol=3e-11,rtol=3e-11),(path,actual,expected)
    else:assert actual==expected,(path,actual,expected)


if __name__=='__main__':
    parser=argparse.ArgumentParser();parser.add_argument('--capture',action='store_true');args=parser.parse_args()
    if args.capture:
        assert matplotlib.__version__=='3.11.2'
        cases=[]
        for style in ['azel','trackball','sphere','arcball']:
            for scale in ['linear','log','symlog','asinh','logit','function']:
                for button in [1,2,3]:
                    cases.append(dict(inputs=[style,scale,button,'motion'],states=scenario(style,scale,button)))
        for scale in ['linear','log','symlog','asinh','logit','function']:
            cases.append(dict(inputs=['arcball',scale,2,'toolbar'],states=scenario('arcball',scale,2,'toolbar')))
        FIXTURE.write_text(json.dumps({'version':matplotlib.__version__,'cases':cases},indent=2)+'\n',encoding='utf-8',newline='\n')
    else:
        cases=json.loads(FIXTURE.read_text())['cases']
        for case in cases:compare(scenario(*case['inputs']),case['states'],str(case['inputs']))
    print(dict(cases=len(cases),version=matplotlib.__version__,captured=args.capture))
