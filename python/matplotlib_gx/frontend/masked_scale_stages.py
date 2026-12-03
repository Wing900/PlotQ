"""Masked source metadata around ordered native numeric stages."""
import numpy as np
from .. import _native
from .numeric_diagnostics import publish
from .numeric_stages import binary


# Existing scale/transform imports share these generic mask stages.
from .masked_numeric_stages import _wrap, operation


def asinh(transform, values, *, inverse=False):
    outer = transform.linear_width
    inner = transform.linear_width
    divided = operation(values, inner, 'divide')
    data, event = _native.numeric_unary(np.asarray(np.ma.getdata(divided)),
                                      'sinh' if inverse else 'arcsinh')
    publish([event])
    # Unary __array_wrap__ copies the operand mask, even for all-false arrays.
    if isinstance(divided, np.ma.MaskedArray):
        transformed = _wrap(data, np.ma.getmaskarray(divided).copy(), divided)
        if transformed is not np.ma.masked and isinstance(transformed, np.ma.MaskedArray):
            transformed._sharedmask = False
    else:
        transformed = data[()] if data.ndim == 0 else data
    if isinstance(outer, np.ma.MaskedArray) or isinstance(transformed, np.ma.MaskedArray):
        return operation(outer, transformed, 'multiply')
    return binary(outer, transformed, 'multiply')
