"""Scalar batch/stage convergence beyond the removed 100-decimal ceiling."""
import argparse
import hashlib
import json
from pathlib import Path


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--fixture',type=Path,required=True)
    parser.add_argument('--site',type=Path)
    parser.add_argument('--report',type=Path)
    args=parser.parse_args()
    if not args.site:
        import matplotlib as mpl
        import numpy as np
        from matplotlib.ticker import ScalarFormatter
        assert mpl.__version__=='3.11.2'
        rows=[]
        for exponent in [-100,-120,-200,-300,-320]:
            values=[10.**exponent,2*10.**exponent]
            for scientific in [False,True]:
                for offset in [False,True]:
                    formatter=ScalarFormatter(useOffset=offset,useMathText=False,usetex=False)
                    formatter.create_dummy_axis();formatter.axis.set_view_interval(*values)
                    formatter.set_scientific(scientific)
                    with np.errstate(all='ignore'):
                        labels=formatter.format_ticks(np.asarray(values));edge=formatter.get_offset()
                    rows.append(dict(locations=values,scientific=scientific,use_offset=offset,
                                     labels=labels,edge=edge,format=formatter._format,
                                     offset=float(formatter.offset),order=formatter._orderOfMagnitude))
        args.fixture.write_text(json.dumps(dict(cases=rows),indent=2)+'\n',encoding='utf-8',newline='\n')
        print('captured',len(rows));return
    import sys
    sys.path.insert(0,str(args.site.resolve()))
    from matplotlib_gx import _native
    rows=json.loads(args.fixture.read_text(encoding='utf-8'))['cases']
    session=_native.NativeFigureSession()
    for index,row in enumerate(rows):
        result=session.query_axis(dict(view=tuple(row['locations']),locator=dict(kind='fixed',locations=row['locations']),
            formatter=dict(kind='scalar',scientific=row['scientific'],offset_mode='auto' if row['use_offset'] else 'disabled')))
        state=result['formatter_state']
        actual=dict(labels=result['labels'],edge=result['offset'],format=state['_format'],offset=state['offset'],order=state['_orderOfMagnitude'])
        assert actual=={key:row[key] for key in actual},(index,actual,row)
    result=dict(cases=len(rows),oracle_sha256=hashlib.sha256(args.fixture.read_bytes()).hexdigest(),
                native_sha256=hashlib.sha256(Path(_native.__file__).read_bytes()).hexdigest())
    args.report.write_text(json.dumps(result,indent=2)+'\n',encoding='utf-8',newline='\n')
    print(result)


if __name__=='__main__':main()
