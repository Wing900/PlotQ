"""Compare native dispatch with the frozen adapter's actual expressions."""
import ast
import itertools
from pathlib import Path
import subprocess
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import numpy as np
from matplotlib.path import Path as MplPath
from matplotlib_gx import _native
from matplotlib_gx.frontend.artists import paths

ROOT = Path(__file__).resolve().parents[2]
SOURCE = '8a5408d'


def reference():
    source = subprocess.check_output([
        'git', 'show', SOURCE + ':python/matplotlib_gx/frontend/artists/paths.py'], cwd=ROOT)
    tree = ast.parse(source)
    functions = [node for node in tree.body if isinstance(node, ast.FunctionDef)
                 and node.name in ('_linear', '_fail')]
    scope = dict(np=np, Path=MplPath, UnsupportedProfileError=paths.UnsupportedProfileError)
    exec(compile(ast.Module(body=functions, type_ignores=[]), 'frozen-path-profile', 'exec'), scope)
    routing = next(node.value for node in ast.walk(tree) if isinstance(node, ast.Assign)
                   and any(isinstance(t, ast.Name) and t.id == 'coded' for t in node.targets))
    return scope['_linear'], compile(ast.Expression(routing), 'frozen-path-routing', 'eval')


def outcome(function):
    try:
        return ('ok', bool(function()))
    except Exception as error:
        return (type(error).__name__, str(error))


class PathCodes(unittest.TestCase):
    def test_frozen_source_command_matrix(self):
        linear, routing = reference()
        count = 0
        sequences = itertools.chain([None], ([i] for i in range(256)),
            itertools.chain.from_iterable(itertools.product([0, 1, 2, 3, 79], repeat=n)
                                          for n in range(6)))
        for sequence in sequences:
            codes = None if sequence is None else np.asarray(sequence, dtype=np.uint8)
            variants = [codes] if codes is None else [codes, codes[::-1], np.repeat(codes, 2)[::2]]
            for codes in variants:
                path = SimpleNamespace(codes=codes)
                self.assertEqual(outcome(lambda: paths._linear(path)), outcome(lambda: linear(path)), repr(codes))
                expected = eval(routing, dict(np=np, Path=MplPath, path=path, force_coded=False))
                self.assertEqual(_native.path_requires_coded(codes), bool(expected), repr(codes))
                count += 1
        print(dict(command_streams=count))

    def test_dispatch_uses_native_codes(self):
        class Record:
            def __init__(self, *args): pass
            def sync(self, *args): return []
            def close(self): pass
        adapter = paths._PathsAdapter(None, None, None)
        with patch.object(paths, '_OwnedPath', Record), patch.object(paths, '_CodedPath', Record), \
             patch.object(np, 'isin', side_effect=AssertionError('old code scan')):
            for codes in [None, [1, 2, 79], [1, 3, 3], [1, 79, 2]]:
                source = None if codes is None else np.array(codes, dtype=np.uint8)
                adapter._sync_geometry([SimpleNamespace(codes=source)], (1., 1.), [], [], [])
            self.assertTrue(paths._linear(SimpleNamespace(codes=np.array([1, 2, 79], dtype=np.uint8))))


if __name__ == '__main__':
    unittest.main()
