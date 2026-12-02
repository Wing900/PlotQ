"""Independent pane/eye queries, including custom decreasing transform and edge-on views."""
import argparse
from contextlib import ExitStack
from unittest.mock import patch
import json
from pathlib import Path
import numpy as np
import matplotlib
from matplotlib.figure import Figure

FIXTURE=Path(__file__).resolve().parents[1]/'fixtures/pane-facade.json'
OPTIONS={'linear':{},'log':{'base':2.},'symlog':{'linthresh':2.},'asinh':{'linear_width':3.},'logit':{},'function':{'functions':(lambda x:-np.asarray(x),lambda x:-np.asarray(x))}}

def query(inputs):
    vertical,scale,projection,angles,reverse=inputs
    axes=Figure().add_subplot(projection='3d')
    axes.view_init(*angles,vertical_axis='xyz'[vertical])
    axes.set_box_aspect((2.,3.,5.))
    axes.set_proj_type(projection,**({'focal_length':.7} if projection=='persp' else {}))
    limits={'log':[.2,30.],'logit':[.02,.97]}.get(scale,[-3.,7.])
    for index,name in enumerate('xyz'):
        getattr(axes,'set_'+name+'scale')(scale,**OPTIONS[scale])
        getattr(axes,'set_'+name+'lim')(limits[::-1] if reverse and index==1 else limits)
    axes.M=axes.get_proj()
    axes.invM=np.linalg.inv(axes.M)
    with ExitStack() as guards:
        if '+gx.' in matplotlib.__version__:
            from mpl_toolkits.mplot3d.axis3d import Axis
            from mpl_toolkits.mplot3d import proj3d
            guards.enter_context(patch.object(Axis,'active_pane',side_effect=AssertionError('old pane solver used')))
            guards.enter_context(patch.object(proj3d,'inv_transform',side_effect=AssertionError('old inverse projection used')))
            guards.enter_context(patch.object(type(axes),'_get_w_centers_ranges',side_effect=AssertionError('old range geometry used')))
        eye=axes._get_camera_loc().tolist()
        points=[]
        for x,y in [(-.08,.06),(0.,0.),(.09,-.04)]:
            point,pane=axes._calc_coord(x,y)
            points.append([point.tolist(),int(pane)])
    return dict(eye=eye,points=points)


if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('--capture',action='store_true');args=p.parse_args()
    if args.capture:
        assert matplotlib.__version__=='3.11.2'
        cases=[]
        for vertical in range(3):
            for scale in OPTIONS:
                for projection in ['persp','ortho']:
                    for angles in [[24.,-73.,17.],[0.,0.,0.],[90.,0.,0.]]:
                        for reverse in [False,True]:
                            inputs=[vertical,scale,projection,angles,reverse]
                            cases.append(dict(inputs=inputs,result=query(inputs)))
        FIXTURE.write_text(json.dumps({'version':matplotlib.__version__,'cases':cases},indent=2)+'\n',encoding='utf-8',newline='\n')
    else:
        cases=json.loads(FIXTURE.read_text())['cases']
        for case in cases:
            actual=query(case['inputs']);expected=case['result']
            np.testing.assert_allclose(actual['eye'],expected['eye'],rtol=3e-11,atol=3e-11,err_msg=str(case['inputs']))
            for (point,pane),(ref,idx) in zip(actual['points'],expected['points']):
                assert pane==idx,(case['inputs'],pane,idx)
                np.testing.assert_allclose(point,ref,rtol=3e-11,atol=3e-11,err_msg=str(case['inputs']))
    print(dict(cases=len(cases),points=3*len(cases),captured=args.capture))
