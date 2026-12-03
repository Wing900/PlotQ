"""Builtin NumPy scalar dispatch around native arithmetic and source events.

Only exact builtin scalar types enter this protocol. Array and user-defined
operator dispatch are separate declarations; they must not silently use it.
"""
import numpy as np
from .. import _native
from .numeric_diagnostics import publish
from .numeric_source_modes import complex_scalar_ufunc_mode

_NUMPY_TYPES = frozenset(np.dtype(code).type for code in
                       '?bhilqBHILQefdgFDG')
_WEAK_TYPES = frozenset((bool, int, float, complex))


def accepts(left, right):
    """Class-identity metadata only; do not inspect a foreign dtype property."""
    a, b = type(left), type(right)
    return ((a in _NUMPY_TYPES and b in _NUMPY_TYPES | _WEAK_TYPES)
            or (b in _NUMPY_TYPES and a in _WEAK_TYPES))


def _declaration(left, right):
    if type(left) is complex and type(right) is np.float64:
        # PyComplex's forward slot consumes this PyFloat subclass directly.
        return np.dtype('complex128'), 'python_complex'
    a = np.dtype(type(left)) if type(left) in _NUMPY_TYPES else None
    b = np.dtype(type(right)) if type(right) in _NUMPY_TYPES else None
    # NumPy bool has the generic operator slot: a left bool enters a ufunc
    # before any right operand could supply scalar arithmetic.
    if a is not None and a.kind == 'b':
        return np.result_type(left, right), 'ufunc'
    if a is not None and b is not None:
        if np.can_cast(b, a, casting='safe'):
            return a, 'scalar'
        if np.can_cast(a, b, casting='safe'):
            return b, 'scalar'
        return np.result_type(left, right), 'ufunc'
    dtype = a if a is not None else b
    weak = right if a is not None else left
    if (dtype.kind != 'b'
            and (type(weak) in (bool, int)
                 or type(weak) is float and dtype.kind in 'fc'
                 or type(weak) is complex and dtype.kind == 'c')):
        return dtype, 'scalar'
    return np.result_type(left, right), 'ufunc'


def operation(left, right, name):
    """Resolve one builtin scalar operator; preserve separate cast warnings."""
    if not accepts(left, right):
        raise TypeError('native scalar stage requires exact builtin numeric scalars')
    if name not in ('add', 'subtract', 'multiply'):
        raise ValueError(f'unsupported native scalar operation: {name}')
    dtype, loop_mode = _declaration(left, right)
    complex_mode = (complex_scalar_ufunc_mode(dtype)
                    if loop_mode == 'ufunc' and dtype.kind == 'c' and name == 'multiply'
                    else 'vector')
    if dtype.kind == 'b' and name == 'subtract':
        raise TypeError('numpy boolean subtract, the `-` operator, is not supported, '
                        'use the bitwise_xor, the `^` operator, or the logical_xor function instead.')
    operands = [left, right]
    weak = [type(operand) in _WEAK_TYPES for operand in operands]
    for index, operand in enumerate(operands):
        if type(operand) in _WEAK_TYPES:
            # dtype construction is a transport conversion, not arithmetic.
            # Its warning/exception completes before the numeric operation.
            operands[index] = np.asarray(dtype.type(operand))
    # Ufunc policy is captured after weak conversion but before buffered strong
    # casts. Cast callbacks may change the live policy for subsequent work.
    policy = np.geterr() if loop_mode == 'ufunc' else None
    for index, operand in enumerate(operands):
        if not weak[index]:
            # Scalar dispatch clears conversion status before its arithmetic;
            # the generic ufunc path exposes the cast notification separately.
            if loop_mode != 'ufunc':
                with np.errstate(all='ignore'):
                    if (type(operand) is np.float16
                            and (dtype.kind == 'f' and dtype.itemsize == 8
                                 or dtype.kind == 'c' and dtype.itemsize == 16)):
                        operand = np.float32(operand)
                    converted = dtype.type(operand)
            else:
                converted = np.asarray(operand).astype(dtype, copy=False)[()]
            operands[index] = np.asarray(converted)
    result, event = _native.numeric_scalar_binary(*operands, name, loop_mode=loop_mode,
                                                 complex_mode=complex_mode)
    publish([event], policy=policy)
    if loop_mode == 'python_complex':
        return complex(result)
    # Windows longdouble / longlong can share storage with another NumPy type
    # while preserving a distinct public scalar class.
    return result if type(result) is dtype.type else dtype.type(result)
