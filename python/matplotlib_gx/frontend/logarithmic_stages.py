"""Source-ordered logarithmic stages using verified native unary loops."""
import numpy as np
from .. import _native
from .numeric_diagnostics import publish
from .masked_scale_stages import _wrap


def unary(values, name):
    data = np.asarray(np.ma.getdata(values))
    if data.dtype.kind in 'biu':
        dtype = np.promote_types(data.dtype, np.dtype('float16'))
        data, event = _native.numeric_cast(data, dtype.name)
        publish([event])
    result, event = _native.numeric_unary(data, name)
    publish([event])
    return result


def log(transform, values, *, name=None):
    if name is None:
        name = 'log2' if transform.base == 2 else 'log10'
    with np.errstate(divide='ignore', invalid='ignore'):
        result = unary(values, name)
        masked = isinstance(values, np.ma.MaskedArray)
        data, mask = np.broadcast_arrays(np.ma.getdata(values), np.ma.getmaskarray(values))
        domain, write, final_mask = _native.numeric_log_masks(
            data, mask, masked, transform._clip, bool(getattr(values, 'hardmask', False)))
        if masked:
            result, event = _native.numeric_copy(*np.broadcast_arrays(result, np.asarray(1.), domain))
            publish([event])
        if transform._clip:
            if not result.ndim:
                if not masked:
                    raise TypeError(f"'{type(result[()]).__module__}.{type(result[()]).__name__}' object does not support item assignment")
                if bool(domain):
                    raise np.ma.MaskError('Cannot alter the masked element.')
            result, event = _native.numeric_copy(*np.broadcast_arrays(result, np.asarray(-1000.), write))
            publish([event])
        if masked:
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
