"""Owned affine declarations built by the shared native scalar stages."""
import numpy as np
from matplotlib.transforms import Affine2D
from .numeric_stages import operation


def points_scale(dpi):
    """Retain Python/NumPy scalar division policy at the points-to-pixels boundary."""
    if type(dpi) in (float, int):
        with np.errstate(all='ignore'):
            return float(operation(dpi, 72., 'divide'))
    return operation(dpi, 72, 'divide')


def scaled_translation(scale, origin):
    """Construct the standard owned Affine2D, preserving operation boundaries."""
    matrix = np.eye(3)
    if scale is not None:
        for row in (0, 1):
            for column in (0, 1, 2):
                matrix[row, column] = operation(matrix[row, column], scale, 'multiply')
    # Source translate(*origin) captures both components after scale diagnostics.
    x, y = origin
    matrix[0, 2] = operation(matrix[0, 2], x, 'add')
    matrix[1, 2] = operation(matrix[1, 2], y, 'add')
    return Affine2D(matrix)
