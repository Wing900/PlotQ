"""Function-map lookup for logarithmic scales, in original callback order.

This integration is under independent base-domain validation. Unknown builtin
loops return a declaration to the caller until their source stage is verified.
"""
import numpy as np
from .. import _native
from .numeric_diagnostics import publish
from .logarithmic_stages import log_values, inverse_binary

UNRESOLVED = object()


def forward(transform, values):
    with np.errstate(divide='ignore', invalid='ignore'):
        function = transform._log_funcs.get(transform.base)
        if function:
            if function is np.log2:
                output = log_values(values, 'log2')
            elif function is np.log10:
                output = log_values(values, 'log10')
            elif function is np.log:
                output = log_values(values, 'log')
            else:
                output = function(values)
            if transform._clip:
                source, mask = np.broadcast_arrays(np.ma.getdata(values), np.ma.getmaskarray(values))
                _, index, _ = _native.numeric_log_masks(source, mask, False, True, False)
                _assign(output, index, isinstance(values, np.ma.MaskedArray), np.ma.getmaskarray(values))
            return output
        numerator = log_values(values, 'log')
        denominator = log_values(np.asanyarray(transform.base), 'log')
        from .scale_stages import binary
        from .masked_scale_stages import operation
        if isinstance(numerator, np.ma.MaskedArray) or isinstance(denominator, np.ma.MaskedArray):
            output = operation(numerator, denominator, 'divide')
        else:
            output = binary(numerator, denominator, 'divide')
        if transform._clip:
            source, mask = np.broadcast_arrays(np.ma.getdata(values), np.ma.getmaskarray(values))
            _, index, _ = _native.numeric_log_masks(source, mask, False, True, False)
            _assign(output, index, isinstance(values, np.ma.MaskedArray), np.ma.getmaskarray(values))
        return output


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
    base = transform.base
    if type(base) not in (int, float):
        return False
    if not (1 < base < float('inf')) or (type(base) is int and base.bit_length() > 64):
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
