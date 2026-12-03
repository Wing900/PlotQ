"""Freeze pre-cutover Artist descriptors and diagnostic/callback behavior."""
import argparse
import ast
from collections import Counter
import hashlib
import json
from pathlib import Path
import struct
import sys
from types import SimpleNamespace
from unittest.mock import patch
import warnings


def capture():
    import numpy as np
    from matplotlib.lines import Line2D
    from matplotlib.text import Text
    from matplotlib.transforms import Transform
    from matplotlib_gx.frontend import semantics

    def encode(value):
        if isinstance(value, dict):
            return {key: encode(item) for key, item in value.items()}
        if isinstance(value, (list, tuple)):
            return [encode(item) for item in value]
        if isinstance(value, (float, np.floating)):
            return dict(f64=struct.pack('>d', value).hex())
        return value

    class FixedTransform(Transform):
        input_dims = output_dims = 2
        def __init__(self, positions):
            super().__init__()
            self.positions = positions
        def transform(self, values):
            return self.positions

    class Renderer:
        def __init__(self, offsets, scale):
            self.offsets, self.scale = offsets, scale
        def check_font(self, props):
            pass
        def points_to_pixels(self, size):
            return self.scale
        def layout_text(self, artist):
            return SimpleNamespace(info=[(f'line-{i}', (12., 10.), value)
                                         for i, value in enumerate(self.offsets)])

    rows = []
    for kind in ['text', 'marker']:
        for dtype in ['float16', 'float32', 'float64', 'masked', 'python']:
            for case in ['ordinary', 'negative_zero', 'nan', 'infinity', 'overflow', 'tiny']:
                for policy in ['warn', 'raise', 'call', 'raise-callback']:
                    for mutation in [False, True]:
                        storage = 'float64' if dtype in ('masked', 'python') else dtype
                        base = [3., -7.]
                        if case == 'negative_zero':
                            base = [-0., 0.]
                        elif case == 'nan':
                            base = [float('nan'), 2.]
                        elif case == 'infinity':
                            base = [float('inf'), 2.]
                        elif case == 'overflow':
                            base = [float(np.finfo(storage).max), 2.]
                        elif case == 'tiny':
                            base = [float(np.finfo(storage).smallest_subnormal), -0.]
                        positions = np.asarray(base, dtype=storage)
                        if dtype == 'masked':
                            positions = np.ma.array(positions, mask=[False, True])
                        offsets = [(base[0], 2.), (1., -3.)]
                        if case == 'infinity':
                            offsets[0] = (-float('inf'), 2.)
                        scale = float('inf') if case == 'infinity' else 1e308 if case == 'overflow' else .125
                        trace = []
                        sentinel = RuntimeError('decoration diagnostic sentinel')
                        def callback(message, flags):
                            trace.append([message, flags])
                            if mutation:
                                if dtype == 'python':
                                    if kind == 'text':
                                        positions[-1] = 17.
                                    else:
                                        positions[0][-1] = 17.
                                else:
                                    positions.flat[-1] = 17.
                            if policy == 'raise-callback':
                                raise sentinel
                        renderer = Renderer(offsets, scale)
                        if kind == 'text':
                            artist = Text(text='two lines')
                            function = semantics._text
                        else:
                            positions = positions.reshape(1, 2)
                            artist = Line2D([0.], [0.], marker='|', linestyle='None')
                            function = semantics._decoration_line
                        if dtype == 'python':
                            positions = positions.tolist()
                        artist.set_transform(FixedTransform(positions))
                        old_callback = np.geterrcall()
                        np.seterrcall(callback)
                        try:
                            with np.errstate(all='call' if policy in ('call', 'raise-callback') else policy), warnings.catch_warnings(record=True) as caught:
                                warnings.simplefilter('always')
                                try:
                                    result = dict(descriptors=encode(function(artist, renderer)))
                                except Exception as error:
                                    result = dict(error=[type(error).__name__, str(error)], identity=error is sentinel)
                        finally:
                            np.seterrcall(old_callback)
                        result.update(trace=trace, warnings=[(type(w.message).__name__, str(w.message)) for w in caught])
                        rows.append(dict(kind=kind, dtype=dtype, case=case, policy=policy,
                                         mutation=mutation, result=result))
    return rows, Path(semantics.__file__)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--matplotlib-site', type=Path, required=True)
    parser.add_argument('--native-site', type=Path, required=True)
    parser.add_argument('--fixture', type=Path, required=True)
    parser.add_argument('--freeze', action='store_true')
    parser.add_argument('--report', type=Path)
    args = parser.parse_args()
    sys.path[:0] = [str(args.matplotlib_site.resolve()), str(args.native_site.resolve())]
    calls = Counter()
    if args.freeze:
        rows, source = capture()
    else:
        from matplotlib_gx import _native
        original = _native.numeric_binary
        def observed(left, right, dtype, operation):
            calls[operation] += 1
            return original(left, right, dtype, operation)
        with patch.object(_native, 'numeric_binary', observed):
            rows, source = capture()
        assert {'add', 'multiply'} <= calls.keys(), calls
        tree = ast.parse(source.read_text(encoding='utf-8'))
        for node in tree.body:
            if isinstance(node, ast.FunctionDef) and node.name in ('_text', '_decoration_line'):
                assert not any(isinstance(item, ast.BinOp) and isinstance(item.op, (ast.Add, ast.Mult))
                               for item in ast.walk(node)), node.name
    rows = json.loads(json.dumps(rows))
    if args.freeze:
        args.fixture.write_text(json.dumps(dict(source_sha256=hashlib.sha256(source.read_bytes()).hexdigest(),
                                               cases=rows), indent=2)+'\n', encoding='utf-8', newline='\n')
        print(json.dumps(dict(frozen=len(rows))))
        return
    expected = json.loads(args.fixture.read_text(encoding='utf-8'))['cases']
    assert len(rows) == len(expected)
    differences = [dict(expected=e, actual=a) for e, a in zip(expected, rows, strict=True) if e != a]
    report = dict(cases=len(rows), accepted=not differences, differences=differences,
                  native_operation_calls=dict(calls), old_coordinate_arithmetic_absent=True,
                  fixture_sha256=hashlib.sha256(args.fixture.read_bytes()).hexdigest(),
                  source_sha256=hashlib.sha256(source.read_bytes()).hexdigest())
    args.report.write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8', newline='\n')
    print(json.dumps(dict(cases=len(rows), differences=len(differences))))
    if differences:
        print(json.dumps(differences[:2]))
        raise SystemExit(1)


if __name__ == '__main__':
    main()
