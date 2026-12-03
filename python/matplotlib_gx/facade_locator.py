"""Standard locator metadata, alias preservation and extension dispatch."""
import numpy as np
from matplotlib import rcParams
from matplotlib_gx import _native
from .frontend.numeric_diagnostics import publish


def _locate(declaration, view=(0., 1.), *, tick_space=9):
    return _native.ticker_query(dict(operation='locate', view=view, tick_space=tick_space,
        locator=declaration, formatter=dict(kind='null')))


def fixed_values(locator, _vmin, _vmax):
    if locator.nbins is None:
        return locator.locs
    if locator.locs.dtype.kind == 'c':
        from .frontend.numeric_source_modes import complex_absolute_fused
        fused = complex_absolute_fused(locator.locs.dtype)
        continuation = None
        while True:
            result = _native.ticker_query(dict(operation='locator_fixed_complex',
                locator=locator, fused=fused, continuation=continuation))
            publish(result['diagnostics'])
            continuation = result.get('continuation')
            if continuation is None:
                return locator.raise_if_exceeds(result['locations'])
    declaration = dict(kind='fixed', locations=locator.locs, bins=locator.nbins)
    if locator.locs.dtype.kind in 'iu':
        declaration['integer_locations'] = locator.locs
    phase, stride = _locate(declaration)['fixed_slice']
    return locator.raise_if_exceeds(locator.locs[phase::stride])


def linear_values(locator, vmin, vmax):
    view = _native.ticker_query(dict(operation='locator_prepare', kind='linear',
                                     view=(vmin, vmax)))['view']
    if view in locator.presets:
        return locator.presets[view]
    if locator.numticks == 0:
        return []
    result = _native.ticker_query(dict(operation='locator_linear', count=locator.numticks, view=view))
    publish(result['diagnostics'])
    return locator.raise_if_exceeds(np.asarray(result['locations']))


def max_n_raw(locator, vmin, vmax):
    axis = locator.axis
    automatic = locator._nbins == 'auto'
    space = axis.get_tick_space() if automatic and axis is not None else 9
    # The callback may change locator policy; the source reads those fields
    # after obtaining space while retaining the chosen auto/fixed branch.
    axis = locator.axis
    declaration = dict(kind='max_n', bins=None if automatic else locator._nbins,
        steps=locator._steps, integer=locator._integer, min_n_ticks=locator._min_n_ticks,
        legacy_3d=hasattr(axis, 'axes') and axis.axes.name == '3d')
    result = _native.ticker_query(dict(operation='locator_raw', locator=declaration,
        view=(vmin, vmax), tick_space=space,
        round_numbers=rcParams['axes.autolimit_mode'] == 'round_numbers'))
    return np.asarray(result['locations'])


def max_n_values(locator, vmin, vmax):
    view = _native.ticker_query(dict(operation='locator_prepare', kind='max_n',
        view=(vmin, vmax), symmetric=locator._symmetric))['view']
    # Preserve virtual dispatch to a user _raw_ticks implementation.
    locations = locator._raw_ticks(*view)
    if locator._prune == 'lower':
        locations = locations[1:]
    elif locator._prune == 'upper':
        locations = locations[:-1]
    elif locator._prune == 'both':
        locations = locations[1:-1]
    return locator.raise_if_exceeds(locations)
