"""Independent DateLocator range defaults across configurable Gregorian epochs."""
import argparse
import itertools
import json
import warnings
from pathlib import Path
import numpy as np
from matplotlib import dates

FIXTURE = Path(__file__).parents[1] / 'fixtures' / 'date-range.json'


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--capture', action='store_true')
    args = parser.parse_args()
    if args.capture:
        epochs = ['1970-01-01', '2000-01-01T12:34:56', '1858-11-17', '0000-01-01',
                  '-0010-03-01T03:04:05', '2033-05-02T00:00:00.123456789',
                  '2010-02-04T12:34:56+05:30', '1999', '2000-02']
        limits = [[-float('inf'), float('inf')], [float('nan'), 2.], [1., 1.],
                  [2., 1.], [1., 1.00000001], [1., 1.000001]]
        rows = []
        old_epoch = dates._epoch
        try:
            for epoch, frequency, pair in itertools.product(epochs, range(9), limits):
                dates._epoch = epoch
                if frequency == 8:
                    locator = dates.AutoDateLocator()
                    declaration = dict(kind='auto_date', epoch=epoch)
                elif frequency == 7:
                    locator = dates.MicrosecondLocator(interval=7)
                    declaration = dict(kind='date', epoch=epoch, frequency=frequency, interval=7)
                else:
                    locator = dates.RRuleLocator(dates.rrulewrapper(frequency, interval=3))
                    declaration = dict(kind='date', epoch=epoch, frequency=frequency, interval=3)
                with warnings.catch_warnings():
                    warnings.simplefilter('ignore')
                    expected = locator.nonsingular(*pair)
                rows.append(dict(declaration=dict(operation='expand', limits=pair, locator=declaration), expected=expected))
        finally:
            dates._epoch = old_epoch
        FIXTURE.write_text(json.dumps(rows, indent=2, allow_nan=True), encoding='utf-8', newline='\n')
        print('captured', len(rows))
        return
    from matplotlib_gx._native import NativeFigureSession
    session = NativeFigureSession()
    identity = session.identity()
    rows = json.loads(FIXTURE.read_text(encoding='utf-8'))
    for index, row in enumerate(rows):
        result = session.query_limits(row['declaration'])
        np.testing.assert_allclose(result['limits'], row['expected'], rtol=2e-14, atol=2e-14, err_msg=str(index))
    assert session.identity() == identity, 'range queries must not publish revisions'
    session.close()
    try:
        session.query_limits(rows[0]['declaration'])
    except ValueError:
        pass
    else:
        raise AssertionError('closed session accepted a range query')
    print('verified', len(rows), 'date policy cases and query lifecycle')


if __name__ == '__main__':
    main()
