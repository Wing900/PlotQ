"""Independent original/static Agg draw pixels for public native Text geometry."""
import argparse
import hashlib
import json
from pathlib import Path
import sys


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--site',type=Path)
    parser.add_argument('--oracle',type=Path,required=True)
    parser.add_argument('--report',type=Path)
    args=parser.parse_args()
    if args.site:sys.path.insert(0,str(args.site.resolve()))
    import numpy as np
    import matplotlib as mpl
    from matplotlib.figure import Figure
    from matplotlib.backends.backend_agg import FigureCanvasAgg
    if not args.site:assert mpl.__version__=='3.11.2'
    frames=[]
    for i in range(6):
        figure=Figure(figsize=(4,3),dpi=100)
        canvas=FigureCanvasAgg(figure)
        axes=figure.subplots()
        axes.plot([1,2,3,4],[1e6,1e6+2,1e6+1,1e6+4],color='#345678')
        if i%2:axes.set_xscale('log')
        axes.set_xlabel('horizontal\nlabel')
        axes.set_ylabel('vertical',rotation=17.3 if i%2 else 90)
        axes.set_title('center')
        axes.set_title('left',loc='left')
        figure.text(.5,.5,'plain\n$\\frac{1}{2}$',rotation=i*47.3,ha='center',va='center',
                    fontfamily=['DejaVu Sans','DejaVu Serif','DejaVu Sans Mono'][i%3])
        canvas.draw()
        frames.append(np.asarray(canvas.buffer_rgba()).copy())
    if not args.site:
        np.savez_compressed(args.oracle,**{str(i):frame for i,frame in enumerate(frames)})
    else:
        expected=np.load(args.oracle)
        for i,frame in enumerate(frames):
            np.testing.assert_array_equal(frame,expected[str(i)])
        report=dict(matplotlib=mpl.__version__,frames=len(frames),exact_pixels=True,
            oracle_sha256=hashlib.sha256(args.oracle.read_bytes()).hexdigest())
        args.report.write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8',newline='\n')
        print(json.dumps(report,indent=2))


if __name__=='__main__':main()
