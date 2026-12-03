"""Shared source-ordered native ndarray arithmetic and diagnostics."""
import numpy as np
from .. import _native
from .numeric_diagnostics import publish


def operation(left, right, name):
    """Declare sequence or masked operands around the shared native arithmetic."""
    if np.ma.isMaskedArray(left) or np.ma.isMaskedArray(right):
        from .masked_numeric_stages import operation as masked_operation
        return masked_operation(left, right, name)
    if type(left) in (list, tuple):
        left = np.asarray(left)
    if type(right) in (list, tuple):
        right = np.asarray(right)
    return binary(left, right, name)


def binary(left, right, operation):
    """Resolve dtype/shape metadata, then execute and publish one native ufunc."""
    scalar = (not isinstance(left, np.ndarray) and not isinstance(right, np.ndarray)
              and (isinstance(left, np.generic) or isinstance(right, np.generic)))
    dtype = np.result_type(left, right)
    if dtype.kind != 'f':
        dtype = np.dtype('float64')
    operands = [left, right]
    for index, operand in enumerate(operands):
        if type(operand) in (float, int, bool):
            converted, event = _native.numeric_weak_operand(operand, dtype.name)
            publish([event])
            operands[index] = np.asarray(converted, dtype=dtype)
    arrays = [np.asarray(operand) for operand in operands]
    # NumPy snapshots the ufunc policy before its optional small-input casts;
    # cast notifications read current policy, while the main loop retains this.
    policy, buffer_size = np.geterr(), np.getbufsize()
    for index, array in enumerate(arrays):
        if array.dtype != dtype or not array.flags.aligned:
            if array.ndim == 0 or (array.ndim == 1 and array.size <= buffer_size):
                arrays[index], event = _native.numeric_cast(array, dtype.name, scalar=scalar)
                publish([event])
            else:
                break
    try:
        left, right = np.broadcast_arrays(*arrays)
    except ValueError:
        shapes = ' '.join(str(array.shape).replace(' ', '') for array in arrays)
        raise ValueError(f'operands could not be broadcast together with shapes {shapes} ') from None
    result, event = _native.numeric_binary(left, right, dtype.name, operation)
    if scalar:
        event = ('scalar '+event[0], event[1], event[2])
    publish([event], policy=policy)
    return result[()] if result.ndim == 0 else result
