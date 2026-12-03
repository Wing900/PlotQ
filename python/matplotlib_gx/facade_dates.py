"""Immutable date input declarations; public source activation remains pending."""
import datetime as dt
import locale
import time
from dateutil import tz


def _microseconds(value):
    return (value.days * 86400 + value.seconds) * 1_000_000 + value.microseconds


def _rule(value):
    if hasattr(value, 'm'):
        result = dict(kind='month_weekday', month=value.m, week=value.w, weekday=value.d)
    else:
        result = dict(kind='day', number=value.d, julian=value.julian)
    result['at_seconds'] = value.hour * 3600 + value.minute * 60 + value.second
    return result


def zone_declaration(zone):
    """Read fixed or TZif inputs; no timestamp query or custom tzinfo callback."""
    if type(zone) in (dt.timezone, tz.tzutc, tz.tzoffset):
        offset = zone.utcoffset(None)
        daylight = zone.dst(None)
        declaration = dict(offsets=[(_microseconds(offset), 0, zone.tzname(None) or '')],
                           before=0, first_local=_microseconds(offset), transitions=[],
                           tail=dict(kind='fixed', offset=0))
        return declaration, daylight is None
    if type(zone) is not tz.tzfile:
        raise TypeError('date input declaration requires a fixed or TZif timezone')
    offsets = []
    def index(info):
        item = (_microseconds(info.utcoff), _microseconds(info.dstoff), info.tzname or '')
        if item not in offsets:
            offsets.append(item)
        return offsets.index(item)
    before = index(zone._tti_before)
    transitions = [(int(second), index(info)) for second, info in zip(zone._trans_utc, zone._ttinfos)]
    future = zone._tz_after
    if hasattr(future, 'std'):
        tail = dict(kind='annual', standard=index(future.std), daylight=index(future.dst),
                    start=_rule(future.start), end=_rule(future.end))
    else:
        tail = dict(kind='fixed', offset=index(future))
    return dict(offsets=offsets, before=before, transitions=transitions, tail=tail,
                first_local=_microseconds(zone._ttinfo_list[0].utcoff)), False


def c_locale_declaration():
    """The frozen C-locale resource; other locale ingestion is separate work."""
    if locale.setlocale(locale.LC_TIME) != 'C':
        raise ValueError('C-locale input declaration requested in another locale')
    return dict(abbreviated_weekdays=['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'],
        weekdays=['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday', 'Sunday'],
        abbreviated_months=['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'],
        months=['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'],
        periods=['AM', 'PM'], date='%m/%d/%y', time='%H:%M:%S', date_time='%a %b %e %H:%M:%S %Y',
        long_date='%A, %B %d, %Y', long_date_time='%A, %B %d, %Y %H:%M:%S')


def process_zone_declaration():
    """Read the three CRT timezone input states once when inputs change."""
    return [(time.strftime('%z', (2000, 1, 2, 3, 4, 5, 6, 2, state)),
             time.strftime('%Z', (2000, 1, 2, 3, 4, 5, 6, 2, state))) for state in (-1, 0, 1)]


def declare_inputs(zone):
    """Create an immutable value resource; its caller owns revision and lifetime."""
    from . import _native
    declaration, unknown = zone_declaration(zone)
    return _native.NativeDateInputs(declaration, declare_locale(), process_zone_declaration(), unknown)


def locale_metadata():
    """Read fixed locale inputs; no query date, Figure state or cache is used."""
    monday = dt.datetime(2000, 1, 3)
    months = [dt.datetime(2000, month, 1) for month in range(1, 13)]
    weekdays = [monday + dt.timedelta(days=index) for index in range(7)]
    probes = [dt.datetime([1, 1899, 2000, 2024, 9999][index % 5], index % 12 + 1,
                          index * 7 % 27 + 1, index, index * 13 % 60, index * 17 % 60)
              for index in range(24)]
    return dict(abbreviated_weekdays=[day.strftime('%a') for day in weekdays],
                weekdays=[day.strftime('%A') for day in weekdays],
                abbreviated_months=[day.strftime('%b') for day in months],
                months=[day.strftime('%B') for day in months],
                periods=[dt.datetime(2000, 1, 1, hour).strftime('%p') for hour in (0, 12)],
                probe_parts=[[day.year, day.month, day.day, day.hour, day.minute,
                              day.second, day.microsecond] for day in probes],
                probe_outputs=[[day.strftime(pattern) for pattern in ('%x', '%X', '%c', '%#x', '%#c')]
                               for day in probes])


def declare_locale():
    """Own a locale snapshot; its caller decides when changed inputs replace it."""
    from . import _native
    time_locale = locale.setlocale(locale.LC_TIME)
    ctype = locale.setlocale(locale.LC_CTYPE)
    suffix = time_locale.rsplit('.', 1)[-1].lower()
    code_page = 0 if time_locale == 'C' else (65001 if suffix in ('utf8', 'utf-8') else int(suffix))
    metadata = locale_metadata()
    if (time_locale, ctype) != (locale.setlocale(locale.LC_TIME), locale.setlocale(locale.LC_CTYPE)):
        raise RuntimeError('locale inputs changed while reading metadata')
    return _native.NativeDateLocale(metadata, ctype, code_page)
