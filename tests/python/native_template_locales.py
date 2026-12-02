"""Native n-field presentation is driven by a frozen locale declaration."""
import json
from pathlib import Path
import unittest
from unittest.mock import patch
import numpy as np
from matplotlib import rc_context, ticker
from matplotlib.figure import Figure
from matplotlib_gx import _native
from matplotlib_gx import facade_ticker


class TemplateLocales(unittest.TestCase):
    def test_frozen_numeric_locale(self):
        cases = json.loads((Path(__file__).resolve().parents[1] /
                           'fixtures/template-locales/cases.json').read_text(encoding='utf-8'))
        session = _native.NativeFigureSession()
        for case in cases:
            with self.subTest(dtype=case['dtype'], value=case['value'],
                              spec=case['specification'], locale=case['locale_name']):
                locator = dict(kind='fixed', locations=[float(case['value'])])
                if case['dtype'] in ('int64', 'uint64'):
                    locator['integer_locations'] = [int(case['value'])]
                request = dict(view=(-1., 1.), locator=locator,
                    formatter=dict(kind='str_method', value_type=case['dtype'],
                        format='{x:'+case['specification']+'}',
                        unicode_minus=False, locale=case['locale']))
                try:
                    result = session.query_axis(request)
                except Exception as error:
                    self.assertEqual(type(error).__name__, case.get('error'))
                    self.assertEqual(str(error), case.get('message'))
                else:
                    self.assertNotIn('error', case)
                    self.assertEqual(result['labels'], [case['label']])
        session.close()

    def test_standard_declarations_use_native_locale_snapshot(self):
        cases = json.loads((Path(__file__).resolve().parents[1] /
                           'fixtures/template-locales/cases.json').read_text(encoding='utf-8'))
        axis = Figure().subplots().xaxis
        axis.set_view_interval(-1., 1.)
        selected = [case for case in cases if case['value'] in ('1234', '1234.0', '1234.5')]
        with rc_context({'axes.unicode_minus': False}), \
                patch.object(ticker.StrMethodFormatter, '__call__', side_effect=AssertionError('old formatter')):
            for case in selected:
                with self.subTest(case=case):
                    raw = int(case['value']) if case['dtype'] in ('int64', 'uint64') else float(case['value'])
                    locations = np.array([raw], dtype=case['dtype'])
                    formatter = ticker.StrMethodFormatter('{x:'+case['specification']+'}')
                    formatter.set_axis(axis)
                    with patch('locale.localeconv', return_value=case['locale']):
                        if 'error' in case:
                            with self.assertRaises(Exception) as caught:
                                facade_ticker.format_ticks(axis, formatter, locations)
                            self.assertEqual(type(caught.exception).__name__, case['error'])
                            self.assertEqual(str(caught.exception), case['message'])
                        else:
                            self.assertEqual(facade_ticker.format_ticks(axis, formatter, locations), [case['label']])


if __name__ == '__main__':
    unittest.main()
