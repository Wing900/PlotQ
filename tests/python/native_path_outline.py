"""Frozen adapter parity for polygon seams and diagnostic callback ordering."""
import ast
from pathlib import Path
import subprocess
from types import SimpleNamespace
import unittest
from unittest.mock import patch
import warnings

import numpy as np
from matplotlib.path import Path as MplPath
from matplotlib_gx.frontend.artists import paths

ROOT = Path(__file__).resolve().parents[2]
SOURCE = '8a5408d'


def reference():
    data = subprocess.check_output(['git', 'show', SOURCE + ':python/matplotlib_gx/frontend/artists/paths.py'], cwd=ROOT)
    tree = ast.parse(data)
    body = [node for node in tree.body if isinstance(node, (ast.ClassDef, ast.FunctionDef))
            and node.name in ('_linear', '_fail', '_OwnedPath')]
    scope = dict(np=np, Path=MplPath, UnsupportedProfileError=paths.UnsupportedProfileError)
    exec(compile(ast.Module(body=body, type_ignores=[]), 'frozen-outline', 'exec'), scope)
    return scope['_OwnedPath']


def evaluate(cls, vertices, mode, mutate=False, storage='contiguous'):
    points = np.asarray(vertices, dtype=np.float64).copy()
    if storage == 'strided':
        points = np.repeat(points, 2, axis=0)[::-2]
    elif storage == 'unaligned':
        unaligned = np.ndarray(points.shape, dtype=np.float64,
                               buffer=bytearray(points.nbytes + 1), offset=1)
        unaligned[:] = points
        points = unaligned
    codes = np.full(len(points), MplPath.LINETO, dtype=np.uint8)
    if len(codes): codes[0] = MplPath.MOVETO
    if len(codes) > 1: codes[-1] = MplPath.CLOSEPOLY
    artist = SimpleNamespace(vertices=points, codes=codes)
    events = []
    def callback(message, flags):
        events.append((message, flags))
        if mutate: points[:] = 7.
    with np.errstate(all=mode, call=callback), warnings.catch_warnings(record=True) as caught:
        warnings.simplefilter('always')
        record = cls(None, None)
        try:
            record.sync(artist, None, (0., 0., 0., 0.), 0.)
            result = dict(shape=record.outline.shape, bits=record.outline.tobytes().hex(),
                          same=record.outline is record.vertices,
                          shares=np.shares_memory(record.outline, artist.vertices))
        except Exception as error:
            result = dict(error=type(error).__name__, message=str(error))
        result['warnings'] = [(type(item.message).__name__, str(item.message)) for item in caught]
        result['callbacks'] = events
    return result


class PathOutline(unittest.TestCase):
    def test_frozen_geometry_and_diagnostics(self):
        source = reference()
        special = [0., -0., 1., -1., np.finfo(float).max, -np.finfo(float).max,
                   np.nextafter(0., 1.), np.finfo(float).tiny, np.inf, -np.inf, np.nan,
                   np.array([0x7ff0000000000001], dtype=np.uint64).view(np.float64)[0]]
        cases = [np.empty((0, 2)), np.zeros((1, 2)), np.zeros((2, 2)),
                 np.array([[1., 1.], [2., 3.], [1., 1.], [99., 99.]])]
        for a in special:
            for b in special:
                cases.append(np.array([[a, b], [b, a], [a, b], [0., 0.]]))
        rng = np.random.default_rng(501)
        for n in [3, 4, 9, 33]:
            points = rng.normal(size=(n, 2))
            cases.extend([points, np.repeat(points, 2, axis=0), points[::-1]])
        count = 0
        for vertices in cases:
            for mode in ['ignore', 'warn', 'raise', 'call']:
                self.assertEqual(evaluate(paths._OwnedPath, vertices, mode),
                                 evaluate(source, vertices, mode), (vertices, mode))
                count += 1
        print(dict(geometry_policy_cases=count))

    def test_callback_mutates_source_before_gather(self):
        vertices = [[np.inf, 0.], [np.inf, 0.], [1., 1.], [0., 0.]]
        self.assertEqual(evaluate(paths._OwnedPath, vertices, 'call', True),
                         evaluate(reference(), vertices, 'call', True))

    def test_strided_and_unaligned_sources(self):
        vertices = [[0., 0.], [0., 0.], [2., 0.], [1., 2.], [0., 0.]]
        for storage in ['strided', 'unaligned']:
            self.assertEqual(evaluate(paths._OwnedPath, vertices, 'warn', storage=storage),
                             evaluate(reference(), vertices, 'warn', storage=storage))

    def test_old_outline_operations_are_unused(self):
        vertices = np.array([[0., 0.], [0., 0.], [2., 0.], [1., 2.], [0., 0.]])
        expected = paths._outline(vertices)
        from contextlib import ExitStack
        with ExitStack() as stack:
            for name in ['diff', 'concatenate', 'array_equal']:
                stack.enter_context(patch.object(np, name, side_effect=AssertionError('old outline ' + name)))
            actual = paths._outline(vertices)
        np.testing.assert_array_equal(actual, expected)


if __name__ == '__main__': unittest.main()
