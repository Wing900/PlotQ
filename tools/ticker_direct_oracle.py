"""Freeze direct published-state calls from independent Matplotlib 3.11.2."""
import argparse
import hashlib
import json
from pathlib import Path
import sys


def encode(value):
    import numpy as np
    if isinstance(value, np.ndarray):
        return {'array': value.tolist(), 'dtype': value.dtype.name}
    if isinstance(value, set):
        return {'set': sorted(value)}
    if isinstance(value, np.generic):
        return value.item()
    if isinstance(value, tuple):
        return {'tuple': list(value)}
    return value


def decode(value):
    import numpy as np
    if isinstance(value, dict):
        if 'array' in value:
            return np.array(value['array'], dtype=value['dtype'])
        if 'set' in value:
            return set(value['set'])
        if 'tuple' in value:
            return tuple(value['tuple'])
    return value


def capture(path):
    import matplotlib as mpl
    from matplotlib import ticker
    import numpy as np
    assert mpl.__version__ == '3.11.2'
    mpl.rcdefaults()
    rows = []
    for name in ['ScalarFormatter', 'EngFormatter', 'LogFormatter',
                 'LogFormatterExponent', 'LogFormatterMathtext',
                 'LogFormatterSciNotation', 'LogitFormatter']:
        for view, locs in [((0.01, .99), [.02, .13, .5, .87, .98]),
                           ((1, 100), [1, 2, 3, 10, 100]),
                           ((1e6, 1e6+4), [1e6, 1e6+1, 1e6+4])]:
            for changed_view in [False, True]:
                formatter = getattr(ticker, name)()
                formatter.create_dummy_axis()
                formatter.axis.set_view_interval(*view)
                formatter.set_locs(np.array(locs))
                if changed_view:
                    formatter.axis.set_view_interval(.1, 1000)
                state = {k: encode(v) for k, v in vars(formatter).items() if k != 'axis'}
                for value in [.001, .02, .13, .5, .98, 1., 2., 100., 1e6+1]:
                    for operation in (['call', 'data'] if name in ('ScalarFormatter', 'EngFormatter') else ['call']):
                        output = formatter(value) if operation == 'call' else formatter.format_data(value)
                        rows.append(dict(name=name, state=state, view=list(formatter.axis.get_view_interval()),
                                         operation=operation, value=value, output=output))
    path.write_text(json.dumps(dict(matplotlib=mpl.__version__, cases=rows), ensure_ascii=False, indent=2)+'\n',
                    encoding='utf-8', newline='\n')
    print('captured', len(rows))


def check(path, site, report):
    sys.path.insert(0, str(site.resolve()))
    import matplotlib as mpl
    from matplotlib import ticker
    from matplotlib_gx import _native
    from matplotlib_gx.facade_ticker import formatter_declaration
    mpl.rcdefaults()
    rows = json.loads(path.read_text(encoding='utf-8'))['cases']
    for index, row in enumerate(rows):
        formatter = getattr(ticker, row['name'])()
        formatter.create_dummy_axis()
        formatter.axis.set_view_interval(*row['view'])
        vars(formatter).update({k: decode(v) for k, v in row['state'].items()})
        declaration = formatter_declaration(formatter)
        declaration.update(operation=row['operation'], value=row['value'],
            current_offset=getattr(formatter, 'offset', 0), current_order=getattr(formatter, '_orderOfMagnitude', 0),
            current_format=getattr(formatter, '_format', ''), current_sublabels=(None if getattr(formatter, '_sublabels', None) is None else list(formatter._sublabels)),
            current_labelled=list(getattr(formatter, '_labelled', ())))
        actual = _native.ticker_query(dict(operation='format', formatter=declaration,
            locations=getattr(formatter, '_locs', []), view=tuple(row['view'])))['labels'][0]
        assert actual == row['output'], (index, row, actual)
    result = dict(cases=len(rows), published_state_and_changed_view=True,
        oracle_sha256=hashlib.sha256(path.read_bytes()).hexdigest(),
        native_sha256=hashlib.sha256(Path(_native.__file__).read_bytes()).hexdigest())
    report.write_text(json.dumps(result, indent=2)+'\n', encoding='utf-8', newline='\n')
    print(result)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('mode', choices=['capture', 'check'])
    parser.add_argument('--fixture', type=Path, required=True)
    parser.add_argument('--site', type=Path)
    parser.add_argument('--report', type=Path)
    args = parser.parse_args()
    if args.mode == 'capture':
        capture(args.fixture)
    else:
        check(args.fixture, args.site, args.report)
