"""Shared scalar declarations; native numeric owner and explicit custom callbacks.

The compatibility ndarray is queried once per mapping revision. The fixed-source
facade can later delegate getters directly to the same native owner.
"""
from weakref import WeakKeyDictionary, WeakSet

import numpy as np
from matplotlib import colors
from matplotlib.colorizer import Colorizer
from matplotlib.collections import _MeshData

from .. import _native
from .color_tables import colormap_lut

_OWNERS = WeakKeyDictionary()
_ACTIVE = WeakSet()
_KINDS = {
    colors.Normalize: 'linear', colors.CenteredNorm: 'centered',
    colors.TwoSlopeNorm: 'two_slope', colors.PowerNorm: 'power',
    colors.LogNorm: 'log', colors.SymLogNorm: 'symlog',
    colors.AsinhNorm: 'asinh', colors.BoundaryNorm: 'boundary',
    colors.NoNorm: 'identity',
}


def mapping_owner(artist):
    """Current native color revision, or None for an external callback source."""
    state = _OWNERS.get(artist)
    return None if state is None else state['owner']


def declaration(norm):
    kind = _KINDS.get(type(norm))
    if kind is None:
        return None
    spec = dict(kind=kind, vmin=norm.vmin, vmax=norm.vmax, clip=bool(norm.clip))
    if kind in ('centered', 'two_slope'):
        spec['center'] = norm.vcenter
    elif kind == 'power':
        spec['gamma'] = norm.gamma
    elif kind == 'symlog':
        trf = norm._trf
        spec.update(base=trf.base, threshold=trf.linthresh, scale=trf.linscale)
    elif kind == 'asinh':
        spec['width'] = norm._trf.linear_width
    elif kind == 'boundary':
        spec.update(edges=tuple(norm.boundaries), colors=norm.Ncmap,
                    regions=norm._n_regions, offset=norm._offset)
    return spec


def update_scalarmappable(artist):
    """Synchronize collection mapping without a Python built-in norm evaluation."""
    nested = artist in _ACTIVE
    if not nested:
        _ACTIVE.add(artist)
    try:
        return _update_scalarmappable(artist, writeback=not nested)
    finally:
        if not nested:
            _ACTIVE.discard(artist)


def _update_scalarmappable(artist, *, writeback):
    array = artist.get_array()
    if array is not None and array.ndim == 3 and type(artist.colorizer) is Colorizer:
        return _update_rgb(artist, array)
    norm = artist.norm
    spec = declaration(norm)
    cmap = artist.get_cmap()
    # Custom implementations remain a deliberate extension callback boundary.
    builtin = (array is not None and array.ndim < 3 and array.dtype.kind in 'biuf'
               and spec is not None
               and type(artist.colorizer) is Colorizer
               and type(cmap) in (colors.ListedColormap, colors.LinearSegmentedColormap))
    if not builtin:
        _OWNERS.pop(artist, None)
        artist.update_scalarmappable()
        return
    if not artist._set_mappable_flags():
        return
    if array.ndim > 1 and not isinstance(artist, _MeshData):
        raise ValueError('Collections can only map rank 1 arrays')
    alpha = artist.get_alpha()
    if np.iterable(alpha):
        if alpha.size != array.size:
            raise ValueError(f'Data array shape, {array.shape} is incompatible with alpha array shape, {alpha.shape}.')
        if alpha.shape != array.shape:
            artist._alpha = alpha = alpha.reshape(array.shape)
    lut = colormap_lut(cmap)
    # LUT is a small style declaration; source scalar arrays are never scanned
    # in Python and remain owned by the native mapping across style revisions.
    style = (tuple(spec.items()), id(cmap), lut.tobytes(),
             alpha if alpha is None or np.isscalar(alpha) else id(alpha))
    state = _OWNERS.get(artist)
    source_changed = state is None or array is not state['source']
    if source_changed or style != state['style']:
        opacity = np.asarray([] if alpha is None else alpha, dtype=np.float64)
        if source_changed:
            source = _native.ScalarMapping.prepare(np.asarray(np.ma.getdata(array)), np.ma.getmask(array))
        else:
            source = state['owner'].source_owner()
        lo, hi = source.resolve_limits(spec)
        if writeback and spec['kind'] != 'identity':
            # A setter can synchronously invoke arbitrary user callbacks.
            # Preserve callback changes rather than overwriting them with the
            # limits calculated from the earlier declaration.
            if artist.norm is norm and norm.vmin == spec['vmin'] and norm.vmin != lo:
                norm.vmin = lo
            if artist.norm is norm and norm.vmax == spec['vmax'] and norm.vmax != hi:
                norm.vmax = hi
            final_spec = declaration(artist.norm)
            resolved_spec = dict(spec, vmin=lo, vmax=hi)
            if (final_spec != resolved_spec or artist.norm is not norm
                    or artist.get_array() is not array or artist.get_cmap() is not cmap
                    or artist.get_alpha() is not alpha or cmap._lut.tobytes() != style[2]):
                # One final capture and solve, without further bound writes.
                # This is bounded even if callbacks reset limits to None or
                # synchronously request another color synchronization.
                return _update_scalarmappable(artist, writeback=False)
            spec = final_spec
        owner = source.map(spec, np.asarray(lut, dtype=np.float64), opacity)
        mapped = owner.query_rgba().reshape((*array.shape, 4))
        style = (tuple(spec.items()), id(cmap), lut.tobytes(),
                 alpha if alpha is None or np.isscalar(alpha) else id(alpha))
        state = dict(source=array, style=style, owner=owner, mapped=mapped)
        _OWNERS[artist] = state
    _publish(artist, state)


def _update_rgb(artist, array):
    if not artist._set_mappable_flags():
        return
    if not isinstance(artist, _MeshData):
        raise ValueError('Collections can only map rank 1 arrays')
    alpha = artist.get_alpha()
    if np.iterable(alpha):
        if alpha.size != array.size:
            raise ValueError(f'Data array shape, {array.shape} is incompatible with alpha array shape, {alpha.shape}.')
        if alpha.shape != array.shape:
            artist._alpha = alpha = alpha.reshape(array.shape)
    masked = np.ma.isMaskedArray(array)
    style = ('rgb', array.shape, array.dtype.str, masked,
             alpha if alpha is None or np.isscalar(alpha) else id(alpha))
    state = _OWNERS.get(artist)
    source_changed = (state is None or array is not state['source']
                      or state.get('rgb_shape') != array.shape)
    if source_changed or style != state['style']:
        opacity = np.asarray([] if alpha is None else alpha, dtype=np.float64)
        if source_changed:
            owner = _native.ScalarMapping.rgb(np.asarray(np.ma.getdata(array)), np.ma.getmask(array), opacity, masked)
        else:
            owner = state['owner'].restyle(opacity)
        owner.apply_source_effects(np.asarray(np.ma.getdata(array)), np.ma.getmask(array))
        shape = (*array.shape[:2], 4)
        mapped = owner.query_rgba().reshape(shape)
        if array.shape[2] == 4 and masked:
            mapped = np.ma.array(mapped, mask=owner.query_mask().reshape(shape), copy=False)
        state = dict(source=array, style=style, owner=owner, mapped=mapped, rgb_shape=array.shape)
        _OWNERS[artist] = state
    _publish(artist, state)


def _publish(artist, state):
    artist._mapped_colors = state['mapped']
    if artist._face_is_mapped:
        artist._facecolors = artist._mapped_colors
    else:
        artist._set_facecolor(artist._original_facecolor)
    if artist._edge_is_mapped:
        artist._edgecolors = artist._mapped_colors
    else:
        artist._set_edgecolor(artist._original_edgecolor)
    artist.stale = True
