"""Ordered native numeric stages for plain separable scale arrays."""
import numpy as np
from .. import _native
from .numeric_diagnostics import publish


# Preserve the existing provider import while sharing a single implementation.
from .numeric_stages import binary


def asinh(transform, values, *, inverse=False):
    """Capture source operands before callbacks; each operation reads live data."""
    if isinstance(values, np.ma.MaskedArray) or isinstance(transform.linear_width, np.ma.MaskedArray):
        from .masked_scale_stages import asinh as masked_asinh
        return masked_asinh(transform, values, inverse=inverse)
    outer_width = transform.linear_width
    inner_width = transform.linear_width
    divided = binary(values, inner_width, 'divide')
    transformed, event = _native.numeric_unary(np.asarray(divided), 'sinh' if inverse else 'arcsinh')
    publish([event])
    if transformed.ndim == 0:
        transformed = transformed[()]
    return binary(outer_width, transformed, 'multiply')
