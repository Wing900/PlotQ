"""Freeze Python's integer mini-language outputs without a native dependency."""
import json
from pathlib import Path


def main():
    values = [-2**127, -2**63, -1000001, -65, -1, 0, 1, 65, 1000001,
              2**63 - 1, 2**64 - 1, 2**127 - 1]
    specifications = ['', '08', '+08', ' 08', '24', '>24', '<24', '^24',
                      '=24', '+24', ' 24', ',', '_', '024,', '024_', '#',
                      'd', '+024d', '024,d', '024_d', '#x', '#024x']
    rows = ['&[']
    for value in values:
        for specification in specifications:
            expected = format(value, specification)
            rows.append(f'    ({value}_i128, {json.dumps(specification)}, {json.dumps(expected)}),')
    rows.append(']')
    root = Path(__file__).resolve().parents[1]
    (root / 'src-core/gx-engine/src/solve/axis/integer_format_reference.rs').write_text(
        '\n'.join(rows) + '\n', encoding='utf-8', newline='\n')
    print(f'{len(values) * len(specifications)} frozen Python integer formats')


if __name__ == '__main__':
    main()
