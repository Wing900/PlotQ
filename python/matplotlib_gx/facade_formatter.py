"""Formatter stage metadata; static source activation awaits full typed acceptance."""
import numpy as np
from matplotlib_gx import _native
from .frontend.numeric_diagnostics import publish


def _stage(**declaration):
    result = _native.ticker_query(dict(operation='scalar_stage', **declaration))
    publish(result['diagnostics'])
    if 'error' in result:
        raise result['error']
    return result


def scalar_set_format(formatter):
    if len(formatter._locs) < 2:
        locations = [*formatter._locs, *formatter.axis.get_view_interval()]
    else:
        locations = formatter._locs
    locations = np.asarray(locations)
    offset = formatter.offset
    dtype = np.result_type(locations.dtype, offset)
    if dtype.kind == 'f':
        scalar = _stage(stage='cast_offset', offset=offset, dtype=dtype.name)['product']
        difference = _stage(stage='subtract_cast', locations=locations, product=scalar)['product']
    else:
        difference = _stage(stage='subtract', locations=locations, offset=offset, dtype=dtype.name,
                            weak_offset=type(offset) in (int, bool))['product']
    normalized = _stage(stage='normalize', product=difference, order=formatter._orderOfMagnitude)['product']
    formats = _stage(stage='precision', product=normalized, trim=len(formatter._locs) < 2)
    formatter._format = formats['plain']
    if formatter._usetex or formatter._useMathText:
        formatter._format = formats['math']


def scalar_compute_offset(formatter):
    locations = formatter._locs
    view = formatter.axis.get_view_interval()
    candidate = _stage(stage='offset_candidate', locations=np.asarray(locations), view=view)
    if candidate['zero']:
        formatter.offset = 0
        return
    result = _stage(stage='offset_finish', product=candidate['product'], threshold=formatter._offset_threshold)
    formatter.offset = np.float64(result['offset']) if result['numpy_scalar'] else 0


def scalar_set_order(formatter):
    if not formatter._scientific:
        formatter._orderOfMagnitude = 0
        return
    if formatter._powerlimits[0] == formatter._powerlimits[1] != 0:
        formatter._orderOfMagnitude = formatter._powerlimits[0]
        return
    view = formatter.axis.get_view_interval()
    visible = _stage(stage='order_visible', locations=np.asarray(formatter._locs), view=view)
    if visible['empty']:
        formatter._orderOfMagnitude = 0
        return
    magnitude = _stage(stage='order_magnitude', product=visible['product'], offset=formatter.offset,
                       view_dtype=np.result_type(view[0], view[1]).name,
                       numpy_view=isinstance(view[0], np.generic) or isinstance(view[1], np.generic))['order']
    if magnitude <= formatter._powerlimits[0]:
        formatter._orderOfMagnitude = magnitude
    elif magnitude >= formatter._powerlimits[1]:
        formatter._orderOfMagnitude = magnitude
    else:
        formatter._orderOfMagnitude = 0
