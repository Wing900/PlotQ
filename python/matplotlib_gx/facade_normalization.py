"""Operation-sized normalization declarations and callback publication."""
import numpy as np
from . import _native
from .frontend.numeric_diagnostics import publish


def _operand(owner, value, weak):
    if weak:
        declared, status = owner.weak_operand(value)
        publish([status])
        return declared
    return np.asarray(value)


def _clipped(result, low, high):
    from .facade_color import _source
    mask = np.ma.getmask(result)
    fill_owner = _native.ColorTable.affine_values(result.data)
    fill = np.asarray(high)
    if mask is not np.ma.nomask:
        fill, status = fill_owner.fill_value(fill)
        publish([status])
    filled = fill_owner.filled(mask, fill)
    promoted = filled.astype(np.result_type(result.dtype, low, high))
    owner = _native.ColorTable.affine_values(promoted)
    lo = _operand(owner, low, type(low) in (int, float))
    hi = _operand(owner, high, type(high) in (int, float))
    query = _source(promoted).clipped(lo.item(), hi.item())
    return np.ma.array(query.query_values().reshape(result.shape), mask=mask, copy=False)


def linear(norm, value, clip=None):
    if clip is None:
        clip = norm.clip
    result, scalar = norm.process_value(value)
    if norm.vmin is None or norm.vmax is None:
        norm.autoscale_None(result)
    (low,), _ = norm.process_value(norm.vmin)
    (high,), _ = norm.process_value(norm.vmax)
    if low == high:
        result.fill(0)
    elif low > high:
        raise ValueError('minvalue must be less than or equal to maxvalue')
    else:
        if clip:
            result = _clipped(result, low, high)
        low, high = np.asarray(low), np.asarray(high)
        owner = _native.ColorTable.affine_values(result.data)
        publish([owner.step(low, 'subtract')])
        span, status = owner.difference(high, low)
        publish([status])
        publish([owner.step(span, 'divide')])
        result = np.ma.array(result.data, mask=result.mask, copy=False)
    return result[0] if scalar else result


def power(norm, value, clip=None):
    if clip is None:
        clip = norm.clip
    result, scalar = norm.process_value(value)
    norm.autoscale_None(result)
    gamma, low, high = norm.gamma, norm.vmin, norm.vmax
    if low > high:
        raise ValueError('minvalue must be less than or equal to maxvalue')
    if low == high:
        result.fill(0)
    else:
        if clip:
            result = _clipped(result, low, high)
        owner = _native.ColorTable.affine_values(result.data)
        publish([owner.step(_operand(owner, low, type(low) in (int, float)), 'subtract')])
        span, status = owner.difference(high, low, not isinstance(high, np.ndarray) and not isinstance(low, np.ndarray))
        python_span = type(low) in (int, float) and type(high) in (int, float)
        if not python_span:
            publish([status])
        publish([owner.step(_operand(owner, span, python_span), 'divide')])
        powered = owner.positive()
        exponent = _operand(powered, gamma, type(gamma) in (int, float, bool))
        publish([powered.power(exponent)])
        publish([owner.assign_positive(powered)])
        result = np.ma.array(result.data, mask=result.mask, copy=False)
    return result[0] if scalar else result


def power_inverse(norm, value):
    if not norm.scaled():
        raise ValueError('Not invertible until scaled')
    result, scalar = norm.process_value(value)
    gamma, low, high = norm.gamma, norm.vmin, norm.vmax
    owner = _native.ColorTable.affine_values(result.data)
    powered = owner.positive()
    mode = 'python_int' if type(gamma) in (int, bool) else 'python_float' if type(gamma) is float else 'scalar' if isinstance(gamma, np.generic) else 'array'
    reciprocal, status = owner.reciprocal(gamma if mode.startswith('python') else np.asarray(gamma), mode)
    publish([status])
    exponent = _operand(powered, reciprocal, mode.startswith('python'))
    publish([powered.power(exponent)])
    publish([owner.assign_positive(powered)])
    span, status = owner.difference(high, low, not isinstance(high, np.ndarray) and not isinstance(low, np.ndarray))
    python_span = type(low) in (int, float) and type(high) in (int, float)
    if not python_span:
        publish([status])
    publish([owner.step(_operand(owner, span, python_span), 'multiply')])
    publish([owner.step(_operand(owner, low, type(low) in (int, float)), 'add')])
    result = np.ma.array(result.data, mask=result.mask, copy=False)
    return result[0] if scalar else result
