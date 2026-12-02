"""Real-wheel numeric MathText vectors and rule rectangle coverage."""
import argparse
import hashlib
import itertools
import json
import math
from pathlib import Path
import sys
from unittest.mock import patch


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--site',type=Path,required=True)
    parser.add_argument('--report',type=Path,required=True)
    args=parser.parse_args()
    sys.path.insert(0,str(args.site.resolve()))
    import numpy as np
    import matplotlib as mpl
    mpl.use('module://matplotlib_gx.frontend.backend',force=True)
    from matplotlib import pyplot as plt,font_manager
    from matplotlib_gx import _native
    source=Path(__file__).resolve().parents[1]/'tests/fixtures/scientific-extended-oracle/cases.json'
    cases=json.loads(source.read_text(encoding='utf-8'))['cases']
    vectors=0
    fig=plt.figure(figsize=(1,1))
    with patch('matplotlib._mathtext.Parser.parse',side_effect=AssertionError('Python MathText forbidden')):
        for row in cases:
            if not row['text'].startswith(r'$\mathdefault{'):continue
            fig.set_dpi(row['dpi'])
            renderer=fig.canvas.get_renderer()
            prop=font_manager.FontProperties(size=row['size'],math_fontfamily=row['family'])
            product=renderer.numeric_math(row['text'],prop)
            np.testing.assert_array_equal([product.width,product.height,product.depth],row['box'])
            assert len(product.raw_glyphs)==len(row['glyphs'])
            for actual,expected in zip(product.raw_glyphs,row['glyphs']):
                assert actual[:2]==(expected['codepoint'],expected['glyph'])
                np.testing.assert_allclose(actual[2:5],[expected['size'],expected['x'],expected['y']],rtol=0,atol=2e-12)
                assert actual[5]==0
            np.testing.assert_allclose(product.rects,row['rects'],rtol=0,atol=2e-12)
            vectors+=1
    plt.close(fig)
    lines=_native.LineSession()
    renderer=_native.FigureRenderer(lines)
    fills=_native.FillSession();renderer.bind_fills(fills)
    path=Path(font_manager.findfont('DejaVu Sans'))
    renderer.configure_target(96,96,100.,(255,255,255,255),str(path),hashlib.sha256(path.read_bytes()).hexdigest())
    generation=renderer.measure_scientific(r'$\mathdefault{1}$',10.,'cm',[])[5]
    coverage=[]
    overlay=dict(kind='rect',bounds=(40.,40.,65.,60.),color=(0.,0.,1.,.5),clip=None)
    for angle,height,alpha,clip,front in itertools.product([0.,17.3,45.,90.,123.,180.,270.],[.625,1.4193142361111113,2.5],
            [255,128],[None,(38.,42.,55.,54.)],[False,True]):
        anchor=np.array([48.25,48.75]);x,y,width=-15.,-height/2.,30.
        radians=math.radians(angle);c,s=math.cos(radians),math.sin(radians)
        transform=np.array([[c,-s],[s,c]])
        corners=np.array([[x,y],[x+width,y],[x+width,y+height],[x,y+height]])@transform.T+anchor
        identifier=fills.create_collection([corners],(255,0,0,alpha))
        rule=dict(kind='scientific_text',position=tuple(anchor),angle=angle,color=(1.,0.,0.,alpha/255),
            glyphs=[],rules=[(x,y,width,height)],font_generation=generation,clip=clip)
        filled=dict(kind='fill',id=identifier,ranges=(0.,96.,0.,96.),clip=clip)
        def draw(item):
            renderer.draw_frame(lines,dict(items=[overlay,item] if front else [item,overlay],fills=fills))
            return renderer.readback_rgba().copy()
        actual=draw(rule);expected=draw(filled)
        difference=np.abs(actual.astype(int)-expected.astype(int))
        coverage.append(dict(angle=angle,height=height,alpha=alpha,clip=clip,front=front,
            differing_channels=int(np.count_nonzero(difference)),maximum_channel_error=int(difference.max())))
        fills.remove_collection(identifier)
    # Stale font resources must fail before framebuffer publication.
    before=renderer.readback_rgba().copy()
    stale=dict(rule,font_generation=generation-1)
    try:renderer.draw_frame(lines,dict(items=[stale],fills=fills))
    except ValueError as error:assert 'stale font generation' in str(error)
    else:raise AssertionError('stale resource accepted')
    np.testing.assert_array_equal(renderer.readback_rgba(),before)
    renderer.close();fills.close();lines.close()
    report=dict(vectors=vectors,rule_cases=len(coverage),exact_rule_cases=sum(row['differing_channels']==0 for row in coverage),
        max_rule_channel_error=max(row['maximum_channel_error'] for row in coverage),stale_resource_rollback=True,
        native_sha256=hashlib.sha256(Path(_native.__file__).read_bytes()).hexdigest(),coverage=coverage)
    args.report.write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8',newline='\n')
    print(json.dumps({key:value for key,value in report.items() if key!='coverage'},indent=2))


if __name__=='__main__':main()
