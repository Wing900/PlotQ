"""Independent official vector comparison including exact font resources."""
import argparse
import hashlib
import json
from pathlib import Path
import sys
from unittest.mock import patch


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--site',type=Path,required=True)
    parser.add_argument('--report',type=Path,required=True)
    args=parser.parse_args();sys.path.insert(0,str(args.site.resolve()))
    import numpy as np
    import matplotlib as mpl
    mpl.rcdefaults();mpl.use('module://matplotlib_gx.frontend.backend',force=True)
    from matplotlib import pyplot as plt,font_manager
    from matplotlib_gx import _native
    from matplotlib_gx.frontend.scientific_fonts import extended_declarations
    fixture=Path(__file__).resolve().parents[1]/'tests/fixtures/scientific-extended-oracle/cases.json'
    rows=json.loads(fixture.read_text(encoding='utf-8'))['cases']
    records,_,_=extended_declarations({})
    primary=Path(font_manager.findfont('DejaVu Sans'))
    faces=[hashlib.sha256(primary.read_bytes()).hexdigest()]+[record[2] for record in records]
    figure=plt.figure(figsize=(1,1));glyphs=0
    with patch('matplotlib._mathtext.Parser.parse',side_effect=AssertionError('Python MathText forbidden')):
        for index,row in enumerate(rows):
            figure.set_dpi(row['dpi']);renderer=figure.canvas.get_renderer()
            prop=font_manager.FontProperties(family='DejaVu Sans',size=row['size'],math_fontfamily=row['family'])
            try:
                product=renderer.numeric_math(row['text'],prop)
                np.testing.assert_array_equal([product.width,product.height,product.depth],row['box'])
                assert len(product.raw_glyphs)==len(row['glyphs'])
                for actual,expected in zip(product.raw_glyphs,row['glyphs']):
                    assert actual[:2]==(expected['codepoint'],expected['glyph']),(actual,expected)
                    assert faces[actual[5]]==expected['face'],(actual,expected,faces[actual[5]])
                    np.testing.assert_allclose(actual[2:5],[expected['size'],expected['x'],expected['y']],rtol=0,atol=2e-12)
                    glyphs+=1
                np.testing.assert_allclose(product.rects,row['rects'],rtol=0,atol=2e-12)
            except Exception:
                print('FAILED',index,row['text'],row['family'],row['size'],row['dpi']);raise
    plt.close(figure)
    from matplotlib_gx.frontend.numeric_math import VectorParse
    draws=0
    with patch('matplotlib._mathtext.Parser.parse',side_effect=AssertionError('Python MathText forbidden')), \
         patch.object(VectorParse,'glyphs',property(lambda _: (_ for _ in ()).throw(AssertionError('Python glyph loop forbidden')))):
        for family in sorted({row['family'] for row in rows}):
            for angle in [0,17.3,45,90,123,180,270,315]:
                figure=plt.figure(figsize=(3,3),dpi=100)
                figure.text(.5,.5,r'$1.25$ µV / $1\times10^{3}$',
                    fontsize=16,math_fontfamily=family,rotation=angle,ha='center',va='center')
                figure.canvas.draw();first=figure.canvas.buffer_rgba().copy()
                figure.canvas.draw();np.testing.assert_array_equal(first,figure.canvas.buffer_rgba())
                assert np.any(first[:,:,:3]<240)
                plt.close(figure);draws+=1
    report=dict(vectors=len(rows),glyphs=glyphs,exact_face_identity=True,python_math_parser_calls=0,
        mixed_font_draw_cases=draws,repeated_draw_pixel_identity=True,python_glyph_loop_calls=0,
        native_sha256=hashlib.sha256(Path(_native.__file__).read_bytes()).hexdigest(),
        oracle_sha256=hashlib.sha256(fixture.read_bytes()).hexdigest())
    args.report.write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8',newline='\n');print(json.dumps(report,indent=2))


if __name__=='__main__':main()
