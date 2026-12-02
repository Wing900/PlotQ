"""Operation-sized normalization declarations and callback publication."""
import numpy as np
from . import _native
from .frontend.numeric_diagnostics import publish


def linear(norm, value, clip=None):
    if clip is None:
        clip = norm.clip
    result, scalar = norm.process_value(value)
    if norm.vmin is None or norm.vmax is None:
        norm.autoscale_None(result)
    (low,), _ = norm.process_value(norm.vmin)
    (high,), _ = norm.process_value(norm.vmax)
    if low == high:
        result.fill(0)
    elif low > high:
        raise ValueError('minvalue must be less than or equal to maxvalue')
    else:
        if clip:
            # Filled values and clipping are delegated to the shared scalar owner.
            from .facade_color import _source
            mask = np.ma.getmask(result)
            fill_owner = _native.ColorTable.affine_values(result.data)
            fill = np.asarray(high)
            if mask is not np.ma.nomask:
                fill, status = fill_owner.fill_value(fill)
                publish([status])
            filled = fill_owner.filled(mask, fill)
            promoted = filled.astype(np.result_type(result.dtype, low.dtype, high.dtype))
            query = _source(promoted).clipped(low, high)
            result = np.ma.array(query.query_values().reshape(result.shape), mask=mask, copy=False)
        low, high = np.asarray(low), np.asarray(high)
        owner = _native.ColorTable.affine_values(result.data)
        publish([owner.step(low, 'subtract')])
        span, status = owner.difference(high, low)
        publish([status])
        publish([owner.step(span, 'divide')])
        result = np.ma.array(result.data, mask=result.mask, copy=False)
    return result[0] if scalar else result
