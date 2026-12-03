"""Function-map lookup for logarithmic scales, in original callback order.

This integration is under independent base-domain validation. Unknown builtin
loops return a declaration to the caller until their source stage is verified.
"""
import numpy as np
from .. import _native
from .numeric_diagnostics import publish
from .logarithmic_stages import log, inverse_binary

UNRESOLVED = object()


def forward(transform, values):
    with np.errstate(divide='ignore', invalid='ignore'):
        function = transform._log_funcs.get(transform.base)
        if function:
            if function is np.log2:
                return log(transform, values, name='log2')
            if function is np.log10:
                return log(transform, values, name='log10')
            if function is np.log:
                return UNRESOLVED
            output = function(values)
            if transform._clip:
                source, mask = np.broadcast_arrays(np.ma.getdata(values), np.ma.getmaskarray(values))
                _, index, _ = _native.numeric_log_masks(source, mask, False, True, False)
                _assign(output, index, isinstance(values, np.ma.MaskedArray), np.ma.getmaskarray(values))
            return output
        return UNRESOLVED


def inverse(transform, values):
    function = transform._exp_funcs.get(transform.base)
    if function:
        if function is np.exp2:
            return inverse_binary(values)
        if function is not np.exp:
            return function(values)
    return UNRESOLVED

def _assign(output, index, masked_index, index_mask):
    if isinstance(output, np.generic):
        raise TypeError(f"'{type(output).__module__}.{type(output).__name__}' object does not support item assignment")
    if isinstance(output, np.ma.MaskedArray):
        if type(output).__setitem__ is not np.ma.MaskedArray.__setitem__:
            output[index] = -1000
            return
        with np.errstate(over='ignore', invalid='ignore'):
            if output is np.ma.masked:
                raise np.ma.MaskError('Cannot alter the masked element.')
            data, mask = output._data, output._mask
            excluded = None
            if mask is not np.ma.nomask and output._hardmask:
                try:
                    index, excluded, index_mask = np.broadcast_arrays(index, mask, index_mask)
                except ValueError:
                    shapes = ' '.join(str(np.shape(a)).replace(' ', '') for a in (index, mask))
                    raise ValueError(f'operands could not be broadcast together with shapes {shapes} ') from None
            event = _native.numeric_assign_integer(data, index, -1000, excluded, index_mask if masked_index else None)
            publish([event])
            if mask is not np.ma.nomask and not output._hardmask and not masked_index:
                mask[index] = False
        return
    if isinstance(output, np.ndarray) and type(output).__setitem__ is np.ndarray.__setitem__:
        publish([_native.numeric_assign_integer(output, index, -1000)])
    else:
        # An explicit extension owns its assignment method and exception identity.
        output[index] = -1000


def plain_declaration(transform):
    """Only unchanged builtin map metadata permits a whole-transform query."""
    if type(transform.base) not in (int, float, np.float32, np.float64):
        return False
    functions = vars(transform).get('_log_funcs')
    if type(functions) is not dict or len(functions) != 3:
        return False
    for key, function in functions.items():
        if type(key) not in (int, float):
            return False
        expected = np.log2 if key == 2 else np.log10 if key == 10 else np.log if key == np.e else None
        if expected is None or function is not expected:
            return False
    return True
