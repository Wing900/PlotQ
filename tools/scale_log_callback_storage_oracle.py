"""Independent mutable log-function output ownership and failure-order oracle."""
import argparse
import json
from pathlib import Path
import warnings
import numpy as np
from matplotlib import scale

FIXTURE = Path(__file__).resolve().parents[1] / 'tests/fixtures/scale-log-callback-storage.json'


def storage(value):
    if value is None:
        return None
    data = np.asarray(np.ma.getdata(value))
    return dict(dtype=str(data.dtype), shape=list(data.shape), bits=data.tobytes().hex(),
                mask=np.ma.getmaskarray(value).tolist(), masked=isinstance(value, np.ma.MaskedArray))


def execute(case, provider=None):
    transform = scale.LogTransform(2, nonpositive='clip' if case['clip'] else 'mask')
    output = np.array([9, 8, 7], dtype=case['dtype'])
    layout = case.get('layout', 'native')
    if layout == 'reverse':
        output = output[::-1]
    elif layout == 'bigendian':
        output = output.astype(output.dtype.newbyteorder('>'))
    elif layout == 'unaligned':
        aligned = output
        output = np.ndarray(aligned.shape, dtype=aligned.dtype, buffer=bytearray(aligned.nbytes+1), offset=1)
        output[...] = aligned
    if layout == 'raw_nan':
        width = output.dtype.itemsize // (2 if output.dtype.kind == 'c' else 1)
        patterns = {2: [0x7c01, 0xfc02, 0x7e03], 4: [0x7f800001, 0xff800002, 0x7fc00003], 8: [0x7ff0000000000001, 0xfff0000000000002, 0x7ff8000000000003]}[width]
        raw = output.view('u'+str(width))
        raw[...] = (patterns * 2 if output.dtype.kind == 'c' else patterns)
    if case['shape'] == 'scalar':
        output = output[0]
    elif case['shape'] == 'short':
        output = output[:1]
    elif case['shape'] == 'empty':
        output = output[:0]
    if case['masked']:
        output = np.ma.array(output, mask=np.ones(np.shape(output), dtype=bool), hard_mask=case['hard'])
    if case['readonly'] and isinstance(output, np.ndarray):
        output.flags.writeable = False
    events = []
    def function(values):
        events.append('callback')
        return output
    transform._log_funcs = {2: function}
    values = np.array([-1., 2., 4.])
    if case.get('input_mask', False):
        values = np.ma.array(values, mask=[True, False, False])
    result = None
    error = None
    with warnings.catch_warnings(record=True) as captured:
        warnings.simplefilter('always')
        try:
            result = ((transform.transform(values) if case.get('full', False) else transform.transform_non_affine(values)) if provider is None else
                      provider(transform, values))
        except Exception as failure:
            error = [type(failure).__name__, str(failure)]
    return dict(events=events, error=error, output=storage(output), result=storage(result),
                alias=result is output, warnings=[str(w.message) for w in captured])


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('mode', choices=['capture', 'check'])
    parser.add_argument('--report', type=Path)
    args = parser.parse_args()
    if args.mode == 'capture':
        rows = []
        for dtype in ['bool', 'int8', 'uint8', 'int64', 'float16', 'float32', 'float64', 'complex128']:
            for shape in ['array', 'scalar', 'short', 'empty']:
                for masked, hard in [(False, False), (True, False), (True, True)]:
                    for readonly in [False, True]:
                        for clip in [False, True]:
                            case = dict(dtype=dtype, shape=shape, masked=masked, hard=hard,
                                        readonly=readonly, clip=clip)
                            for full in [False, True]:
                                for input_mask in [False, True]:
                                    variant = dict(case, full=full, input_mask=input_mask)
                                    layouts = ['native', 'reverse', 'bigendian', 'unaligned'] if shape == 'array' else ['native']
                                    if shape == 'array' and np.dtype(dtype).kind in 'fc':
                                        layouts += ['raw_nan']
                                    for layout in layouts:
                                        layout_case = dict(variant, layout=layout)
                                        rows.append(dict(case=layout_case, expected=execute(layout_case)))
        FIXTURE.write_text(json.dumps(rows, indent=2)+'\n', encoding='utf-8', newline='\n')
        print('captured', len(rows))
        return
    from matplotlib_gx.frontend.scale_transforms import _native_non_affine, apply
    rows = json.loads(FIXTURE.read_text(encoding='utf-8'))
    bad = []
    for row in rows:
        actual = execute(row['case'], apply if row['case']['full'] else _native_non_affine)
        if actual != row['expected']:
            bad.append(dict(case=row['case'], actual=actual, expected=row['expected']))
    report = dict(cases=len(rows), failures=len(bad), examples=bad[:30])
    (args.report or FIXTURE.parents[2]/'reports/native-log-callback-storage-audit.json').write_text(
        json.dumps(report, indent=2)+'\n', encoding='utf-8', newline='\n')
    print(json.dumps(dict(cases=len(rows), failures=len(bad))))
    if bad:
        raise SystemExit(1)


if __name__ == '__main__':
    main()
