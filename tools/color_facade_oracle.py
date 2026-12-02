"""Refresh standard color API expectations using the pinned independent upstream."""
import json
from pathlib import Path
import matplotlib
import numpy as np
from matplotlib import colors
from matplotlib.colorizer import Colorizer

assert matplotlib.__version__ == '3.11.2'
assert np.__version__ == '2.5.4'
path = Path(__file__).resolve().parents[1] / 'tests/fixtures/color-facade.json'
fixture = json.loads(path.read_text())
for case in fixture['cases']:
    value = np.array(case['input'], dtype=case['dtype'])
    if case['kind'] == 'norm' or case['masked']:
        value = np.ma.array(value, mask=case['mask'])
    if case['kind'] == 'norm':
        norm = getattr(colors, case['name'])(*case['args'])
        result = norm.inverse(value) if case['inverse'] else norm(value, case['clip'])
    else:
        result = Colorizer._pass_image_data(value, .7, case['bytes'], case['norm'])
        case.update(identity=result is value, source=np.ma.getdata(value).tolist(),
                    source_mask=np.ma.getmaskarray(value).tolist())
    case.update(result=np.ma.getdata(result).tolist(), result_mask=np.ma.getmaskarray(result).tolist(),
                result_dtype=str(np.asarray(result).dtype))
path.write_text(json.dumps(fixture, indent=2) + '\n', newline='\n')
print(f"{len(fixture['cases'])} independent standard API cases")
