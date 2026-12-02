"""Circular masked-array source stages over owned native values."""
from . import _native
from .frontend.numeric_diagnostics import publish


def _read(value):
    return _native.ColorTable.masked_values(value)


def _binary(left, right, operation, *, live_left=None):
    result = left.binary(right, operation)
    publish([result.event()])
    result.restore(_read(live_left) if live_left is not None else left, right)
    return result


def _square(value):
    result = value.square()
    publish([result.event()])
    result.finish_square(value)
    return result


def _divide(left, right):
    result = left.binary(right, 'divide')
    publish([result.event()])
    result.divide_domain(left, right)
    if not result.scalar_result():
        # NumPy's masked divide deliberately swallows restoration failures.
        try:
            product = result.restore_product(left)
            publish([product.event()])
            publish([result.restore_add(product)])
        except Exception:
            pass
    return result


def _assign(outside, value, projected):
    assignment = outside.assign(value, projected)
    publish([assignment.event()])
    assignment.finish()


def clip(cmap, values):
    for value in values:
        if value.dtype.kind != 'f':
            raise NotImplementedError(
                'Circular bivariate colormaps are only implemented for use with with floats')
    half = _native.ColorTable.masked_scalar(.5)
    first = _square(_binary(_read(values[0]), half, 'subtract', live_left=values[0]))
    second = _square(_binary(_read(values[1]), half, 'subtract', live_left=values[1]))
    radius = _binary(first, second, 'add')
    outside = radius.outside()
    if cmap.shape == 'circle':
        selected = radius.take(outside)
        root = selected.sqrt()
        publish([root.event()])
        root.finish_sqrt(selected)
        extent = _binary(_native.ColorTable.masked_scalar(2.), root, 'multiply')
        for value in values:
            selected = _read(value).take(outside)
            centered = _binary(selected, half, 'subtract')
            projected = _binary(_divide(centered, extent), half, 'add')
            _assign(outside, value, projected)
    else:
        negative = _native.ColorTable.masked_scalar(-1.)
        for value in values:
            _assign(outside, value, negative)
