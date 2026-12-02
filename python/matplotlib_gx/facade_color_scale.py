"""ScaleNorm declaration orchestration over shared native scalar transactions."""
import numpy as np
from . import _native
from .facade_color import _source
from .frontend.scale_transforms import apply, declaration as transform_declaration, materialize


def declaration(norm, *, masked_input=True, clip=None):
    spec = transform_declaration(norm._trf, masked_input=masked_input)
    if spec is not None:
        spec.update(vmin=norm.vmin, vmax=norm.vmax, clip=bool(norm.clip if clip is None else clip))
    return spec


def call(norm, value, clip=None):
    value, scalar = norm.process_value(value)
    if norm.vmin is None or norm.vmax is None:
        norm.autoscale_None(value)
    spec = declaration(norm, clip=clip)
    if spec is None:
        return _external_call(norm, value, scalar, clip)
    query = _source(value).normalize(spec)
    result = np.ma.array(query.query_values().reshape(value.shape),
                         mask=query.query_mask().reshape(value.shape), copy=False)
    if norm.vmin == norm.vmax:
        return result
    return result[0] if scalar else result


def inverse(norm, value):
    if not norm.scaled():
        raise ValueError('Not invertible until scaled')
    if norm.vmin > norm.vmax:
        raise ValueError('vmin must be less or equal to vmax')
    bounds = apply(norm._trf, [norm.vmin, norm.vmax])
    _native.ScalarMapping.validate_transform_bounds(bounds[0], bounds[1])
    value, scalar = norm.process_value(value)
    query = _source(value).affine(bounds[0], bounds[1], inverse=True)
    result = apply(norm._trf, materialize(query, value.shape), inverse=True).reshape(value.shape)
    return result[0] if scalar else result


def autoscale_none(norm, value, base_norm_cls=None):
    value = np.asanyarray(value)
    spec = declaration(norm, masked_input=isinstance(value, np.ma.MaskedArray))
    from matplotlib.colors import Normalize
    if spec is None or (base_norm_cls is not None and base_norm_cls is not Normalize):
        transformed = apply(norm._trf, value)
        query = _source(value).select_domain(np.asarray(np.ma.getdata(transformed)), np.ma.getmask(transformed))
        filtered = materialize(query, (query.len(),)) if query.len() else np.ma.masked
        from .facade_color import autoscale_none as affine_autoscale
        if base_norm_cls is None or base_norm_cls is Normalize:
            affine_autoscale(norm, filtered)
        else:
            base_norm_cls.autoscale_None(norm, filtered)
        return
    source = _source(value)
    if norm.vmin is None:
        norm.vmin = source.resolve_limits(spec)[0]
    if norm.vmax is None:
        norm.vmax = source.resolve_limits(declaration(norm, masked_input=isinstance(value, np.ma.MaskedArray)))[1]


def _external_call(norm, value, scalar, clip):
    if norm.vmin > norm.vmax:
        raise ValueError('vmin must be less or equal to vmax')
    if norm.vmin == norm.vmax:
        query = _source(value).normalize(dict(kind='linear', vmin=norm.vmin, vmax=norm.vmax, clip=False))
        return materialize(query, value.shape)
    if norm.clip if clip is None else clip:
        value = materialize(_source(value).clipped(norm.vmin, norm.vmax), value.shape)
    transformed = apply(norm._trf, value)
    bounds = apply(norm._trf, [norm.vmin, norm.vmax])
    query = _source(transformed).affine(bounds[0], bounds[1])
    result = materialize(query, value.shape)
    return result[0] if scalar else result
