"""Check real statically built formatter methods against independent fixtures."""
import argparse
import ast
from collections import Counter
import hashlib
import inspect
import json
from pathlib import Path
import sys
import tempfile
import textwrap


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--matplotlib-site',type=Path,required=True)
    parser.add_argument('--native-site',type=Path,required=True)
    parser.add_argument('--recipe',type=Path,required=True)
    parser.add_argument('--report',type=Path,required=True)
    parser.add_argument('--scope',choices=['all','scalar'],default='all')
    args=parser.parse_args()
    sys.path[:0]=[str(args.matplotlib_site.resolve()),str(args.native_site.resolve())]
    import matplotlib as mpl
    from matplotlib import ticker
    import numpy as np
    from matplotlib_gx import _native
    assert mpl.__version__.startswith('3.11.2+gx.'),mpl.__version__
    recipe=json.loads(args.recipe.read_text(encoding='utf-8'))
    for symbol,body in recipe['methods'].items():
        owner,name=symbol.split('.')
        method=getattr(getattr(ticker,owner),name)
        source=ast.parse(textwrap.dedent(inspect.getsource(method))).body[0]
        statements=source.body
        if isinstance(statements[0],ast.Expr) and isinstance(statements[0].value,ast.Constant) and isinstance(statements[0].value.value,str):
            statements=statements[1:]
        assert [ast.dump(node) for node in statements]==[ast.dump(node) for node in ast.parse(body).body],symbol
    calls=Counter()
    original=_native.ticker_query
    def observed(declaration):
        calls[declaration.get('stage',declaration['operation'])]+=1
        return original(declaration)
    _native.ticker_query=observed
    root=Path(__file__).resolve().parents[1]
    results={}
    try:
        from scalar_format_stage_oracle import capture as scalar_format
        from scalar_selection_stage_oracle import capture as scalar_selection
        from scalar_predicate_oracle import capture as scalar_predicate
        from logit_selection_oracle import capture as logit_float
        from logit_integer_selection_oracle import capture as logit_integer
        scalar_methods=dict(_compute_offset=lambda f:f._compute_offset(),
                            _set_order_of_magnitude=lambda f:f._set_order_of_magnitude())
        checks=[('scalar-format',scalar_format,'scalar-format-stages.json',lambda f:f._set_format()),
                ('scalar-selection',scalar_selection,'scalar-selection-stages.json',scalar_methods),
                ('scalar-predicate',scalar_predicate,'scalar-predicate.json',scalar_methods),
                ('logit-float',logit_float,'logit-selection.json',lambda f,x:f.set_locs(x)),
                ('logit-integer',logit_integer,'logit-integer-selection.json',lambda f,x:f.set_locs(x))]
        if args.scope == 'scalar':
            checks = [check for check in checks if check[0].startswith('scalar-')]
        with tempfile.TemporaryDirectory(prefix='gx-formatter-source-checks-') as temporary:
            for name,check,fixture,implementation in checks:
                report=Path(temporary)/(name+'.json')
                check(root/'tests/fixtures'/fixture,implementation,report)
                results[name]=json.loads(report.read_text(encoding='utf-8'))
        trace=[]
        class Hooked(ticker.ScalarFormatter):
            def _compute_offset(self):
                trace.append('offset');return super()._compute_offset()
            def _set_order_of_magnitude(self):
                trace.append('order');return super()._set_order_of_magnitude()
            def _set_format(self):
                trace.append('format');return super()._set_format()
        formatter=Hooked();formatter.create_dummy_axis();formatter.axis.set_view_interval(10000.,10003.)
        formatter.format_ticks(np.array([10000.,10001.,10002.,10003.]))
        assert trace==['offset','order','format'],trace
        trace=[]
        class CustomLabel(ticker.LogitFormatter):
            def __call__(self,value,pos=None):
                trace.append([float(value),pos]);return f'custom-{pos}'
        formatter=CustomLabel(minor=True,minor_number=1)
        assert formatter.format_ticks(np.array([.13,.25,.4]))==['custom-0','custom-1','custom-2']
        assert trace==[[.13,0],[.25,1],[.4,2]],trace
        mpl.use('agg',force=True)
        import matplotlib.pyplot as plt
        figure,axes=plt.subplots()
        axes.plot([0.,1.],[0.,1.]);figure.canvas.draw()
        assert any(tick.get_text() for tick in axes.get_xticklabels())
        plt.close(figure)
        if args.scope == 'all':
            figure,axes=plt.subplots()
            axes.plot([.01,.2,.8,.99],[0.,1.,2.,3.])
            axes.set_xscale('logit')
            for limits in [(.001,.999),(.1,.9),(.9,.1)]:
                before=calls['logit_ideal']
                axes.set_xlim(limits)
                figure.canvas.draw()
                assert calls['logit_ideal'] > before
                assert any(tick.get_text() for tick in axes.get_xticklabels())
            plt.close(figure)
    finally:
        _native.ticker_query=original
    required={'cast_offset','subtract_cast','normalize','precision','predicate_cast','predicate_compare',
              'offset_visible_candidate','order_selected','logit_ideal','logit_spacing','logit_sort','logit_tail'}
    if args.scope == 'scalar':
        required = {stage for stage in required if not stage.startswith('logit_')}
    assert required<=calls.keys(),required-calls.keys()
    result=dict(scope=args.scope,matplotlib=mpl.__version__,cases=sum(value['cases'] for value in results.values()),checks=results,
                methods=sorted(recipe['methods']),stage_calls=dict(sorted(calls.items())),
                source_sha256=hashlib.sha256(Path(ticker.__file__).read_bytes()).hexdigest(),
                native_sha256=hashlib.sha256(Path(_native.__file__).read_bytes()).hexdigest(),
                recipe_sha256=hashlib.sha256(args.recipe.read_bytes()).hexdigest(),virtual_dispatch=True,agg_draw=True,
                logit_draws=3 if args.scope == 'all' else 0)
    args.report.write_text(json.dumps(result,indent=2)+'\n',encoding='utf-8',newline='\n')
    print(json.dumps(dict(cases=result['cases'],methods=result['methods'],virtual_dispatch=True,agg_draw=True)))


if __name__=='__main__':main()
