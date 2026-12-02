"""Ticker declarations for the standard source facade; no numeric solver."""
import locale
import numpy as np
from matplotlib import ticker, rcParams, _api
from .frontend.figure_authority import authority


def _session(axis):
    return authority(axis.get_figure(root=True)).session


def formatter_declaration(formatter, *, presentation=False):
    if not presentation and any(name in vars(formatter) for name in ('format_ticks', 'set_locs', '__call__')):
        return None
    kind = type(formatter)
    if presentation:
        kind = ticker.EngFormatter if isinstance(formatter, ticker.EngFormatter) else ticker.ScalarFormatter
    common = dict(unicode_minus=rcParams['axes.unicode_minus'])
    if kind is ticker.NullFormatter:
        return dict(kind='null', **common)
    if kind is ticker.FixedFormatter:
        return dict(kind='fixed', labels=formatter.seq, offset=formatter.offset_string, **common)
    if kind is ticker.PercentFormatter:
        return dict(kind='percent', maximum=formatter.xmax, decimals=formatter.decimals,
                    symbol=formatter._symbol or '', symbol_is_tex=formatter._is_latex,
                    use_tex=rcParams['text.usetex'], **common)
    if kind in (ticker.ScalarFormatter, ticker.EngFormatter):
        result = dict(kind='scalar' if kind is ticker.ScalarFormatter else 'engineering',
            offset_mode='auto' if formatter._useOffset else ('fixed' if formatter.offset else 'disabled'),
            offset_value=formatter.offset, scientific=formatter._scientific,
            power_limits=tuple(formatter._powerlimits), offset_threshold=formatter._offset_threshold,
            use_locale=formatter._useLocale, math_text=formatter._useMathText,
            use_tex=formatter._usetex, **common)
        if kind is ticker.EngFormatter:
            result.update(unit=formatter.unit, places=formatter.places, separator=formatter.sep)
        if formatter._useLocale:
            conventions = locale.localeconv()
            result['locale'] = {name: conventions[name] for name in
                                ('decimal_point', 'thousands_sep', 'grouping')}
        return result
    log_types = {ticker.LogFormatter:'log', ticker.LogFormatterExponent:'log_exponent',
                 ticker.LogFormatterMathtext:'log_mathtext', ticker.LogFormatterSciNotation:'log_scientific'}
    if kind in log_types:
        threshold = formatter._linthresh
        if threshold is None:
            try:
                threshold = formatter.axis.get_transform().linthresh
            except AttributeError:
                pass
        return dict(kind=log_types[kind], base=formatter._base,
                    label_only_base=formatter.labelOnlyBase, threshold=threshold,
                    minor_thresholds=formatter.minor_thresholds,
                    min_exponent=rcParams['axes.formatter.min_exponent'], **common)
    if kind is ticker.LogitFormatter:
        return dict(kind='logit', use_overline=formatter._use_overline, one_half=formatter._one_half,
                    minor=formatter._minor, minor_threshold=formatter._minor_threshold,
                    minor_number=formatter._minor_number, **common)
    if kind in (ticker.FormatStrFormatter, ticker.StrMethodFormatter):
        result = dict(kind='format_str' if kind is ticker.FormatStrFormatter else 'str_method',
                      format=formatter.fmt, **common)
        if kind is ticker.StrMethodFormatter:
            conventions = locale.localeconv()
            result['locale'] = {name: conventions[name] for name in
                                ('decimal_point', 'thousands_sep', 'grouping')}
        return result
    return None


def format_ticks(axis, formatter, locations):
    declaration = formatter_declaration(formatter)
    if declaration is None:
        return formatter.format_ticks(locations)  # Explicit extension callback.
    dtype = getattr(locations, 'dtype', None)
    declaration['value_type'] = (dtype.name if dtype is not None else
        'python_' + (type(locations[0]).__name__ if len(locations) else 'float'))
    locator = dict(kind='fixed', locations=locations)
    if dtype is not None and dtype.kind in 'iu':
        locator['integer_locations'] = locations
    result = _session(axis).query_axis(dict(view=tuple(axis.get_view_interval()),
        locator=locator,
        formatter=declaration))
    for name, value in result.get('formatter_state', {}).items():
        if name == '_locs':
            value = np.array(locations) if type(formatter) is ticker.LogitFormatter else locations
        elif name == '_labelled':
            formatter._labelled.clear()
            formatter._labelled.update(value)
            continue
        elif name == '_sublabels' and value is not None:
            value = set(value)
        elif name == 'offset' and declaration.get('offset_mode') == 'auto' and value:
            value = np.float64(value)
        setattr(formatter, name, value)
    return result['labels']


def formatter_offset(formatter):
    """Render current published state; do not re-run set_locs or offset selection."""
    locations = formatter._locs
    if len(locations) == 0:
        return ''
    declaration = formatter_declaration(formatter, presentation=True)
    declaration.update(operation='offset', current_offset=formatter.offset,
                       current_order=formatter._orderOfMagnitude)
    axis = formatter.axis
    return _session(axis).query_axis(dict(view=tuple(axis.get_view_interval()),
        locator=dict(kind='fixed', locations=locations), formatter=declaration))['offset']


def locator_declaration(locator):
    if any(name in vars(locator) for name in ('__call__', 'tick_values')):
        return None
    axis = locator.axis
    kind = type(locator)
    if kind is ticker.NullLocator:
        return dict(kind='null')
    if kind is ticker.FixedLocator:
        result = dict(kind='fixed', locations=locator.locs, bins=locator.nbins)
        if locator.locs.dtype.kind in 'iu':
            result['integer_locations'] = locator.locs
        return result
    if kind is ticker.MultipleLocator:
        return dict(kind='multiple', base=locator._edge.step, offset=locator._offset)
    if kind is ticker.LinearLocator:
        return dict(kind='linear', count=locator.numticks, presets=list(locator.presets.items()))
    if kind is ticker.IndexLocator:
        return dict(kind='index', base=locator._base, offset=locator.offset)
    if kind is ticker.AutoMinorLocator:
        if axis.get_scale() == 'log':
            _api.warn_external('AutoMinorLocator does not work on logarithmic scales')
            return dict(kind='null')
        major = axis.get_majorticklocs()
        count = _session(axis).query_tick_selection(dict(operation='major_count',
            view=axis.get_view_interval(), major=major))['count']
        if locator.ndivs is None and count >= 2:
            locator.ndivs = rcParams['ytick.minor.ndivs' if axis.axis_name == 'y'
                                    else 'xtick.minor.ndivs']
        return dict(kind='auto_minor', locations=major,
                    divisions=None if locator.ndivs in (None, 'auto') else locator.ndivs)
    if kind in (ticker.AutoLocator, ticker.MaxNLocator):
        return dict(kind='auto' if kind is ticker.AutoLocator else 'max_n',
                    bins=None if locator._nbins == 'auto' else locator._nbins,
                    steps=locator._steps, symmetric=locator._symmetric,
                    integer=locator._integer, prune=locator._prune or '',
                    min_n_ticks=locator._min_n_ticks,
                    legacy_3d=hasattr(axis, 'axes') and axis.axes.name == '3d',
                    round_numbers=rcParams['axes.autolimit_mode'] == 'round_numbers')
    if kind is ticker.LogLocator:
        subs = locator._subs
        return dict(kind='log', base=locator._base,
                    subs_mode=subs if isinstance(subs, str) else '',
                    subs=[] if isinstance(subs, str) else subs,
                    numticks=None if locator.numticks == 'auto' else locator.numticks,
                    minpos=axis.get_minpos(), classic=rcParams['_internal.classic_mode'])
    if kind is ticker.SymmetricalLogLocator:
        return dict(kind='symlog', base=locator._base, threshold=locator._linthresh,
                    subs=locator._subs, numticks=locator.numticks)
    if kind is ticker.AsinhLocator:
        return dict(kind='asinh', width=locator.linear_width, numticks=locator.numticks,
                    symmetry_threshold=locator.symthresh, base=locator.base,
                    subs=[] if locator.subs is None else locator.subs)
    if kind is ticker.LogitLocator:
        return dict(kind='logit', minor=locator._minor,
                    bins=axis.get_tick_space() if locator._nbins == 'auto' else locator._nbins,
                    minpos=axis.get_minpos())
    return None


def locate(axis, locator):
    declaration = locator_declaration(locator)
    if declaration is None:
        return locator()  # Explicit user/domain extension callback.
    request = dict(view=tuple(axis.get_view_interval()), tick_space=axis.get_tick_space(),
                   locator=declaration, formatter=dict(kind='null'))
    if declaration['kind'] == 'index':
        request['data'] = tuple(axis.get_data_interval())
    result = _session(axis).query_axis(request)
    if type(locator) is ticker.FixedLocator:
        phase, stride = result['fixed_slice']
        locations = locator.locs if locator.nbins is None else locator.locs[phase::stride]
    else:
        locations = np.asarray(result['locations'])
    return locator.raise_if_exceeds(locations)


def major_locations(axis):
    return locate(axis, axis.major.locator)


def minor_locations(axis):
    minor = np.asarray(locate(axis, axis.minor.locator))
    if axis.remove_overlapping_locs:
        major = locate(axis, axis.major.locator)
        transform = axis._scale.get_transform()
        indices = _session(axis).query_tick_selection(dict(operation='minor',
            minor=transform.transform(minor), major=transform.transform(major),
            view=transform.transform(axis.get_view_interval())))['indices']
        minor = minor[indices]
    return minor


def update_ticks(axis):
    groups = []
    for which, parameters, locations, get_ticks in (
            (axis.major, axis._major_tick_kw, axis.get_majorticklocs, axis.get_major_ticks),
            (axis.minor, axis._minor_tick_kw, axis.get_minorticklocs, axis.get_minor_ticks)):
        if (axis._tick_group_visible(parameters)
                and not isinstance(which.locator, ticker.NullLocator)):
            locs = locations()
            labels = format_ticks(axis, which.formatter, locs)
            ticks = get_ticks(len(locs))
            for tick, loc, label in zip(ticks, locs, labels):
                tick.update_position(loc)
                tick.label1.set_text(label)
                tick.label2.set_text(label)
            groups.extend(ticks)
    if not groups:
        return []
    view = _session(axis).query_tick_selection(dict(operation='interval',
        view=tuple(axis.get_view_interval()), automargin3d=hasattr(axis, 'axes')
        and axis.axes.name == '3d' and rcParams['axes3d.automargin']))['view']
    interval = axis.get_transform().transform(view)
    transformed = []
    for tick in groups:
        try:
            transformed.append(axis.get_transform().transform(tick.get_loc()))
        except AssertionError:
            transformed.append(None)
    indices = _session(axis).query_tick_selection(dict(operation='visible',
        view=interval, locations=transformed))['indices']
    return [groups[index] for index in indices]
