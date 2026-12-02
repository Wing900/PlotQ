"""Real-wheel native scientific composition and arbitrary-angle draw gate."""
import argparse
import hashlib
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
    from matplotlib import pyplot as plt
    from matplotlib_gx import _native
    from matplotlib_gx.frontend import semantics
    from matplotlib_gx.frontend.numeric_math import VectorParse
    describe=semantics._text

    def expanded(artist,renderer):
        result=[]
        for item in describe(artist,renderer):
            if item['kind']!='scientific_text':
                result.append(item)
                continue
            angle=math.radians(item['angle'])
            cosine,sine=math.cos(angle),math.sin(angle)
            x,y=item['position']
            for code,glyph,size,ox,oy,_face in item['glyphs']:
                result.append(dict(kind='text',text=chr(code),size=size,
                    position=(x+ox*cosine-oy*sine,y+ox*sine+oy*cosine),
                    ha='left',va='baseline',angle=item['angle'],
                    color=item['color'],clip=item['clip']))
        return result

    angles=[0,17.3,45,90,123,180,270,315]
    hashes=[]
    with patch('matplotlib._mathtext.Parser.parse',side_effect=AssertionError('Python MathText forbidden')):
        for angle in angles:
            figure=plt.figure(figsize=(3,3),dpi=100)
            figure.text(.5,.5,'plain\n$\\mathdefault{1.2\\times10^{-3}}$',
                fontsize=16,rotation=angle,ha='center',va='center')
            with patch.object(VectorParse,'glyphs',property(lambda _: (_ for _ in ()).throw(AssertionError('Python glyph adapter forbidden')))):
                figure.canvas.draw()
            actual=figure.canvas.buffer_rgba().copy()
            with patch.object(semantics,'_text',side_effect=expanded):
                figure.canvas.draw()
                expected=figure.canvas.buffer_rgba().copy()
            np.testing.assert_array_equal(actual,expected,err_msg=f'angle {angle}')
            assert np.any(actual[:,:,:3]<240)
            hashes.append(hashlib.sha256(actual.tobytes()).hexdigest())
            plt.close(figure)
    assert len(set(hashes))==len(angles)
    report=dict(angles=angles,pixel_equivalent_to_independent_glyph_origins=True,
        python_math_parser_calls=0,python_glyph_compatibility_calls=0,
        pixel_sha256=hashes,native_sha256=hashlib.sha256(Path(_native.__file__).read_bytes()).hexdigest())
    args.report.write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8',newline='\n')
    print(json.dumps(report,indent=2))


if __name__=='__main__':main()
