"""Standard RGB callback and declaration stages over native color owners."""
import numpy as np
from . import _native
from .frontend.numeric_diagnostics import publish


def _notify(event):
    if event is not None:
        publish([event])


def _byte_alpha(alpha):
    if alpha is None:
        alpha = 1
    kind = type(alpha)
    multiply = True
    masked = kind in (np.ma.MaskedArray, np.ma.core.MaskedConstant)
    if kind in (float, int, bool):
        mode = 'python'
    elif kind in (list, tuple):
        # Python sequences repeat at this declaration boundary.
        alpha = alpha * 255
        mode, multiply = 'sequence', False
    elif masked:
        mode = 'masked'
    elif kind is np.ndarray:
        mode = 'array'
    elif isinstance(alpha, np.generic) and kind is alpha.dtype.type:
        mode = 'scalar'
    else:
        # Explicit user __mul__/__array_ufunc__ overrides retain their callback.
        alpha = alpha * 255
        mode = 'python' if type(alpha) in (float, int, bool) else 'sequence' if type(alpha) in (list, tuple) else 'array'
        multiply = False
    data = np.asarray(np.ma.getdata(alpha))
    owner = _native.ColorTable.rgb_alpha(alpha if mode == 'python' else data, mode)
    if multiply:
        _notify(owner.multiply())
        if masked:
            owner.restore(data, np.ma.getmask(alpha))
    _notify(owner.cast())
    return owner


def image_rgba(value, alpha=None, bytes=False, norm=True):
    channels = value.shape[2]
    if channels not in (3, 4):
        raise ValueError('Third dimension must be 3 or 4')
    byte_alpha = _byte_alpha(alpha) if channels == 3 and value.dtype == np.uint8 else None
    data = np.asarray(np.ma.getdata(value))
    mask = np.ma.getmask(value)
    masked = isinstance(value, np.ma.MaskedArray)
    owner = _native.ColorTable.rgb_prepare(data, mask, masked, mask is np.ma.nomask)
    if channels == 3:
        if byte_alpha is not None:
            _notify(owner.alpha_bytes(byte_alpha))
        else:
            _notify(owner.alpha(np.asarray(1 if alpha is None else alpha)))
    owner.clear_nan(np.asarray(np.ma.getdata(value)), np.ma.getmask(value))
    owner.validate(bool(norm))
    output_bytes = bool(bytes)
    if owner.byte_input():
        if not output_bytes:
            _notify(owner.normalize_bytes())
    elif output_bytes:
        _notify(owner.multiply_bytes())
        mask = np.ma.getmask(value)
        owner.restore_multiply(np.asarray(np.ma.getdata(value)), mask, mask is np.ma.nomask)
        _notify(owner.cast_bytes())
    owner.final_mask(np.ma.getmask(value))
    if owner.shares_input(output_bytes):
        owner.apply_source_effects(value, output_bytes)
        return value
    rgba = owner.query(output_bytes)
    if masked and channels == 4:
        rgba = np.ma.array(rgba, mask=np.ma.nomask if owner.nomask() else owner.query_mask(), copy=False)
    return rgba
