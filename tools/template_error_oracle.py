"""Freeze template error behavior from the pinned Python runtime."""
import hashlib
import json
from pathlib import Path
import sys


def main():
    cases = []
    templates = {
        'str_method': ['{missing}', '{other}', '{}', '{0}', '{12}', '{x.foo}',
                       '{pos.foo}', '{x[0]}', '{pos[0]}', '{x!q}', '{x!rr}',
                       '{x', 'x}', '{x:.}', '{pos:.}'],
        'format_str': ['%', '%d %d', '%%', '%q', '%*f', '%(x)s', '%d'],
    }
    for kind, patterns in templates.items():
        for template in patterns:
            for value in [1.5, -12, float('inf'), float('nan')]:
                try:
                    result = (template.format(x=value, pos=0) if kind == 'str_method'
                              else template % value)
                    outcome = {'label': result}
                except Exception as error:
                    outcome = {'error': type(error).__name__, 'message': str(error),
                               'args': list(error.args)}
                cases.append(dict(kind=kind, template=template,
                                  value=repr(value), integer=isinstance(value, int),
                                  **outcome))
    root = Path(__file__).resolve().parents[1] / 'tests/fixtures/template-errors'
    root.mkdir(parents=True, exist_ok=True)
    data = (json.dumps(cases, ensure_ascii=False, indent=2) + '\n').encode()
    (root / 'cases.json').write_bytes(data)
    (root / 'manifest.json').write_text(json.dumps(dict(python=sys.version,
        cases=len(cases), sha256=hashlib.sha256(data).hexdigest()), indent=2) + '\n',
        encoding='utf-8', newline='\n')
    print(f'{len(cases)} independent template outcomes')


if __name__ == '__main__':
    main()
