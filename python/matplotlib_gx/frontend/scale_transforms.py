"""Shared scale declarations with explicit user-transform callback boundaries."""
import numpy as np
from .. import _native


def declaration(transform, *, masked_input=False):
    from matplotlib import scale, transforms
    spec = dict(vmin=None, vmax=None, clip=False, masked_input=masked_input)
    if type(transform) is scale.LogTransform:
        spec.update(kind='log_base', base=transform.base, nonpositive_clip=transform._clip)
    elif type(transform) is scale.SymmetricalLogTransform:
        spec.update(kind='symlog', base=transform.base, threshold=transform.linthresh, scale=transform.linscale)
    elif type(transform) is scale.AsinhTransform:
        spec.update(kind='asinh', width=transform.linear_width)
    elif type(transform) is scale.LogitTransform:
        spec.update(kind='logit', nonpositive_clip=transform._clip)
    elif type(transform) is transforms.IdentityTransform:
        spec.update(kind='scaled_identity')
    else:
        return None
    return spec


def materialize(query, shape, *, masked=True):
    values = query.query_values().reshape(shape)
    return np.ma.array(values, mask=query.query_mask().reshape(shape), copy=False) if masked else values


def apply(transform, values, *, inverse=False):
    from matplotlib import scale, transforms
    if type(transform) in (scale.InvertedLogTransform, scale.InvertedSymmetricalLogTransform,
                            scale.InvertedAsinhTransform, scale.LogisticTransform):
        return apply(transform.inverted(), values, inverse=not inverse)
    if type(transform) is transforms.IdentityTransform:
        return np.asanyarray(values)
    if type(transform) in (transforms.CompositeGenericTransform, transforms.CompositeAffine2D):
        first, second = (transform._b, transform._a) if inverse else (transform._a, transform._b)
        return apply(second, apply(first, values, inverse=inverse), inverse=inverse)
    masked = isinstance(values, np.ma.MaskedArray)
    spec = declaration(transform, masked_input=masked)
    if spec is None:
        # Overrides and FuncTransform retain their own callback implementation.
        return (transform.inverted() if inverse else transform).transform(values)
    values = np.asanyarray(values)
    source = _native.ScalarMapping.prepare(np.asarray(np.ma.getdata(values)), np.ma.getmask(values))
    query = source.transform(spec, inverse=inverse)
    return materialize(query, values.shape, masked=masked)
