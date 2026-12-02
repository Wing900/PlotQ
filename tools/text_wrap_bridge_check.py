"""Independent wrapping output, callback order and boundary geometry oracle."""
import argparse
import itertools
import json
from pathlib import Path
import sys


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--site',type=Path,required=True)
    parser.add_argument('--report',type=Path,required=True)
    parser.add_argument('--oracle-output', type=Path)
    parser.add_argument('--static-oracle', type=Path)
    args=parser.parse_args()
    records=[]
    oracle=json.loads(args.static_oracle.read_text(encoding='utf-8')) if args.static_oracle else None
    sys.path.insert(0,str(args.site.resolve()))
    import numpy as np
    from matplotlib.figure import Figure
    from matplotlib.text import Text
    from matplotlib.transforms import Bbox
    from matplotlib_gx import _native
    from matplotlib_gx import facade_text_wrap as native
    from matplotlib_gx.frontend.figure_authority import authority
    figure=Figure(figsize=(4,3),dpi=100)
    artist=figure.text(.5,.5,'',wrap=True)
    if oracle:
        import inspect
        assert 'facade_text_wrap' in inspect.getsource(Text._get_wrapped_text)
    cases=0
    for text,width in itertools.product(['','single','a b c',' a  b ','a b\n\nc d','漢字 words  longword'],
            [-1.,0.,1.,3.,8.,float('inf'),float('nan')]):
        artist.set_text(text)
        artist._get_wrap_line_width=lambda:width
        calls=[]
        def measure(candidate):
            calls.append(candidate)
            return len(candidate)*1.3+candidate.count('W')*.2
        artist._get_rendered_text_width=measure
        expected=artist._get_wrapped_text()
        expected_calls=calls.copy()
        if oracle:
            reference=oracle['wrapping'][cases]
            assert expected==reference['text']
            assert expected_calls==reference['calls']
        records.append(dict(text=expected,calls=expected_calls))
        calls.clear()
        actual=native.get_wrapped_text(artist)
        assert actual==expected,(text,width,actual,expected)
        assert calls==expected_calls,(text,width,calls,expected_calls)
        cases+=1
    del artist._get_wrap_line_width
    del artist._get_rendered_text_width
    geometry=0
    geometries=[]
    box=Bbox.from_extents(10,20,310,240)
    for angle,position in itertools.product([-45,0,10,45,90,180,270,359,400],[(50,70),(-20,0),(400,300)]):
        expected=Text._get_dist_to_box(artist,angle,*position,box)
        actual=native.get_dist_to_box(artist,angle,*position,box)
        np.testing.assert_allclose(actual,expected,rtol=0,atol=1e-11)
        if oracle:
            np.testing.assert_allclose(expected,oracle['geometry'][geometry],rtol=0,atol=1e-11)
        geometries.append(expected)
        geometry+=1
    for angle,alignment in itertools.product([0,17.3,90,270,359],['left','center','right']):
        artist.set(rotation=angle,horizontalalignment=alignment,rotation_mode='default')
        expected=artist._get_wrap_line_width()
        artist.set_rotation_mode('default')
        actual=native.get_wrap_line_width(artist)
        np.testing.assert_allclose(actual,expected,rtol=0,atol=1e-11)
        assert artist.get_rotation_mode()=='anchor'
        if oracle:
            np.testing.assert_allclose(expected,oracle['geometry'][geometry],rtol=0,atol=1e-11)
        geometries.append(expected)
        geometry+=1
    session=_native.NativeFigureSession()
    sentinel=RuntimeError('renderer sentinel')
    def fail(_):raise sentinel
    try:session.wrap_text('a b',10,fail)
    except RuntimeError as error:assert error is sentinel
    else:raise AssertionError('callback failure not propagated')
    def close(_):session.close();return 0.
    assert session.wrap_text('a b',10,close)=='a b'
    if args.oracle_output:
        args.oracle_output.write_text(json.dumps(dict(wrapping=records,geometry=geometries),ensure_ascii=False,indent=2)+'\n',encoding='utf-8',newline='\n')
    report=dict(static_source=bool(oracle),wrap_cases=cases,geometry_cases=geometry,callback_order=True,
                callback_error_identity=True,reentrant_close=True)
    args.report.write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8',newline='\n')
    print(json.dumps(report,indent=2))


if __name__=='__main__':main()
