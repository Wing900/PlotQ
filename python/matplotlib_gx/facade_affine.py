"""Standard affine declarations; point arithmetic belongs to the native kernel."""
import numpy as np
from . import _native


def _update_entry(transform, key, operand, operation):
    """Capture the assignment target before evaluating its scalar operator."""
    from .frontend.numeric_scalar_stages import accepts, operation as evaluate
    matrix = transform._mtx
    current = matrix[key]
    if type(current) in (bool, int, float, complex) and type(operand) in (bool, int, float, complex):
        result = _native.numeric_builtin_binary(current, operand, operation)
    elif accepts(current, operand):
        result = evaluate(current, operand, operation)
    else:
        raise TypeError('affine mutation operand protocol still requires integration')
    matrix[key] = result


def translate(transform, tx, ty):
    """Ordered native numeric-scalar provider, pending full source activation."""
    _update_entry(transform, (0, 2), tx, 'add')
    _update_entry(transform, (1, 2), ty, 'add')
    transform.invalidate()
    return transform


def scale(transform, sx, sy=None):
    """Reread the matrix after every assignment and diagnostic callback."""
    if sy is None:
        sy = sx
    for row, operand in ((0, sx), (1, sy)):
        for column in range(3):
            _update_entry(transform, (row, column), operand, 'multiply')
    transform.invalidate()
    return transform


def rotate(transform, theta):
    """Preserve coercion and publication boundaries around native matrix work."""
    a = _native.affine_rotation_coefficient(theta, True)
    b = _native.affine_rotation_coefficient(theta, False)
    matrix = transform._mtx
    (xx, xy, x0), (yx, yy, y0), _ = matrix.tolist()
    _native.affine_rotate_matrix(matrix, a, b, (xx, xy, x0), (yx, yy, y0))
    transform.invalidate()
    return transform


def affine_transform(points, trans):
    """The source module's points/trans ABI, with conversion before evaluation."""
    points = np.asarray(points, dtype=np.float64, order='C')
    if trans is not None:
        try:
            # Matrix conversion is safe-casting in the source converter, unlike
            # the force-cast point argument. Keep dtype conversion in transport.
            if isinstance(trans, np.ndarray):
                trans = np.asarray(trans).astype(np.float64, order='C', casting='safe', copy=False)
            else:
                # Sequence/array-protocol construction receives the requested
                # dtype directly, rather than first inferring object storage.
                trans = np.asarray(trans, dtype=np.float64, order='C')
        except (TypeError, ValueError, FloatingPointError):
            raise ValueError('Invalid affine transformation matrix') from None
    return _native.affine_transform(points, trans)
