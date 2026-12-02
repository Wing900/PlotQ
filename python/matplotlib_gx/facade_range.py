"""Axis range setter facade: native policies with standard unit/callback ordering."""
import math
import numpy as np
from matplotlib.projections.polar import RadialLocator
from matplotlib import _api, ticker, dates, scale as mscale
from .facade import _scale
from .frontend.figure_authority import authority


def declared_limits(limits):
    """Unbox size-one endpoint arrays for the native scalar declaration only."""
    return [value.reshape(-1)[0] if isinstance(value,np.ndarray) and value.size==1 else value
            for value in limits]


def radial_zero_allowed(locator, session):
    if getattr(locator._zero_in_bounds, '__func__', None) is not RadialLocator._zero_in_bounds:
        zero_allowed = locator._zero_in_bounds()  # Explicit user override.
    else:
        scale_axis = locator.base.axis
        scale = _scale_policy(scale_axis)
        if scale is None:
            zero_allowed = scale_axis._scale.limit_range_for_scale(0, 1, 1e-5)[0] == 0
        else:
            zero_allowed = session.query_limits(dict(operation='finalize', limits=[0., 1.],
                scale=scale, minpos=1e-5, reversed=False))['limits'][0] == 0
    return zero_allowed


def _locator_policy(axis, limits, session, locator=None):
    if locator is None:
        locator = axis.get_major_locator()
    method = getattr(locator.nonsingular, '__func__', None)
    if method is RadialLocator.nonsingular:
        zero_allowed = radial_zero_allowed(locator, session)
        if zero_allowed and tuple(limits) == (-math.inf, math.inf):
            return dict(kind='constant', limits=[0., 1.])
        return _locator_policy(axis, limits, session, locator.base)
    if method is ticker.Locator.nonsingular:
        return dict(kind='default')
    if method is ticker.LogLocator.nonsingular:
        return dict(kind='log', base=locator._base,
                    shared_minpos=[other.get_minpos() for other in locator.axis._get_shared_axis()])
    if method is ticker.LogitLocator.nonsingular:
        return dict(kind='logit', minpos=locator.axis.get_minpos() if locator.axis is not None else 1e-7)
    if method is dates.AutoDateLocator.nonsingular:
        return dict(kind='auto_date', epoch=dates.get_epoch() if not all(map(math.isfinite, limits)) else None)
    if method is dates.DateLocator.nonsingular:
        unit_method = getattr(locator._get_unit, '__func__', None)
        interval_method = getattr(locator._get_interval, '__func__', None)
        declaration = dict(kind='date', epoch=dates.get_epoch() if not all(map(math.isfinite, limits)) else None)
        if unit_method is dates.DateLocator._get_unit:
            declaration['frequency'] = dates.DAILY
        elif unit_method is dates.RRuleLocator._get_unit:
            declaration['frequency'] = locator.rule._rrule._freq
        elif unit_method is dates.MicrosecondLocator._get_unit:
            declaration['frequency'] = dates.MICROSECONDLY
        else:
            declaration['user_unit_days'] = locator._get_unit()
        if interval_method is dates.DateLocator._get_interval:
            declaration['interval'] = 1
        elif interval_method is dates.RRuleLocator._get_interval:
            declaration['interval'] = locator.rule._rrule._interval
        elif interval_method is dates.MicrosecondLocator._get_interval:
            declaration['interval'] = locator._interval
        else:
            declaration['interval'] = locator._get_interval()
        return declaration
    return locator.nonsingular


def _scale_policy(axis):
    scale = axis._scale
    declaration = _scale(axis)
    if declaration['kind'] != 'user_transformed':
        return declaration
    if type(scale) is mscale.FuncScale:
        return dict(kind='linear')
    if type(scale) is mscale.FuncScaleLog:
        return dict(kind='log', base=scale.base)
    return None


def expand_limits(axis, limits, session, locator=None):
    policy = _locator_policy(axis, declared_limits(limits), session, locator)
    if callable(policy):
        return policy(*limits)
    result = session.query_limits(dict(operation='expand', limits=declared_limits(limits), locator=policy))
    if result['warning'] == 'positive':
        _api.warn_external('Data has no positive values, and therefore cannot be log-scaled.')
    elif result['warning'] == 'probability':
        _api.warn_external('Data has no values between 0 and 1, and therefore cannot be logit-scaled.')
    return result['limits']


def set_lim(axis, v0, v1, *, emit=True, auto):
    name = axis._get_axis_name()
    axis.axes._process_unit_info([(name, (v0, v1))], convert=False)
    v0 = axis.axes._validate_converted_limits(v0, axis.convert_units)
    v1 = axis.axes._validate_converted_limits(v1, axis.convert_units)
    if v0 is None or v1 is None:
        old0, old1 = axis.get_view_interval()
        if v0 is None:
            v0 = old0
        if v1 is None:
            v1 = old1
    if axis.get_scale() == 'log' and (v0 <= 0 or v1 <= 0):
        old0, old1 = axis.get_view_interval()
        if v0 <= 0:
            _api.warn_external(f'Attempt to set non-positive {name}lim on a log-scaled axis will be ignored.')
            v0 = old0
        if v1 <= 0:
            _api.warn_external(f'Attempt to set non-positive {name}lim on a log-scaled axis will be ignored.')
            v1 = old1
    if v0 == v1:
        _api.warn_external(f'Attempting to set identical low and high {name}lims makes transformation singular; automatically expanding.')
    reversed_axis = bool(v0 > v1)
    session = authority(axis.get_figure(root=True)).session
    limits = expand_limits(axis, [v0, v1], session)
    scale = _scale_policy(axis)
    if scale is None:
        limits = axis.limit_range_for_scale(*limits)
        scale = dict(kind='linear')
    v0, v1 = session.query_limits(dict(operation='finalize', limits=declared_limits(limits), scale=scale,
                                      minpos=axis.get_minpos(), reversed=reversed_axis))['limits']
    axis.set_view_interval(v0, v1, ignore=True)
    for shared in axis._get_shared_axes():
        shared._stale_viewlims[name] = False
    axis._set_autoscale_on(auto)
    if emit:
        axis.axes.callbacks.process(name+'lim_changed', axis.axes)
        for other in axis._get_shared_axes():
            if other is axis.axes:
                continue
            other._axis_map[name]._set_lim(v0, v1, emit=False, auto=auto)
            other.callbacks.process(name+'lim_changed', other)
            other_figure = other.get_figure(root=False)
            if other_figure != axis.get_figure(root=False):
                other_figure.canvas.draw_idle()
    axis.stale = True
    return v0, v1
