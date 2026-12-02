"""Independent category formatting, exact integer keys and conversion errors."""
import argparse
import hashlib
import json
from pathlib import Path
import sys


def scenarios():
    import numpy as np
    mappings = [dict(a=0, b=1, c=2), dict(first=1, last=1),
                {b'bytes': 0, 13: 1, 'unicode µ': 2},
                {'huge': 2**100+1, 'rounded': 2**100, 'enormous': 10**250},
                {'unsigned': np.uint64(2**64-1), 'zero': np.int64(0)},
                {'float': 1.0, 'fraction': 1.5, 'boolean': True}]
    values = [[-.5, .5, 1.5, 2.5, -1.5], [0, 1, 2],
              [np.float32(.5), np.float32(1.5)], [2**100+1, 2**100, 10**250],
              [np.uint64(2**64-1), np.int64(0)], [True, False],
              [float('nan')], [float('inf')], [-float('inf')],
              [float(10**250)], []]
    for mapping in mappings:
        for points in values:
            yield mapping, points


def run(format_ticks):
    from matplotlib.category import StrCategoryFormatter
    records = []
    for mapping, values in scenarios():
        formatter = StrCategoryFormatter(mapping)
        try:
            result = {'labels': format_ticks(formatter, values)}
        except Exception as error:
            result = {'error': type(error).__name__, 'message': str(error)}
        records.append(result)
    trace = []
    class Label:
        def __init__(self, name):
            self.name = name
        def __str__(self):
            trace.append(self.name)
            return self.name
    def points():
        trace.append('first')
        yield float('nan')
        trace.append('must not advance')
        yield 1
    formatter = StrCategoryFormatter({Label('alpha'): 0, Label('beta'): 1})
    try:
        format_ticks(formatter, points())
    except Exception as error:
        records.append(dict(error=type(error).__name__, message=str(error), trace=trace.copy()))
    sentinel = RuntimeError('conversion sentinel')
    class FailingLabel:
        def __str__(self):
            raise sentinel
    try:
        format_ticks(StrCategoryFormatter({FailingLabel(): 0}), [0])
    except Exception as error:
        records.append(dict(error=type(error).__name__, identity=error is sentinel))
    class CustomFloat(float):
        def __round__(self, ndigits=None):
            return 2
    class CustomInt(int):
        def __round__(self, ndigits=None):
            return 'extension'
    records.append(dict(labels=format_ticks(StrCategoryFormatter({'custom': 2, 'extended': 'extension'}),
                                           [CustomFloat(.1), CustomInt(0)])))
    return records


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('mode', choices=['capture', 'check'])
    parser.add_argument('--fixture', type=Path, required=True)
    parser.add_argument('--site', type=Path)
    parser.add_argument('--static-site', type=Path)
    parser.add_argument('--report', type=Path)
    args = parser.parse_args()
    if args.site:
        sys.path.insert(0, str(args.site.resolve()))
    if args.static_site:
        sys.path.insert(0, str(args.static_site.resolve()))
    import matplotlib as mpl
    from matplotlib.category import StrCategoryFormatter
    if args.mode == 'capture':
        assert mpl.__version__ == '3.11.2'
        results = run(StrCategoryFormatter.format_ticks)
        args.fixture.write_text(json.dumps(results, ensure_ascii=False, indent=2)+'\n', encoding='utf-8', newline='\n')
        print('captured', len(results))
        return
    from matplotlib_gx import _native
    from matplotlib_gx.facade_category import format_ticks
    expected = json.loads(args.fixture.read_text(encoding='utf-8'))
    actual = run(StrCategoryFormatter.format_ticks if args.static_site else format_ticks)
    for index, (a, b) in enumerate(zip(actual, expected)):
        assert a == b, (index, a, b)
    if args.static_site:
        import inspect
        source = inspect.getsource(StrCategoryFormatter.format_ticks)
        assert 'matplotlib_gx.facade_category' in source and 'round(' not in source
    result = dict(cases=len(actual), matplotlib=mpl.__version__, static_source=bool(args.static_site),
        oracle_sha256=hashlib.sha256(args.fixture.read_bytes()).hexdigest(),
        native_sha256=hashlib.sha256(Path(_native.__file__).read_bytes()).hexdigest())
    args.report.write_text(json.dumps(result, indent=2)+'\n', encoding='utf-8', newline='\n')
    print(result)


if __name__ == '__main__':
    main()
