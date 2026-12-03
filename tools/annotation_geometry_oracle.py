"""Freeze supported Annotation publication before its native arithmetic cutover."""
import argparse
import hashlib
import itertools
import json
from pathlib import Path
import sys
import warnings


def capture():
    import numpy as np
    from matplotlib.figure import Figure
    from matplotlib.patches import Circle
    from matplotlib.transforms import Affine2D
    from matplotlib_gx.frontend.artists import annotation

    rows = []
    for scale, dpi, reverse, patch in itertools.product(
            ['linear', 'log'], [72., 100., 144.], [False, True], ['rectangle', 'circle']):
        figure = Figure(figsize=(4, 3), dpi=dpi)
        axes = figure.subplots()
        axes.set_xscale(scale)
        axes.set(xlim=(1., 10.), ylim=(1., 10.))
        if reverse:
            axes.invert_xaxis()
            axes.invert_yaxis()
        if patch == 'circle':
            axes.patch = Circle((.5, .5), .5, transform=axes.transAxes)
        for coords, clipping, point in itertools.product(
                ['data', 'offset points', 'offset pixels'], [None, False, True],
                [(5., 5.), (1., 1.), (10., 10.), (.5, 5.), (11., 5.), (float('nan'), 5.)]):
            artist = axes.annotate('label', point, xytext=(12., -8.),
                                   textcoords=coords, annotation_clip=clipping)
            artist.set_transform(Affine2D.from_values(2., 0., 0., 3., 17., 19.))
            artist.stale = False
            trace = []
            def convert_x(value):
                trace.append(['x', float(value).hex()])
                return value
            def convert_y(value):
                trace.append(['y', float(value).hex()])
                return value
            artist.convert_xunits = convert_x
            artist.convert_yunits = convert_y
            with warnings.catch_warnings(record=True) as caught:
                warnings.simplefilter('always')
                try:
                    selected = annotation.prepare(artist, object())
                    transform = artist.get_transform()
                    result = dict(selected=selected, matrix=transform.get_matrix().tobytes().hex(),
                                  shared_data=transform is axes.transData, stale=artist.stale)
                except Exception as error:
                    result = dict(error=[type(error).__name__, str(error)], stale=artist.stale)
            result.update(trace=trace, warnings=[(type(w.message).__name__, str(w.message)) for w in caught])
            rows.append(dict(scale=scale, dpi=dpi, reverse=reverse, patch=patch, coords=coords,
                             clipping=clipping, point=[float(x).hex() for x in point], result=result))
            artist.remove()
    return rows, Path(annotation.__file__)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--matplotlib-site', type=Path, required=True)
    parser.add_argument('--native-site', type=Path, required=True)
    parser.add_argument('--fixture', type=Path, required=True)
    parser.add_argument('--freeze', action='store_true')
    parser.add_argument('--report', type=Path)
    args = parser.parse_args()
    sys.path[:0] = [str(args.matplotlib_site.resolve()), str(args.native_site.resolve())]
    rows, source = capture()
    rows = json.loads(json.dumps(rows))
    if args.freeze:
        args.fixture.write_text(json.dumps(dict(source_sha256=hashlib.sha256(source.read_bytes()).hexdigest(),
                                               cases=rows), indent=2)+'\n', encoding='utf-8', newline='\n')
        print(json.dumps(dict(frozen=len(rows))))
        return
    expected = json.loads(args.fixture.read_text(encoding='utf-8'))['cases']
    assert len(rows) == len(expected)
    differences = [dict(expected=e, actual=a) for e, a in zip(expected, rows, strict=True) if e != a]
    from unittest.mock import patch
    from matplotlib.text import Annotation
    with patch.object(Annotation, '_check_xy', side_effect=AssertionError('old annotation visibility helper')), \
            patch.object(Annotation, 'update_positions', side_effect=AssertionError('old annotation positioning helper')):
        guarded, _ = capture()
    assert json.loads(json.dumps(guarded)) == rows
    report = dict(cases=len(rows), accepted=not differences, differences=differences,
                  legacy_helpers_blocked=True, fixture_sha256=hashlib.sha256(args.fixture.read_bytes()).hexdigest(),
                  source_sha256=hashlib.sha256(source.read_bytes()).hexdigest())
    args.report.write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8', newline='\n')
    print(json.dumps(dict(cases=len(rows), differences=len(differences))))
    if differences:
        print(json.dumps(differences[:2]))
        raise SystemExit(1)


if __name__ == '__main__':
    main()
