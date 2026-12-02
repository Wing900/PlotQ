"""Category metadata and user text conversion; native tick rounding and lookup."""
from matplotlib_gx import _native


def format_ticks(formatter, values):
    # Keep source conversion order and duplicate-key replacement semantics.
    mapping = {value: formatter._text(key) for key, value in formatter._units.items()}
    return _native.ticker_query(dict(operation='category', values=values,
                                    mapping=mapping))['labels']
