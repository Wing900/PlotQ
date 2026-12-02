"""Affine inverse scalar and masked-array source operation scheduling."""
import numpy as np
from . import _native
from .frontend.numeric_diagnostics import publish


def linear(norm, value):
    if not norm.scaled():
        raise ValueError('Not invertible until both vmin and vmax are set')
    (low,), _ = norm.process_value(norm.vmin)
    (high,), _ = norm.process_value(norm.vmax)
    iterable = np.iterable(value)
    source = np.ma.asarray(value) if iterable else value
    span, status = _native.ColorTable.inverse_difference(np.asarray(high), np.asarray(low))
    publish([status])
    data = np.asarray(np.ma.getdata(source))
    owner = _native.ColorTable.inverse_multiply(data, span)
    operation, flags, _ = owner.event()
    masked = isinstance(source, np.ma.MaskedArray)
    if masked:
        publish([(operation, flags, 9)])
        owner.restore(np.asarray(np.ma.getdata(source)), np.ma.getmask(source))
    else:
        if not isinstance(source, np.ndarray):
            operation = 'scalar multiply'
        publish([(operation, flags, 0)])
    operation, flags, ignored = owner.add(np.asarray(low))
    if data.ndim == 0:
        operation = 'scalar add'
    publish([(operation, flags, ignored)])
    result = owner.query()
    if data.ndim == 0:
        return np.ma.masked if owner.has_mask() else result[()]
    return np.ma.array(result, mask=owner.query_mask() if owner.has_mask() else np.ma.nomask, copy=False)
