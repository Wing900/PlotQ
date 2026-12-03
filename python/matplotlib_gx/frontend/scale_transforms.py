"""Shared scale declarations with explicit user-transform callback boundaries."""
import numpy as np
from .. import _native


def _declaration(transform, *, masked_input=False):
    from matplotlib import scale, transforms
    spec = dict(vmin=None, vmax=None, clip=False, masked_input=masked_input)
    if type(transform) in (scale.LogTransform, scale.InvertedLogTransform):
        spec.update(kind='log_base', base=transform.base, nonpositive_clip=getattr(transform, '_clip', True))
    elif type(transform) in (scale.SymmetricalLogTransform, scale.InvertedSymmetricalLogTransform):
        spec.update(kind='symlog', base=transform.base, threshold=transform.linthresh, scale=transform.linscale)
    elif type(transform) in (scale.AsinhTransform, scale.InvertedAsinhTransform):
        spec.update(kind='asinh', width=transform.linear_width)
    elif type(transform) in (scale.LogitTransform, scale.LogisticTransform):
        spec.update(kind='logit', nonpositive_clip=getattr(transform, '_clip', getattr(transform, '_nonpositive', 'mask') == 'clip'))
    elif type(transform) is transforms.IdentityTransform:
        spec.update(kind='scaled_identity')
    else:
        return None
    return spec


def materialize(query, shape, *, masked=True):
    values = query.query_values().reshape(shape)
    return np.ma.array(values, mask=query.query_mask().reshape(shape), copy=False) if masked else values


def _known(transform):
    from matplotlib import scale, transforms
    return type(transform) in (
        scale.LogTransform, scale.InvertedLogTransform,
        scale.SymmetricalLogTransform, scale.InvertedSymmetricalLogTransform,
        scale.AsinhTransform, scale.InvertedAsinhTransform,
        scale.LogitTransform, scale.LogisticTransform,
        transforms.IdentityTransform, transforms.CompositeGenericTransform,
        transforms.BlendedGenericTransform)


def declaration(transform, *, masked_input=False):
    """A whole-transform declaration requires no active instance-owned hooks."""
    from matplotlib import scale, transforms
    if type(transform) in (scale.InvertedLogTransform, scale.InvertedSymmetricalLogTransform,
                          scale.InvertedAsinhTransform, scale.LogisticTransform):
        return None
    if type(transform) is scale.LogTransform:
        from .logarithm_dispatch import plain_declaration
        if not plain_declaration(transform):
            return None
    hooks = ('transform',) if type(transform) is transforms.IdentityTransform else (
        'transform', 'transform_non_affine', 'transform_affine', 'get_affine')
    if any(name in vars(transform) for name in hooks):
        return None
    return _declaration(transform, masked_input=masked_input)


def _native_non_affine(transform, values):
    from matplotlib import scale
    masked = isinstance(values, np.ma.MaskedArray)
    inverse = type(transform) in (scale.InvertedLogTransform,
        scale.InvertedSymmetricalLogTransform, scale.InvertedAsinhTransform,
        scale.LogisticTransform)
    if type(transform) in (scale.AsinhTransform, scale.InvertedAsinhTransform):
        from .scale_stages import asinh
        return asinh(transform, values, inverse=inverse)
    if type(transform) in (scale.LogTransform, scale.InvertedLogTransform):
        from . import logarithm_dispatch
        result = (logarithm_dispatch.inverse(transform, values) if inverse else
                  logarithm_dispatch.forward(transform, values))
        if result is not logarithm_dispatch.UNRESOLVED:
            return result
    spec = _declaration(transform, masked_input=masked)
    if (type(transform) is scale.InvertedSymmetricalLogTransform
            and 'inverted' in vars(transform)):
        spec['inverse_linear_boundary'] = apply(transform.inverted(), transform.linthresh)
    values = np.asanyarray(values)
    source = _native.ScalarMapping.prepare(np.asarray(np.ma.getdata(values)), np.ma.getmask(values))
    return materialize(source.transform(spec, inverse=inverse), values.shape, masked=masked)


def _non_affine(transform, values):
    from matplotlib import transforms
    if 'transform_non_affine' in vars(transform):
        return transform.transform_non_affine(values)
    if type(transform) is transforms.IdentityTransform:
        return values
    if type(transform) is transforms.BlendedGenericTransform:
        x, y = transform._x, transform._y
        if x.is_affine and y.is_affine:
            return values
        if x == y and x.input_dims == 2:
            return _non_affine(x, values)
        x_values = (_non_affine(x, values)[:, 0:1] if x.input_dims == 2 else
                    _non_affine(x, values[:, 0]))
        y_values = (_non_affine(y, values)[:, 1:] if y.input_dims == 2 else
                    _non_affine(y, values[:, 1]))
        if x.input_dims != 2:
            x_values = x_values.reshape((len(x_values), 1))
        if y.input_dims != 2:
            y_values = y_values.reshape((len(y_values), 1))
        concatenate = np.ma.concatenate if (isinstance(x_values, np.ma.MaskedArray)
                       or isinstance(y_values, np.ma.MaskedArray)) else np.concatenate
        return concatenate((x_values, y_values), 1)
    if type(transform) in (transforms.CompositeGenericTransform, transforms.CompositeAffine2D):
        if transform._a.is_affine and transform._b.is_affine:
            return values
        if not transform._a.is_affine and transform._b.is_affine:
            return _non_affine(transform._a, values)
        return _non_affine(transform._b, apply(transform._a, values))
    if _known(transform):
        return _native_non_affine(transform, values)
    # Explicit user transform, including FuncTransform, owns this method.
    return transform.transform_non_affine(values)


def _affine(transform, values):
    if 'transform_affine' in vars(transform):
        return transform.transform_affine(values)
    # Transform.transform_affine always dispatches through get_affine, including
    # explicit instance hooks and the standard blended/composite Artist cache.
    return apply(transform.get_affine(), values)


def apply(transform, values, *, inverse=False):
    from matplotlib import transforms
    if inverse:
        return apply(transform.inverted(), values)
    if 'transform' in vars(transform):
        return transform.transform(values)
    if type(transform) is transforms.IdentityTransform:
        return np.asanyarray(values)
    if not _known(transform):
        return transform.transform(values)
    # Standard Transform.transform owns shape plumbing around the two methods.
    # Hook calls retain the exact input shape and source ordering.
    values = np.asanyarray(values)
    ndim = values.ndim
    values = values.reshape((-1, transform.input_dims))
    result = _affine(transform, _non_affine(transform, values))
    if ndim == 0:
        assert not np.ma.is_masked(result)
        return result[0, 0]
    if ndim == 1:
        return result.reshape(-1)
    if ndim == 2:
        return result
    raise ValueError('Input values must have shape (N, {0}) or ({0},)'.format(transform.input_dims))


def non_affine(transform, values):
    """Execute the non-affine method with the caller-owned shape unchanged."""
    return _non_affine(transform, values)
