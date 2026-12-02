"""Freeze builtin Eng/Logit formatter outputs from the independent official install."""
import hashlib
import itertools
import json
import locale
from pathlib import Path
from unittest.mock import patch

import matplotlib
import matplotlib.ticker as ticker
import numpy as np

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / 'tests/fixtures/extended-formatter-oracle'

def main():
    assert matplotlib.__version__ == '3.11.2'
    cases = []
    views = [(-1.2e6, 2.3e6), (1e9, 1e9 + 12), (-1e9-12, -1e9),
             (-1e-12, 1e-12), (-1e32, 1e32), (0., 1.), (999.9, 1000.1)]
    for view, unit, places, sep, math, minus, mode in itertools.product(
            views, ['', 'Hz'], [None, 0, 2, 6], [' ', '\u2009'], [False, True],
            [False, True], ['disabled', 'auto', 'fixed']):
        locs = np.linspace(*view, 7)
        offset = {'disabled': False, 'auto': True, 'fixed': 123.}[mode]
        f = ticker.EngFormatter(unit, places, sep, useMathText=math, usetex=False, useOffset=offset)
        f.create_dummy_axis(); f.axis.set_view_interval(*view)
        with matplotlib.rc_context({'axes.unicode_minus': minus}):
            labels=f.format_ticks(locs); edge=f.get_offset()
        cases.append(dict(view=view, locations=locs.tolist(), formatter=dict(
            kind='engineering',unit=unit,places=places,separator=sep,math_text=math,
            unicode_minus=minus,offset_mode=mode,offset_value=123.), labels=labels,offset=edge,
            state=dict(offset=f.offset,_orderOfMagnitude=f._orderOfMagnitude,_format=f._format)))
    groups=[[],[.5],[0.,1.,-.1,1.1], [.00001,.0001,.001,.01,.1,.5,.9,.99,.999],
            [.02,.03,.04,.06,.07,.08], [.91,.92,.94,.96,.97,.98],
            np.linspace(.21,.79,12).tolist(), [.49999,.5,.50001]]
    for locs, minor, overline, half, threshold, number in itertools.product(
            groups,[False,True],[False,True],[r'\frac{1}{2}','0.5'],[6,25],[0,3,6]):
        f=ticker.LogitFormatter(minor=minor,use_overline=overline,one_half=half,minor_threshold=threshold,minor_number=number)
        labels=f.format_ticks(locs)
        cases.append(dict(view=(0.,1.),locations=locs,formatter=dict(kind='logit',minor=minor,use_overline=overline,one_half=half,minor_threshold=threshold,minor_number=number),labels=labels,offset='',state=dict(_labelled=sorted(f._labelled))))
    locales=[dict(decimal_point='.',thousands_sep='',grouping=[]),
             dict(decimal_point=',',thousands_sep='.',grouping=[3,0]),
             dict(decimal_point='.',thousands_sep=',',grouping=[3,2,0]),
             dict(decimal_point=',',thousands_sep=' ',grouping=[3,127])]
    for view, math, tex, minus, mode, loc in itertools.product(
            views,[False,True],[False,True],[False,True],['disabled','auto','fixed'],locales):
        positions=np.linspace(*view,7)
        f=ticker.ScalarFormatter(useOffset={'disabled':False,'auto':True,'fixed':123.}[mode],useMathText=math,usetex=tex,useLocale=True)
        f.create_dummy_axis();f.axis.set_view_interval(*view)
        conv=locale.localeconv();conv.update(loc)
        with matplotlib.rc_context({'axes.unicode_minus':minus}),patch.object(locale,'localeconv',return_value=conv):
            labels=f.format_ticks(positions);edge=f.get_offset()
        cases.append(dict(view=view,locations=positions.tolist(),formatter=dict(kind='scalar',offset_mode=mode,offset_value=123.,math_text=math,use_tex=tex,unicode_minus=minus,use_locale=True,locale=loc),labels=labels,offset=edge,state=dict(offset=f.offset,_orderOfMagnitude=f._orderOfMagnitude,_format=f._format)))
    values=[-1e20,-123456.789,-1.25,-.00001234,-0.,0.,.0001,.125,1.,12.5,12345.678,1e20]
    percent=['%.2f','%g','%+.4e','v=%12.3f%%','%#g','%#.0e','%08.2f','%-10g','% .0f','%d','%.5d','%r','%12.5s','%.10g']
    braces=['{x:.2f}','{x:g}','{x:+.4e}','v={x:12.3f}%','{x:#g}','{x:#.0e}','{x:08.2f}',
            '{x:<10g}','{x: .0f}','{x!r}','{x!s:12.5}','{x:.10g}','{x:,.2f}',
            '{x:020,.2f}','{x:_}','{x:*^20.3f}','{pos:03d}:{x}','{pos:#x}',
            '{{{x.real}}} / {x.imag} / {pos.denominator}', '{x:.{pos}f}', '{x:z.2f}', '{x:.3}',
            'literal-hyphen:{x:-^20.1f}', '{pos:08_b}', '{pos:08_o}', '{pos:#08X}']
    for precision,kind,flags in itertools.product([0,1,2,5,9],['f','e','g','G',''],['','+','#','z']):
        braces.append('{x:'+flags+'.'+str(precision)+kind+'}')
    for kind,templates in [('format_str',percent),('str_method',braces)]:
        for template,minus in itertools.product(templates,[False,True]):
            f=(ticker.FormatStrFormatter if kind=='format_str' else ticker.StrMethodFormatter)(template)
            with matplotlib.rc_context({'axes.unicode_minus':minus}):labels=f.format_ticks(np.array(values))
            cases.append(dict(view=(-1.,1.),locations=values,formatter=dict(kind=kind,format=template,unicode_minus=minus),labels=labels,offset='',state={}))
    integer_groups=[('int64',[-2**63,2**63-1,2**53+1,-2**53-3,3,-2,0]),
                    ('uint64',[2**64-1,2**63+1,2**53+3,0,1,3]),
                    ('int32',[-2**31,2**31-1,1,4,-3]),('int8',[-128,127,-3,0,2])]
    for (dtype,values),bins,kind,template in itertools.product(integer_groups,[None,2,3,8],['format_str','str_method'],['d','r','s','x']):
        source=np.asarray(values,dtype=dtype)
        positions=ticker.FixedLocator(source,nbins=bins).tick_values(-1.,1.)
        template=('%'+template if kind=='format_str' else ('{x!'+template+'}' if template in ('r','s') else '{x:'+template+'}'))
        f=(ticker.FormatStrFormatter if kind=='format_str' else ticker.StrMethodFormatter)(template)
        with matplotlib.rc_context({'axes.unicode_minus':True}):labels=f.format_ticks(positions)
        cases.append(dict(view=(-1.,1.),locations=values,integer_dtype=dtype,bins=bins,expected_locations=positions.tolist(),formatter=dict(kind=kind,format=template,unicode_minus=True,value_type=dtype),labels=labels,offset='',state={}))
    for dtype,view,mode,count,math,weak in itertools.product(
            ['float16','float32'],[(-10.,10.),(1000.,1003.),(.001,.1),(1e-6,9e-6),(1.,1.001)],
            ['disabled','auto','fixed'],[1,2,7],[False,True],[False,True]):
        positions=np.linspace(*view,count).astype(dtype)
        f=ticker.ScalarFormatter(useOffset={'disabled':False,'auto':True,'fixed':.125}[mode],useMathText=math,usetex=False)
        f.create_dummy_axis();f.axis.set_view_interval(*(view if weak else np.asarray(view)))
        case=dict(view=view,locations=positions.astype(np.float64).tolist(),formatter=dict(kind='scalar',value_type=dtype,weak_view=weak,offset_mode=mode,offset_value=.125,math_text=math))
        with matplotlib.rc_context({'axes.unicode_minus':True}),np.errstate(all='ignore'):
            try:labels=f.format_ticks(positions);edge=f.get_offset()
            except Exception as error:case['expected_error']=type(error).__name__
            else:case.update(labels=labels,offset=edge,state=dict(offset=float(f.offset),_orderOfMagnitude=f._orderOfMagnitude,_format=f._format))
        cases.append(case)
    for dtype,locs,minor,overline,number in itertools.product(['float16','float32'],groups,[False,True],[False,True],[3,6]):
        positions=np.asarray(locs,dtype=dtype)
        f=ticker.LogitFormatter(minor=minor,use_overline=overline,minor_number=number)
        case=dict(view=(0.,1.),locations=positions.astype(np.float64).tolist(),formatter=dict(kind='logit',value_type=dtype,minor=minor,use_overline=overline,minor_number=number))
        with np.errstate(all='ignore'):
            try:labels=f.format_ticks(positions)
            except Exception as error:case['expected_error']=type(error).__name__
            else:case.update(labels=labels,offset='',state=dict(_labelled=sorted(map(float,f._labelled))))
        cases.append(case)
    OUT.mkdir(parents=True,exist_ok=True)
    text=json.dumps(cases,ensure_ascii=False,indent=2)+'\n'
    (OUT/'cases.json').write_text(text,encoding='utf-8',newline='\n')
    manifest=dict(upstream=matplotlib.__version__,source_sha256=hashlib.sha256(Path(ticker.__file__).read_bytes()).hexdigest(),cases=len(cases),labels=sum(len(c.get('labels',[])) for c in cases),errors=sum('expected_error' in c for c in cases),fixture_sha256=hashlib.sha256(text.encode()).hexdigest())
    (OUT/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n',encoding='utf-8',newline='\n')
    print(json.dumps(manifest))

if __name__=='__main__':main()
