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
    difference = _stage(stage='subtract', locations=locations, offset=offset, dtype=dtype.name,
                        weak_offset=type(offset) in (int, bool))['product']
    normalized = _stage(stage='normalize', product=difference, order=formatter._orderOfMagnitude)['product']
    formats = _stage(stage='precision', product=normalized, trim=len(formatter._locs) < 2)
    formatter._format = formats['plain']
    if formatter._usetex or formatter._useMathText:
        formatter._format = formats['math']
