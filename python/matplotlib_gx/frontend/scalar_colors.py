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

_OWNERS = WeakKeyDictionary()
_ACTIVE = WeakSet()
_KINDS = {
    colors.Normalize: 'linear', colors.CenteredNorm: 'centered',
    colors.TwoSlopeNorm: 'two_slope', colors.PowerNorm: 'power',
    colors.LogNorm: 'log', colors.SymLogNorm: 'symlog',
    colors.AsinhNorm: 'asinh', colors.BoundaryNorm: 'boundary',
    colors.NoNorm: 'identity',
}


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
    norm = artist.norm
    spec = declaration(norm)
    cmap = artist.get_cmap()
    # Custom implementations remain a deliberate extension callback boundary.
    # RGB is retained on its existing path until native parity
    # is established; this transitional dispatch never rejects accepted input.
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
    cmap._ensure_inited()
    lut = cmap._lut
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
