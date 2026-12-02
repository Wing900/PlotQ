"""Capture UTC calendar fields from unchanged Matplotlib num2date."""
import datetime as dt
import hashlib
import json
from pathlib import Path
import random
import warnings
import matplotlib
from matplotlib import dates
import numpy as np


def main():
    rng = random.Random(0xDACAFE)
    epochs = ['1970-01-01T00:00:00', '0001-01-01T00:00:00',
              '0000-12-31T00:00:00', '2000-02-29T12:34:56.123456',
              '1900-01-01T00:00:00', '1970-01-01T05:30:00+05:30']
    rows = ['&[']
    count = 0
    with warnings.catch_warnings():
        warnings.simplefilter('ignore', UserWarning)
        for epoch in epochs:
            dates._epoch = None
            dates.set_epoch(epoch)
            values = [-25550.0000000001, -25550., -1.0000000001, -1.,
                      -1e-12, -0., 0., 1e-12, .5, 1., 25550., 25550.0000000001]
            for _ in range(400):
                date = dt.datetime(rng.randint(50, 9950), rng.randint(1, 12),
                    rng.randint(1, 28), rng.randrange(24), rng.randrange(60),
                    rng.randrange(60), rng.randrange(1_000_000), tzinfo=dt.timezone.utc)
                values.append(float(dates.date2num(date)))
            for value in values:
                try:
                    result = dates.num2date(value, tz=dt.timezone.utc)
                except ValueError:
                    continue  # This fixture covers valid civil products only.
                fields = [result.year, result.month, result.day, result.hour,
                          result.minute, result.second, result.microsecond]
                rows.append(f'    ({json.dumps(epoch)}, {repr(float(value))}, {fields}),')
                count += 1
    rows.append(']')
    root = Path(__file__).resolve().parents[1]
    data = ('\n'.join(rows)+'\n').encode()
    (root/'src-core/gx-engine/src/solve/date_reference.rs').write_bytes(data)
    source = Path(dates.__file__).read_bytes()
    (root/'reports/native-date-calendar-oracle.json').write_text(json.dumps(dict(
        matplotlib=matplotlib.__version__, numpy=np.__version__, cases=count,
        epochs=epochs, source_sha256=hashlib.sha256(source).hexdigest(),
        fixture_sha256=hashlib.sha256(data).hexdigest(),
        scope='UTC numerical calendar component; timezone, formatter and public facade integration pending'),
        indent=2)+'\n', encoding='utf-8', newline='\n')
    print(f'{count} official UTC calendar products')


if __name__ == '__main__':
    main()
