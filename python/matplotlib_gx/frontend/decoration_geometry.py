"""Decoration input transport using the shared native array operations."""
import numpy as np
from .array_validation import all_values
from .numeric_stages import binary


def _binary(left, right, operation):
    if np.ma.isMaskedArray(left) or np.ma.isMaskedArray(right):
        from .masked_numeric_stages import operation as masked_operation
        return masked_operation(left, right, operation)
    if type(left) in (list, tuple):
        left = np.asarray(left)
    if type(right) in (list, tuple):
        right = np.asarray(right)
    return binary(left, right, operation)


def _coordinate(value, offset):
    # Plain Python floats have no NumPy notification policy. Their arithmetic
    # still runs in the same native kernel; no callback can observe this scope.
    if type(value) is float and type(offset) is float:
        with np.errstate(all='ignore'):
            return float(binary(value, offset, 'add'))
    return float(_binary(value, offset, 'add'))


def marker_vertices(vertices, scale, positions):
    # Finish and publish multiplication before reading the live origin for add.
    scaled = _binary(vertices, scale, 'multiply')
    return _binary(scaled, positions[0], 'add')


def text_position(position, x, y):
    # Scalar operations remain separate: an X diagnostic may mutate Y storage.
    point = (_coordinate(position[0], x), _coordinate(position[1], y))
    return point if all_values(np.asarray(point), 'finite') else None
