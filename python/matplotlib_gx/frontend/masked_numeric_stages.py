"""Shared masked-array metadata around ordered native numeric stages."""
import numpy as np
from .. import _native
from .numeric_diagnostics import publish
from .numeric_stages import binary


def _wrap(data, mask, first, second=None, *, scalar=True):
    if not data.ndim:
        if bool(mask):
            return np.ma.masked
        if scalar:
            return data[()]
    result = data.view(np.ma.core.get_masked_subclass(first, second))
    source = first if isinstance(first, np.ma.MaskedArray) else second
    if source is not None:
        result._update_from(source)
    result._mask = mask
    return result


def operation(first, second, name):
    da, db = np.ma.getdata(first), np.ma.getdata(second)
    scalar_ufunc = isinstance(first, np.generic) and name == 'multiply'
    if scalar_ufunc:
        result = np.asarray(binary(da, db, name))
    else:
        with np.errstate(divide='ignore', invalid='ignore'):
            result = np.asarray(binary(da, db, name))
    arrays = np.broadcast_arrays(result, da, db,
                                 np.ma.getmaskarray(first), np.ma.getmaskarray(second))
    mask, any_mask = _native.numeric_mask(list(arrays), name == 'divide')
    if scalar_ufunc:
        wrapped = _wrap(result, mask if any_mask else np.ma.nomask, first, second)
        if isinstance(wrapped, np.ma.MaskedArray) and wrapped is not np.ma.masked:
            wrapped._sharedmask = False
        return wrapped
    if not result.ndim:
        return _wrap(result, mask, first, second)
    if name == 'divide':
        try:
            result, event = _native.numeric_copy(*np.broadcast_arrays(result, np.asarray(0), mask))
            publish([event])
            if np.asarray(da).dtype.kind in 'biu':
                operand, selection = np.broadcast_arrays(da, mask)
                restored = _native.numeric_masked_integer(operand, selection)
            else:
                restored = binary(mask, da, 'multiply')
            if np.can_cast(restored.dtype, result.dtype, casting='safe'):
                result[...] = binary(result, restored, 'add')
        except Exception:
            pass
    elif np.ma.getmask(first) is np.ma.nomask and np.ma.getmask(second) is np.ma.nomask:
        mask = np.ma.nomask
    else:
        result, event = _native.numeric_copy(*np.broadcast_arrays(result, da, mask))
        try:
            publish([event])
        except Exception:
            pass
    return _wrap(result, mask, first, second)
