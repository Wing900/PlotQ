"""Static standard color facade: declarations and callbacks over CPU owners."""
import numpy as np
from . import _native


def initialize(cmap, family):
    from .frontend.color_tables import colormap_lut
    colormap_lut(cmap, family=family)
    cmap._update_lut_extremes()


def set_gamma(cmap, gamma):
    cmap._gamma = gamma
    cmap._init()


def update_extremes(cmap):
    _native.ColorTable.update_extremes(cmap._lut, dict(
        bad=cmap._rgba_bad, under=cmap._rgba_under, over=cmap._rgba_over))


def lookup(cmap, value, alpha=None, bytes=False):
    cmap._ensure_inited()
    value = np.ma.asarray(value)
    data = np.asarray(np.ma.getdata(value))
    # Native byte order is an input declaration; no data reduction occurs here.
    if not data.dtype.isnative:
        data = data.astype(data.dtype.newbyteorder('='))
    opacity = np.asarray([] if alpha is None else alpha, dtype=np.float64)
    if alpha is not None and opacity.ndim and opacity.shape != value.shape:
        raise ValueError(f"alpha is array-like but its shape {opacity.shape} does not match that of X {value.shape}")
    mask = np.ma.getmask(value)
    source = _native.ScalarMapping.prepare(data, mask)
    rgba, bad = source.lookup(cmap._lut, opacity, bytes)
    # Explicit masks remain shared: MultivarColormap accumulates into this array.
    bad = mask if source.has_mask() else bad.reshape(value.shape)
    return rgba.reshape(value.shape + (4,)), bad


def colormap_call(cmap, value, alpha=None, bytes=False):
    rgba, _ = cmap._get_rgba_and_mask(value, alpha=alpha, bytes=bytes)
    return rgba if np.iterable(value) else tuple(rgba)


def specification(norm, kind, clip=None):
    spec = dict(kind=kind, vmin=norm.vmin, vmax=norm.vmax,
                clip=bool(norm.clip if clip is None else clip))
    if kind in ('centered', 'two_slope'):
        spec['center'] = norm.vcenter
    elif kind == 'power':
        spec['gamma'] = norm.gamma
    elif kind == 'symlog':
        spec.update(base=norm._trf.base, threshold=norm._trf.linthresh,
                    scale=norm._trf.linscale)
    elif kind == 'asinh':
        spec['width'] = norm._trf.linear_width
    elif kind == 'boundary':
        spec.update(edges=tuple(norm.boundaries), colors=norm.Ncmap,
                    regions=norm._n_regions, offset=norm._offset)
    return spec


def _source(value):
    return _native.ScalarMapping.prepare(np.asarray(np.ma.getdata(value)), np.ma.getmask(value))


def norm_call(norm, value, clip, kind):
    prepared, scalar = norm.process_value(value)
    if kind in ('power', 'two_slope') or norm.vmin is None or norm.vmax is None:
        norm.autoscale_None(prepared)
    effective_clip = norm.clip if clip is None else clip
    if kind == 'linear' and effective_clip and norm.vmin != norm.vmax:
        lo, _ = norm.process_value(norm.vmin)
        hi, _ = norm.process_value(norm.vmax)
        prepared = prepared.astype(np.result_type(prepared.dtype, lo.dtype, hi.dtype))
    query = _source(prepared).normalize(specification(norm, kind, clip))
    result = np.ma.array(query.query_values().reshape(prepared.shape),
                         mask=query.query_mask().reshape(prepared.shape), copy=False)
    return result[0] if scalar else result


def norm_inverse(norm, value, kind):
    if not norm.scaled():
        raise ValueError('Not invertible until both vmin and vmax are set')
    if kind == 'power':
        prepared, scalar = norm.process_value(value)
    else:
        scalar = not np.iterable(value)
        prepared = np.ma.asarray(value)
    if kind == 'linear':
        lo, _ = norm.process_value(norm.vmin)
        hi, _ = norm.process_value(norm.vmax)
        prepared = prepared.astype(np.result_type(prepared.dtype, lo.dtype, hi.dtype))
    query = _source(prepared).normalize(specification(norm, kind), inverse=True, scalar=scalar or kind == 'linear')
    values = query.query_values().reshape(prepared.shape)
    if kind == 'two_slope':
        return values[()] if scalar else values
    result = np.ma.array(values, mask=query.query_mask().reshape(prepared.shape), copy=False)
    return result.flat[0] if scalar else result


def autoscale(norm, value):
    with norm.callbacks.blocked():
        norm.vmin = norm.vmax = None
        norm.autoscale_None(value)
    norm._changed()


def autoscale_none(norm, value, kind='linear'):
    value = np.asanyarray(value)
    if isinstance(value, np.ma.MaskedArray) and not np.shape(value.mask):
        value = value.data
    source = _source(value)
    if norm.vmin is None:
        norm.vmin = source.resolve_limits(specification(norm, kind))[0]
    if norm.vmax is None:
        norm.vmax = source.resolve_limits(specification(norm, kind))[1]


def two_slope_autoscale(norm, value):
    autoscale_none(norm, value)
    if norm.vmin is None or norm.vmax is None:
        raise TypeError('Cannot compare an unresolved normalization limit with vcenter')
    source = _source(np.asanyarray(value))
    norm.vmin = source.resolve_limits(specification(norm, 'two_slope'))[0]
    norm.vmax = source.resolve_limits(specification(norm, 'two_slope'))[1]


def centered_autoscale(norm, value):
    half = _source(np.asanyarray(value)).centered_halfrange(norm.vcenter)
    norm.halfrange = np.ma.masked if half is None else half


def centered_autoscale_none(norm, value):
    value = np.asanyarray(value)
    if norm.halfrange is None and value.size:
        norm.autoscale(value)


def identity(value):
    return np.ma.array(value) if np.iterable(value) else value


def image_rgba(value, alpha=None, bytes=False, norm=True):
    data = np.asarray(np.ma.getdata(value))
    mask = np.ma.getmask(value)
    opacity = np.asarray([] if alpha is None else alpha, dtype=np.float64)
    if value.shape[2] == 3 and opacity.ndim and opacity.size:
        opacity = np.broadcast_to(opacity, value.shape[:2])
    owner = _native.ScalarMapping.rgb(data, mask, opacity,
                                      isinstance(value, np.ma.MaskedArray), bytes, norm)
    owner.apply_source_effects(data, mask)
    if owner.shares_input():
        return value
    rgba = owner.query_rgba().reshape(value.shape[:2] + (4,))
    if isinstance(value, np.ma.MaskedArray) and value.shape[2] == 4:
        rgba = np.ma.array(rgba, mask=owner.query_mask().reshape(rgba.shape), copy=False)
    return rgba


def to_rgba(colorizer, value, alpha=None, bytes=False, norm=True):
    if isinstance(value, np.ndarray) and value.ndim == 3:
        return colorizer._pass_image_data(value, alpha, bytes, norm)
    value = np.ma.asarray(value)
    if norm:
        # Dynamic dispatch preserves explicit user norm overrides.
        value = colorizer.norm(value)
    return colorizer.cmap(value, alpha=alpha, bytes=bytes)


def colorizer_autoscale(colorizer, value, missing=False):
    if value is None:
        raise TypeError('You must first set_array for mappable')
    if missing:
        colorizer.norm.autoscale_None(value)
    else:
        colorizer.norm.autoscale(value)
