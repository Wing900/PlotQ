"""Native template failures retain Python exception classes and diagnostics."""
import json
from pathlib import Path
import unittest
from matplotlib_gx import _native


class TemplateErrors(unittest.TestCase):
    def test_frozen_outcomes(self):
        cases = json.loads((Path(__file__).resolve().parents[1] /
                            'fixtures/template-errors/cases.json').read_text(encoding='utf-8'))
        session = _native.NativeFigureSession()
        for case in cases:
            with self.subTest(case=case):
                value = float(case['value'])
                locator = dict(kind='fixed', locations=[value])
                if case['integer']:
                    locator['integer_locations'] = [int(value)]
                request = dict(view=(-1., 1.), locator=locator,
                    formatter=dict(kind=case['kind'], format=case['template'],
                                   value_type='python_int' if case['integer'] else 'python_float',
                                   unicode_minus=False))
                try:
                    result = session.query_axis(request)
                except Exception as error:
                    self.assertEqual(type(error).__name__, case.get('error'))
                    self.assertEqual(str(error), case.get('message'))
                    self.assertEqual(list(error.args), case.get('args'))
                else:
                    self.assertNotIn('error', case)
                    self.assertEqual(result['labels'], [case['label']])
        session.close()


if __name__ == '__main__':
    unittest.main()
