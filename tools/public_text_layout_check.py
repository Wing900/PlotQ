"""Public Text geometry against unchanged Matplotlib with renderer measurements."""
import argparse
import hashlib
import itertools
import inspect
import json
from pathlib import Path
import sys


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--site',type=Path,required=True)
    parser.add_argument('--report',type=Path,required=True)
    parser.add_argument('--oracle-output',type=Path)
    parser.add_argument('--static-oracle',type=Path)
    args=parser.parse_args()
    sys.path.insert(0,str(args.site.resolve()))
    import numpy as np
    import matplotlib as mpl
    from matplotlib.figure import Figure
    from matplotlib.backends.backend_agg import RendererAgg
    from matplotlib_gx import _native
    from matplotlib_gx.facade_text import get_layout
    if args.static_oracle:
        from matplotlib.text import Text
        assert 'facade_text' in inspect.getsource(Text._get_layout)
        oracle=json.loads(args.static_oracle.read_text(encoding='utf-8'))
    else:
        assert mpl.__version__=='3.11.2'
        oracle=[]
    figure=Figure(figsize=(4,3),dpi=123.4)
    renderer=RendererAgg(500,400,figure.dpi)
    artist=figure.text(.5,.5,'')
    texts=['','Hello','Tall\n\nletters',r'$\frac{1}{2}$',r'$\overline{1.2}$','one\n$10^{-3}$']
    matrix=itertools.product(['DejaVu Sans','DejaVu Serif','DejaVu Sans Mono','STIXGeneral'],
        [0,17.3,90,179.9,270,359.],['left','center','right'],
        ['top','bottom','center','baseline','center_baseline'],['default','anchor','xtick','ytick'])
    count=0
    for index,(family,angle,ha,va,mode) in enumerate(matrix):
        artist.set(text=texts[index%len(texts)],fontfamily=family,fontsize=8.5+(index%3)*3.1,
            rotation=angle,horizontalalignment=ha,verticalalignment=va,rotation_mode=mode,
            multialignment=['left','center','right'][index%3],linespacing=['normal',.75,1.8][index%3])
        if args.static_oracle:
            expected=oracle[index]
            actual=artist._get_layout(renderer)
        else:
            standard=artist._get_layout(renderer)
            expected=[list(standard[0].bounds),standard[1],standard[2]]
            oracle.append(expected)
            actual=get_layout(artist,renderer)
        np.testing.assert_allclose(actual[0].bounds,expected[0],rtol=0,atol=3e-11)
        assert [line[0] for line in actual[1]]==[line[0] for line in expected[1]]
        for a,b in zip(actual[1],expected[1]):
            np.testing.assert_allclose([*a[1],*a[2]],[*b[1],*b[2]],rtol=0,atol=3e-11)
        np.testing.assert_allclose(actual[2],expected[2],rtol=0,atol=3e-11)
        count+=1
    report=dict(matplotlib=mpl.__version__,actual_renderer='Agg hinting retained',cases=count,
        native_sha256=hashlib.sha256(Path(_native.__file__).read_bytes()).hexdigest(),
        status='static public Text method parity' if args.static_oracle else 'direct public provider parity; static recipe not yet enabled')
    if args.oracle_output:
        args.oracle_output.write_text(json.dumps(oracle)+'\n',encoding='utf-8',newline='\n')
    args.report.write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8',newline='\n')
    print(json.dumps(report,indent=2))


if __name__=='__main__':main()
