"""Isolated Matplotlib oracle for standard non-log locator declarations."""
from pathlib import Path
import hashlib
import json
import matplotlib as mpl
from matplotlib import ticker
from matplotlib.figure import Figure


def main():
    assert mpl.__version__ == '3.11.2'
    root = Path(__file__).resolve().parents[1]
    output = ['// Matplotlib 3.11.2 oracle, generated independently of GX.',
              '#[rustfmt::skip]', 'const REFERENCE: &[BasicCase] = &[']
    ranges = [(-1., 3.), (3., -1.), (0., 0.), (.00003, .00009), (1e8, 1e8+5), (-40., -11.)]
    count = 0
    limits = []
    for low, high in ranges:
        for n in (0, 1, 2, 11, 1001):
            with mpl.rc_context():
                values = [float(v) for v in ticker.LinearLocator(n).tick_values(low, high)]
            output.append(f'    (0, {low!r}, {high!r}, {n!r}, 0.0, &{values!r}),')
            count += 1
            for rounding in (False, True):
                with mpl.rc_context({'axes.autolimit_mode': 'round_numbers' if rounding else 'data'}):
                    try:
                        pair = [float(v) for v in ticker.LinearLocator(n).view_limits(low, high)]
                        expected = f'Some({pair!r})'
                    except (ValueError, ZeroDivisionError):
                        expected = 'None'
                limits.append(f'    (0, {low!r}, {high!r}, {float(n)!r}, 0.0, {str(rounding).lower()}, {expected}),')
        for base in (.1, 1., 2.5, 10.):
            for offset in (-.3, 0., 2.):
                values = [float(v) for v in ticker.MultipleLocator(base, offset).tick_values(low, high)]
                output.append(f'    (1, {low!r}, {high!r}, {base!r}, {offset!r}, &{values!r}),')
                count += 1
                for rounding in (False, True):
                    with mpl.rc_context({'axes.autolimit_mode': 'round_numbers' if rounding else 'data'}):
                        pair = [float(v) for v in ticker.MultipleLocator(base, offset).view_limits(low, high)]
                    limits.append(f'    (1, {low!r}, {high!r}, {base!r}, {offset!r}, {str(rounding).lower()}, Some({pair!r})),')
                values = [float(v) for v in ticker.IndexLocator(base, offset).tick_values(low, high)]
                output.append(f'    (2, {low!r}, {high!r}, {base!r}, {offset!r}, &{values!r}),')
                count += 1
    output += ['];', '#[rustfmt::skip]', 'const LIMIT_REFERENCE: &[LimitCase] = &[', *limits, '];', '#[rustfmt::skip]', 'const MINOR_REFERENCE: &[MinorCase] = &[']
    for low, high in [(-1.,3.),(3.,-1.),(.13,.87),(-.1,.1)]:
        for major in [[0.,1.,2.],[5.,0.,2.5],[.1,.3,.5],[1.,0.,1.,2.]]:
            for divisions in (None,1,2,7):
                figure=Figure(); ax=figure.subplots(); ax.set_xlim(low,high)
                ax.xaxis.set_major_locator(ticker.FixedLocator(major))
                locator=ticker.AutoMinorLocator('auto' if divisions is None else divisions)
                ax.xaxis.set_minor_locator(locator)
                values=[float(v) for v in locator()]
                n='None' if divisions is None else f'Some({divisions})'
                output.append(f'    ({low!r}, {high!r}, &{major!r}, {n}, &{values!r}),')
    output += ['];','']
    p = root/'src-core/gx-engine/src/solve/axis/basic/basic_reference.rs'
    p.parent.mkdir(exist_ok=True, parents=True)
    # Rust requires decimal syntax for the floating count field.
    text = '\n'.join(output)
    for n in (0, 1, 2, 11, 1001):
        text = text.replace(f', {n}, 0.0, &', f', {n}.0, 0.0, &')
    p.write_text(text, encoding='utf-8', newline='\n')
    manifest = dict(matplotlib=mpl.__version__, cases=count, view_limit_cases=len(limits), minor_cases=64,
                    ticker_sha256=hashlib.sha256(Path(ticker.__file__).read_bytes()).hexdigest(),
                    fixture_sha256=hashlib.sha256(p.read_bytes()).hexdigest())
    (root/'reports/native-basic-ticks-reference.json').write_text(json.dumps(manifest,indent=2)+'\n',encoding='utf-8',newline='\n')
    print(json.dumps(manifest))


if __name__ == '__main__':
    main()
