"""Locale input ownership and source-free calendar queries."""
import datetime as dt
import locale
import time
import unittest
from unittest.mock import patch
from matplotlib_gx import _native, facade_dates


class DateLocaleResources(unittest.TestCase):
    def setUp(self):
        self.saved=[locale.setlocale(category) for category in (locale.LC_CTYPE,locale.LC_TIME)]
        locale.setlocale(locale.LC_CTYPE,'Chinese (Simplified)_China.936')
        locale.setlocale(locale.LC_TIME,'zh_CN.UTF-8')

    def tearDown(self):
        for category,name in zip((locale.LC_CTYPE,locale.LC_TIME),self.saved):locale.setlocale(category,name)

    def test_owned_snapshot_survives_host_and_declaration_changes(self):
        metadata=facade_dates.locale_metadata()
        owner=_native.NativeDateLocale(metadata,locale.setlocale(locale.LC_CTYPE),65001)
        day=dt.datetime(2024,2,3,4,5,6,123456)
        expected=day.strftime('%A %B %x %X')
        metadata['months'].clear();metadata['probe_outputs'].clear()
        locale.setlocale(locale.LC_TIME,'C');locale.setlocale(locale.LC_CTYPE,'C')
        with patch.object(time,'strftime',side_effect=AssertionError('calendar source solver')):
            self.assertEqual(owner.format([2024,2,3,4,5,6,123456],'%A %B %x %X'),expected)

    def test_process_zone_modifiers_use_captured_locale_bytes(self):
        from matplotlib import dates
        for ctype in ['C','en_US.UTF-8','Chinese (Simplified)_China.936','Japanese_Japan.932','German_Germany.1252']:
            locale.setlocale(locale.LC_CTYPE,ctype)
            for culture in ['C','en_US.UTF-8','zh_CN.UTF-8','ja_JP.UTF-8','de_DE.UTF-8','fr_FR.UTF-8']:
                locale.setlocale(locale.LC_TIME,culture)
                owner=facade_dates.declare_inputs(dt.timezone.utc)
                for pattern in ['%#z %#Z %Ez %EZ %Oz %OZ','[%Z] %f %:z','%a %B %x']:
                    expected=dates.DateFormatter(pattern,dt.timezone.utc)(20000.)
                    with patch.object(time,'strftime',side_effect=AssertionError('calendar source solver')):
                        self.assertEqual(owner.format(20000.,dates.get_epoch(),pattern),expected)

    def test_ordinal_owner_retains_shared_locale_and_unicode_zone_names(self):
        from matplotlib import dates
        locale.setlocale(locale.LC_TIME,'C')
        zone=dt.timezone(dt.timedelta(microseconds=1234567),'A%\ud800')
        expected=dates.DateFormatter('%%Z',zone)(1.)
        owner=facade_dates.declare_inputs(zone)
        try:dates.DateFormatter('%Z',zone)(1.)
        except UnicodeEncodeError as error:failure=(error.object,error.start,error.end,error.encoding,error.reason)
        else:self.fail('official invalid name did not fail')
        with patch.object(time,'strftime',side_effect=AssertionError('calendar source solver')):
            self.assertEqual(owner.format(1.,dates.get_epoch(),'%%Z'),expected)
            with self.assertRaises(UnicodeEncodeError) as caught:owner.format(1.,dates.get_epoch(),'%Z')
            error=caught.exception
            self.assertEqual((error.object,error.start,error.end,error.encoding,error.reason),failure)


if __name__=='__main__':unittest.main()
