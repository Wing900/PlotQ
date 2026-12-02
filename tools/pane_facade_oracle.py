"""Emit Rust contracts from the independently captured official pane fixture.
First run baseline Python tests/python/native_pane_facade.py --capture.
"""
import json
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
cases=json.loads((ROOT/'tests/fixtures/pane-facade.json').read_text())['cases']
def rust(value):
    return '['+', '.join(rust(x) for x in value)+']' if isinstance(value,list) else repr(float(value))
scales={'linear':'BuiltinTransform::Separable(Scale::Linear)','log':'BuiltinTransform::Separable(Scale::log(2.).unwrap())','symlog':'BuiltinTransform::SymLog {base:10.,threshold:2.,linear_scale:1.}','asinh':'BuiltinTransform::Asinh {width:3.}','logit':'BuiltinTransform::Logit','function':'BuiltinTransform::Separable(Scale::Linear)'}
lines=['// Frozen official hover queries; generated from tests/fixtures/pane-facade.json.','use super::*;','use crate::solve::{camera3d::{standard::*,Projection3d},scale::{Scale,builtin::BuiltinTransform}};','fn close(a:f64,b:f64) {assert!((a-b).abs()<=3e-11+3e-11*b.abs(),"{a} != {b}");}','#[test] fn standard_pane_queries_match_official_oracle(){']
for index,case in enumerate(cases):
    vertical,scale,projection,angles,reverse=case['inputs']
    lim={'log':[.2,30.],'logit':[.02,.97]}.get(scale,[-3.,7.])
    limits=[lim,lim[::-1] if reverse else lim,lim]
    if scale=='function':limits=[[-x for x in pair] for pair in limits]
    proj='Projection3d::Orthographic' if projection=='ortho' else 'Projection3d::Perspective {focal_length:0.7}'
    focal='f64::INFINITY' if projection=='ortho' else '0.7'
    lines+=['{',f'let request=StandardCamera3dRequest {{limits:{rust(limits)},scales:[{scales[scale]};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,{vertical}).unwrap(),vertical_axis:{vertical},angles:{rust(angles)},distance:10.,projection:{proj}}};','let query=solve_standard_camera3d(request).unwrap();','let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));',f'let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,{focal}).unwrap();',f'for(a,b)in eye.into_iter().zip({rust(case["result"]["eye"])}){{close(a,b);}}']
    for (point,pane),(x,y) in zip(case['result']['points'],[(-.08,.06),(0.,0.),(.09,-.04)]):
        lines+=[f'let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,{str(reverse).lower()},false],eye,[{x},{y}],{focal}).unwrap();',f'assert_eq!(pane,{pane},"case {index}");','for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}']
        if scale=='function':lines+=['point=point.map(|value|-value);']
        lines+=[f'for(a,b)in point.into_iter().zip({rust(point)}){{close(a,b);}}']
    lines+=['}']
lines+=['}']
(ROOT/'src-core/gx-engine/src/solve/camera3d/pane_reference_cases.rs').write_text('\n'.join(lines)+'\n',encoding='utf-8',newline='\n')
print({'cases':len(cases)})
