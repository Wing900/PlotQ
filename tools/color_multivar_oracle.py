"""Independent pinned-Matplotlib Multivar computation and mutation oracle."""
import argparse
import json
from pathlib import Path
import warnings
import numpy as np
import matplotlib
from matplotlib import colors


def encode(value):
    value = np.asarray(value)
    return dict(dtype=str(value.dtype), shape=list(value.shape), values=value.tolist())


def cases(call):
    dtypes = ['bool', 'int8', 'uint8', 'int16', 'uint16', 'int32', 'uint32', 'int64', 'uint64', 'float16', 'float32', 'float64']
    class Component(colors.Colormap):
        def __init__(self, rgba, bad, callback=None):
            super().__init__('component')
            self.rgba, self.bad, self.callback = rgba, bad, callback
        def _get_rgba_and_mask(self, value, **kwargs):
            if self.callback:
                self.callback()
            return self.rgba, self.bad
    result = []
    for left in dtypes:
        for right in dtypes:
            for mode, clip, byte in [('sRGB_add', True, False), ('sRGB_sub', False, False), ('sRGB_add', True, True)]:
                a = np.array([[0.25, 0.5, 0.75, 1], [1, 2, 3, 1]], dtype=left)
                b = np.array([[0.5, 0.25, 0.5, 0.5], [1, 1, 1, 1]], dtype=right)
                mask = np.array([False, True])
                cm = colors.MultivarColormap([Component(a, mask), Component(b, np.array([False, False]))], mode)
                event = dict(id=f'{left}/{right}/{mode}/{clip}/{byte}')
                try:
                    event['output'] = encode(call(cm, [np.arange(2), np.arange(2)], clip=clip, bytes=byte))
                except Exception as exc:
                    event['error'] = type(exc).__name__
                event['first'] = encode(a)
                event['mask'] = encode(mask)
                result.append(event)
    for clip in [False, True]:
        for byte in [False, True]:
            for alpha in [None, 0.3, np.array([0.2, 2], dtype=np.float16), np.array([1, 2, 3])]:
                a = np.array([[.25, .5, .75, 1], [1, 2, 3, 1]], dtype=np.float32)
                seen = []
                def callback():
                    seen.append(encode(a))
                    a[0, 0] = .125
                cm = colors.MultivarColormap([Component(a, np.array([False, False])), Component(a.copy(), np.array([False, True])), Component(a.copy(), np.array([False, False]), callback)], 'sRGB_sub')
                event = dict(id=f'callback/{clip}/{byte}/{encode(alpha) if alpha is not None else None}')
                try:
                    event['output'] = encode(call(cm, [np.arange(2)] * 3, alpha=alpha, clip=clip, bytes=byte))
                except Exception as exc:
                    event['error'] = type(exc).__name__
                event['first'] = encode(a)
                event['seen'] = seen
                result.append(event)
    for dtype in ['float16', 'float32', 'int8', 'uint8', 'int64', 'uint64']:
        for alpha in [.100000001, .99999999, 256, -1, 0.3]:
            a = np.array([[.3333333, .7777777, .1234567, .3333333]], dtype=dtype)
            cm = colors.MultivarColormap([Component(a, np.array([False])), Component(np.array([[0,0,0,1]],dtype=dtype),np.array([False]))], 'sRGB_add')
            event = dict(id=f'weak-alpha/{dtype}/{alpha}')
            try:
                event['output'] = encode(call(cm, [np.array([0])]*2, alpha=alpha, clip=False))
            except Exception as exc:
                event['error'] = type(exc).__name__
            event['first'] = encode(a)
            result.append(event)
    return result


def compare(actual, expected, path=''):
    if isinstance(expected, dict):
        assert actual.keys() == expected.keys(), (path, actual, expected)
        for key in expected: compare(actual[key], expected[key], path + '/' + key)
    elif isinstance(expected, list):
        assert len(actual) == len(expected), path
        for i, (a, e) in enumerate(zip(actual, expected)): compare(a, e, path + '/' + str(i))
    elif isinstance(expected, float):
        np.testing.assert_allclose(actual, expected, rtol=0, atol=0, equal_nan=True, err_msg=path)
    else:
        assert actual == expected, (path, actual, expected)


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('--capture', action='store_true')
    parser.add_argument('--static', action='store_true')
    parser.add_argument('--fixture', default='tests/fixtures/color-multivar.json')
    args = parser.parse_args()
    with warnings.catch_warnings():
        warnings.simplefilter('ignore')
        if args.capture:
            assert matplotlib.__version__ == '3.11.2'
            output = cases(lambda cm, *a, **kw: cm(*a, **kw))
            Path(args.fixture).write_text(json.dumps(output, indent=2, allow_nan=True) + '\n', encoding='utf-8', newline='\n')
            print(f'captured {len(output)} independent cases')
        else:
            from matplotlib_gx.facade_color_multi import multivar_call
            if args.static:
                assert matplotlib.__version__.startswith('3.11.2+gx.')
            output = cases((lambda cm, *a, **kw: cm(*a, **kw)) if args.static else multivar_call)
            compare(output, json.loads(Path(args.fixture).read_text(encoding='utf-8')))
            print(f'passed {len(output)} typed Multivar cases')
