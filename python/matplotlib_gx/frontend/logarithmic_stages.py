"""Source-ordered logarithmic stages using verified native unary loops."""
import numpy as np
from .. import _native
from .numeric_diagnostics import publish
from .masked_scale_stages import _wrap
from .numeric_source_modes import unary_source_mode


def unary(values, name):
    data = np.asarray(np.ma.getdata(values))
    if data.dtype.kind in 'biu':
        dtype = np.promote_types(data.dtype, np.dtype('float16'))
        data, event = _native.numeric_cast(data, dtype.name)
        publish([event])
    mode = unary_source_mode(name, data.dtype)
    result, event = _native.numeric_unary(data, name, source_mode=mode)
    publish([event])
    return result


def log_values(values, name):
    """One unary logarithm and its MaskedArray domain wrapping, before clipping."""
    result = unary(values, name)
    masked = isinstance(values, np.ma.MaskedArray)
    data, mask = np.broadcast_arrays(np.ma.getdata(values), np.ma.getmaskarray(values))
    domain, _, final_mask = _native.numeric_log_masks(data, mask, masked, False, False)
    if masked:
        result, event = _native.numeric_copy(*np.broadcast_arrays(result, np.asarray(1.), domain))
        publish([event])
        wrapped = _wrap(result, final_mask, values, scalar=False)
        if isinstance(wrapped, np.ma.MaskedArray) and wrapped is not np.ma.masked:
            wrapped._sharedmask = False
        return wrapped
    return result[()] if result.ndim == 0 else result


def inverse_binary(values):
    result = unary(values, 'exp2')
    if isinstance(values, np.ma.MaskedArray):
        wrapped = _wrap(result, np.ma.getmaskarray(values).copy(), values, scalar=False)
        if isinstance(wrapped, np.ma.MaskedArray) and wrapped is not np.ma.masked:
            wrapped._sharedmask = False
        return wrapped
    return result[()] if result.ndim == 0 else result
