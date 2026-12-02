"""Capture numeric n fields using actual C locales in the pinned runtime."""
import hashlib
import json
import locale
from pathlib import Path
import sys
import numpy as np


def main():
    cases = []
    locales = ['C', 'English_United States.1252', 'German_Germany.1252',
               'French_France.1252', 'Hindi_India.1252']
    formats = ['n', '.2n', '.0n', '#n', '#.0n', '08n', '+012n', ' 014n',
               '020n', '0=20n', '>20n', '_<20n', '*^20n', 'z.3n', ',n', '_n']
    values = {
        'float16': [0., -0., 1234., -1234., .00001, 65472., float('inf'), float('nan')],
        'float32': [0., -0., 1234.5, -1234.5, 1.234e12, 1e-7, float('inf'), float('nan')],
        'float64': [0., -0., 1234.5, -1234.5, 1.234e12, 1e-7, float('inf'), float('nan')],
        'int64': [0, 1, -1, 1234, -1234, 2**53+1, -2**63, 2**63-1],
        'uint64': [0, 1, 1234, 2**53+1, 2**63+1, 2**64-1],
    }
    original = locale.setlocale(locale.LC_NUMERIC)
    try:
        for name in locales:
            locale.setlocale(locale.LC_NUMERIC, name)
            declaration = {key: locale.localeconv()[key] for key in
                           ('decimal_point', 'thousands_sep', 'grouping')}
            for dtype, raw in values.items():
                for specification in formats:
                    for index, value in enumerate(np.array(raw, dtype=dtype)):
                        try:
                            outcome = {'label': format(value, specification)}
                        except Exception as error:
                            outcome = {'error': type(error).__name__, 'message': str(error)}
                        cases.append(dict(locale_name=name, locale=declaration,
                            dtype=dtype, value=str(int(value)) if dtype.endswith('int64') else repr(float(value)),
                            specification=specification, pos=index, **outcome))
    finally:
        locale.setlocale(locale.LC_NUMERIC, original)
    destination = Path(__file__).resolve().parents[1] / 'tests/fixtures/template-locales'
    destination.mkdir(parents=True, exist_ok=True)
    data = (json.dumps(cases, ensure_ascii=False, indent=2)+'\n').encode()
    (destination/'cases.json').write_bytes(data)
    (destination/'manifest.json').write_text(json.dumps(dict(python=sys.version,
        numpy=np.__version__, cases=len(cases), locales=locales,
        sha256=hashlib.sha256(data).hexdigest()), indent=2)+'\n', encoding='utf-8', newline='\n')
    print(f'{len(cases)} independent actual-locale outcomes')


if __name__ == '__main__':
    main()
