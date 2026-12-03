"""Array declarations for shared native validation; no host value reductions."""
import numpy as np
from .. import _native
from .numeric_diagnostics import publish


def all_values(values, predicate):
    if np.ma.isMaskedArray(values):
        valid, event = _native.numeric_all_predicate(
            np.asarray(np.ma.getdata(values)), predicate, np.asarray(np.ma.getmask(values)))
    else:
        valid, event = _native.numeric_all_predicate(np.asarray(values), predicate)
    publish([event])
    return valid
