"""Autoscale declarations and standard publication, with native numerical stages."""
import numpy as np
from matplotlib import _api, ticker, rcParams
from matplotlib.projections.polar import RadialLocator
from .facade import _scale
from .facade_range import expand_limits, _scale_policy, radial_zero_allowed, declared_limits
from .frontend.figure_authority import authority
from .frontend.scale_transforms import apply
from .frontend.numeric_diagnostics import publish


def view_limits(axis, locator, limits, session):
    method = getattr(locator.view_limits, '__func__', None)
    if method is RadialLocator.view_limits:
        limits = view_limits(axis, locator.base, limits, session)
        return session.query_autoscale(dict(operation='radial_view', limits=declared_limits(limits),
            zero_allowed=radial_zero_allowed(locator, session)))['limits']
    rounding = rcParams['axes.autolimit_mode'] == 'round_numbers'
    tick_space = 9
    if method is ticker.Locator.view_limits:
        declaration = dict(kind='default')
    elif method is ticker.MaxNLocator.view_limits:
        bins = None if locator._nbins == 'auto' else locator._nbins
        if bins is None and rounding:
            tick_space = axis.get_tick_space()
        declaration = dict(kind='max_n', bins=bins, steps=locator._steps,
            symmetric=locator._symmetric, integer=locator._integer,
            min_n_ticks=locator._min_n_ticks)
    elif method is ticker.LinearLocator.view_limits:
        declaration = dict(kind='linear', count=locator.numticks)
    elif method is ticker.MultipleLocator.view_limits:
        declaration = dict(kind='multiple', base=locator._edge.step, offset=locator._offset)
    elif method is ticker.LogLocator.view_limits:
        minimum = session.query_autoscale(dict(operation='minimum',
            values=[other.get_minpos() for other in locator.axis._get_shared_axis()]))['value']
        declaration = dict(kind='log', base=locator._base, minpos=minimum)
    elif method is ticker.SymmetricalLogLocator.view_limits:
        declaration = dict(kind='symlog', base=locator._base)
    else:
        return locator.view_limits(*limits)  # Explicit user extension.
    declaration['round_numbers'] = rounding
    result = session.query_autoscale(dict(operation='view', limits=declared_limits(limits),
        locator=declaration, tick_space=tick_space))
    if result['warning']:
        _api.warn_external('Data has no positive values, and therefore cannot be log-scaled.')
    return result['limits']


def limit_range(axis, limits, minpos, session):
    scale = _scale_policy(axis)
    if scale is None:
        return axis._scale.limit_range_for_scale(*limits, minpos)
    dtype = np.asarray(minpos).dtype
    result = session.query_autoscale(dict(operation='limit', limits=declared_limits(limits),
        scale=scale, minpos=minpos, minpos_precision=dtype.name if dtype.kind == 'f' else 'float64'))
    convert = float if result['minimum_defaulted'] or not isinstance(minpos, np.generic) else dtype.type
    return [convert(result['limits'][i]) if result['replaced'][i] else limits[i] for i in range(2)]


def _mutable_margin(values, margin, session, zero_nonfinite, raw_scalars):
    python_input = raw_scalars and all(type(value) in (int, float) for value in values)
    python_integer = raw_scalars and all(type(value) is int for value in values)
    values = np.asanyarray(values)
    first = session.query_autoscale(dict(operation='margin_difference', limits=values,
        input_precision=values.dtype.name, python_integer_input=python_integer))
    if not python_input:
        publish(first['diagnostics'])
    # A source callback can change the ndarray value, dtype or shape. Read all
    # multiplication metadata only after publishing the subtraction event.
    operand = np.asarray(margin)
    shape = operand.shape
    difference = first['value'] if python_input else values.dtype.type(first['value'])
    arithmetic = np.result_type(operand, difference)
    if python_input:
        converted = session.query_autoscale(dict(operation='margin_cast', value=difference,
            precision=arithmetic.name))
        publish(converted['diagnostics'])
        difference = converted['value']
        operand = np.asarray(margin)
        shape = operand.shape
    result = session.query_autoscale(dict(operation='margin_array', limits=values,
        difference=difference, margin=operand, input_precision=values.dtype.name,
        arithmetic_precision=arithmetic.name, zero_nonfinite=zero_nonfinite))
    publish(result['diagnostics'])
    if operand.size != 1:
        # The source checks truth of isfinite(delta) before endpoint updates.
        bool(np.empty(shape, dtype=bool))
    expanded = np.asarray(result['limits'], dtype=result['precision'])
    if result['delta_array']:
        expanded = expanded.reshape((2, *shape))
    return expanded, result['finite_delta']


def margin_values(values, margin, session, *, zero_nonfinite=True, raw_scalars=False):
    if isinstance(margin, np.ndarray):
        return _mutable_margin(values, margin, session, zero_nonfinite, raw_scalars)
    python_scalars = raw_scalars and all(type(value) in (int, float) for value in values) and type(margin) in (int, float)
    python_integers = raw_scalars and all(type(value) is int for value in values)
    if python_integers:
        input_precision = 'int64'  # Exact Python subtraction is declared separately.
        arithmetic = np.result_type(0, margin)
    else:
        values = np.asarray(values, dtype=np.result_type(*values)) if raw_scalars else np.asanyarray(values)
        input_precision = values.dtype.name
        arithmetic = np.result_type(0.0, margin) if python_scalars else np.result_type(values[0], margin)
    # dtype resolution is declaration metadata; all endpoint arithmetic is native.
    result = session.query_autoscale(dict(operation='margin', limits=values,
        margin=margin, input_precision=input_precision,
        arithmetic_precision=arithmetic.name, zero_nonfinite=zero_nonfinite,
        weak_margin=isinstance(margin, int) and not isinstance(margin, np.generic),
        python_integer_input=python_integers))
    if not python_scalars:
        publish(result.get('diagnostics', ()))
    expanded = np.asarray(result['limits'], dtype=result['precision'])
    if python_scalars:
        convert = int if python_integers and type(margin) is int else float
        expanded = [convert(value) for value in expanded]
    return expanded, result['finite_delta']


def transformed_margin(axis, limits, margin, session, *, skip_nonfinite=False,
                       transform=None, inverse=None):
    declaration = _scale(axis)
    if declaration['kind'] != 'user_transformed' and not isinstance(margin, np.ndarray) and np.asanyarray(limits).dtype == np.dtype('float64'):
        result = session.query_autoscale(dict(operation='transform_margin', limits=declared_limits(limits),
            margin=margin, scale=declaration,
            clip=getattr(axis.get_transform(), '_clip', False), skip_nonfinite=skip_nonfinite))
        publish(result.get('diagnostics', ()))
        return np.asarray(result['limits'])
    if transform is None:
        transform = axis.get_transform()
        inverse = transform.inverted()
    values, finite = margin_values(apply(transform, limits), margin, session)
    if skip_nonfinite and not finite:
        return limits
    return apply(inverse, values)


def autoscale_view(axes, tight=None, scalex=True, scaley=True):
    if tight is not None:
        axes._tight = bool(tight)
    shared = {name: axes._shared_axes[name].get_siblings(axes) for name in 'xy'}
    enabled = dict(x=scalex, y=scaley)
    stickies = dict(x=[], y=[])
    if axes.use_sticky_edges:
        for name in 'xy':
            axis = axes._axis_map[name]
            if getattr(axes, '_'+name+'margin') and enabled[name] and axis._get_autoscale_on():
                for other in shared[name]:
                    for artist in other._get_data_children():
                        edges = artist._sticky_edges
                        if edges is not None and getattr(edges, name):
                            stickies[name].extend(getattr(edges, name))
    session = authority(axes.get_figure(root=True)).session
    for name in 'xy':
        axis = axes._axis_map[name]
        margin = getattr(axes, '_'+name+'margin')
        if not (enabled[name] and axis._get_autoscale_on()):
            continue
        initial = session.query_autoscale(dict(operation='summary',
            intervals=[getattr(other.dataLim, 'interval'+name) for other in shared[name]],
            explicit=getattr(axes._viewLim, 'mutated'+name)()))['limits']
        if initial is None:
            continue
        locator = axis.get_major_locator()
        limits = expand_limits(axis, initial, session, locator)
        minpos = np.float64(session.query_autoscale(dict(operation='minimum',
            values=[getattr(other.dataLim, 'minpos'+name) for other in shared[name]]))['value'])
        raw_stickies = np.asarray(stickies[name])
        bounds = session.query_autoscale(dict(operation='sticky', limits=declared_limits(limits),
            values=raw_stickies, positive_only=axis.get_scale() == 'log'))['bounds']
        bounds = [None if v is None else raw_stickies.dtype.type(v) for v in bounds]
        limits = finish_range(axis, limits, minpos, margin, bounds, session)
        if not axes._tight:
            limits = view_limits(axis, locator, limits, session)
        getattr(axes, 'set_'+name+'bound')(*limits)


def finish_range(axis, limits, minpos, margin, bounds, session):
    """Native continuous solve, with explicit transport for user transforms/dtypes."""
    scale = _scale(axis)
    if (scale['kind'] != 'user_transformed' and not isinstance(margin, np.ndarray)
            and np.asanyarray(limits).dtype == np.dtype('float64')):
        result = session.query_autoscale(dict(operation='solve_body',
            limits=declared_limits(limits), scale=scale, minpos=minpos, margin=margin,
            clip=getattr(axis.get_transform(), '_clip', False), bounds=bounds))
        publish(result.get('diagnostics', ()))
        values = np.asarray(result['limits'])
        return [bounds[i] if result['replaced'][i] else values[i] for i in range(2)]
    transform = inverse = None
    if scale['kind'] == 'user_transformed':
        transform = axis.get_transform()
        inverse = transform.inverted()
    limits = limit_range(axis, limits, minpos, session)
    limits = transformed_margin(axis, limits, margin, session, transform=transform, inverse=inverse)
    clamped = session.query_autoscale(dict(operation='clamp', limits=declared_limits(limits), bounds=bounds))
    return [bounds[i] if clamped['replaced'][i] else limits[i] for i in range(2)]


def autoscale_axis3d(axes, axis, v0, v1, minpos, margin, set_bound, tight):
    session = authority(axes.get_figure(root=True)).session
    locator = axis.get_major_locator()
    limits = expand_limits(axis, [v0, v1], session, locator)
    limits = limit_range(axis, limits, minpos, session)
    if margin > 0:
        limits = transformed_margin(axis, limits, margin, session)
    if not tight:
        limits = view_limits(axis, locator, limits, session)
    set_bound(*limits, axes._view_margin)


def set_lim3d(axes, axis, lower=None, upper=None, *, emit=True, auto=False,
              view_margin=None, axmin=None, axmax=None, minpos=np.inf):
    if upper is None:
        if np.iterable(lower):
            lower, upper = lower
        elif axmax is None:
            upper = axis.get_view_interval()[1]
    if lower is None and axmin is None:
        lower = axis.get_view_interval()[0]
    if axmin is not None:
        if lower is not None:
            raise TypeError("Cannot pass both 'lower' and 'min'")
        lower = axmin
    if axmax is not None:
        if upper is not None:
            raise TypeError("Cannot pass both 'upper' and 'max'")
        upper = axmax
    if np.isinf(lower) or np.isinf(upper):
        raise ValueError(f'Axis limits {lower}, {upper} cannot be infinite')
    if view_margin is None:
        view_margin = axes._view_margin if rcParams['axes3d.automargin'] else 0
    session = authority(axes.get_figure(root=True)).session
    if view_margin > 0 and getattr(axis, '_scale', None) is not None:
        transform = inverse = None
        if _scale(axis)['kind'] == 'user_transformed':
            transform = axis.get_transform()
            inverse = transform.inverted()
        limits = limit_range(axis, [lower, upper], minpos, session)
        lower, upper = transformed_margin(axis, limits, view_margin, session,
            skip_nonfinite=True, transform=transform, inverse=inverse)
    else:
        (lower, upper), _ = margin_values([lower, upper], view_margin, session, zero_nonfinite=False, raw_scalars=True)
    if not auto and hasattr(axes, '_auto_aspect_restore_limits'):
        index = {axes.xaxis: 0, axes.yaxis: 2, axes.zaxis: 4}[axis]
        axes._auto_aspect_restore_limits[index] = None
        axes._auto_aspect_restore_limits[index + 1] = None
    return axis._set_lim(lower, upper, emit=emit, auto=auto)
