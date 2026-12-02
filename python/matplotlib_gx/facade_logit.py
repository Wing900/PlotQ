"""Logit selection publication; numeric stages do not render labels."""
import numpy as np
from .facade_formatter import _stage


def logit_set_locs(formatter, locs):
    formatter._locs = np.array(locs)
    formatter._labelled.clear()
    if not formatter._minor:
        return
    iterator = iter(locs)
    continuation = None
    while True:
        phase = _stage(stage='logit_ideal', locations=iterator, continuation=continuation)
        continuation = phase.get('continuation')
        if phase['resume']:
            continue
        if phase['ideal']:
            return
        break
    if len(locs) < formatter._minor_threshold:
        if len(locs) < formatter._minor_number:
            formatter._labelled.update(locs)
        else:
            keys = _stage(stage='logit_spacing', locations=formatter._locs)['product']
            ordered = _stage(stage='logit_sort', product=keys, count=len(formatter._locs))['product']
            selected = _stage(stage='logit_tail', product=ordered, number=formatter._minor_number)['indices']
            formatter._labelled.update(locs[index] for index in selected)
