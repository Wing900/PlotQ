"""Shared geometry for the MSAA4 double gate (A task).

The gate judges two different things on purpose:

    semantic   what the picture means: where the ink is, how many pieces it
               has, where each dash sits, how thick a cap is, whether the
               clip really clipped. These are hard and no image tolerance can
               excuse them.
    aa         how the picture antialiases: a 4x MSAA stroke only carries
               coverage in quarters, Agg carries it continuously, so the
               1 px boundary of every stroke is allowed to differ.

Both gates read the same foreground mask. The mask is coverage, not color, so
it survives the premultiplied/straight difference and the Agg edge byte.

Everything here works on straight RGBA float arrays in display orientation
(row 0 is the top row), the same arrays the comparator already produces.
"""

import numpy as np

# A pixel counts as ink once it carries at least this much alpha. The threshold
# sits below the first MSAA quarter (A/4 is 32 for a half-alpha stroke) so a
# single covered sample still registers, and above the one-byte noise a
# premultiply round trip can leave behind.
INK_ALPHA = 8


def foreground(alpha):
    """Boolean ink mask from an alpha plane."""
    return alpha >= INK_ALPHA


def _shift(mask, dy, dx):
    out = np.zeros_like(mask)
    h, w = mask.shape
    ys0, ys1 = max(0, dy), min(h, h + dy)
    xs0, xs1 = max(0, dx), min(w, w + dx)
    yd0, yd1 = max(0, -dy), min(h, h - dy)
    xd0, xd1 = max(0, -dx), min(w, w - dx)
    out[ys0:ys1, xs0:xs1] = mask[yd0:yd1, xd0:xd1]
    return out


def dilate(mask, radius=1):
    out = mask.copy()
    for dy in range(-radius, radius + 1):
        for dx in range(-radius, radius + 1):
            if dy == 0 and dx == 0:
                continue
            out |= _shift(mask, dy, dx)
    return out


def erode(mask, radius=1):
    out = mask.copy()
    for dy in range(-radius, radius + 1):
        for dx in range(-radius, radius + 1):
            if dy == 0 and dx == 0:
                continue
            out &= _shift(mask, dy, dx)
    return out


def boundary_band(mask, radius=1):
    """The 1 px ring around a mask: dilated minus eroded."""
    return dilate(mask, radius) & ~erode(mask, radius)


def bbox(mask):
    """(x0, y0, x1, y1) inclusive, or None for an empty mask."""
    ys, xs = np.where(mask)
    if ys.size == 0:
        return None
    return int(xs.min()), int(ys.min()), int(xs.max()), int(ys.max())


def components(mask):
    """4-connected component count and the label image."""
    h, w = mask.shape
    labels = np.zeros((h, w), dtype=np.int32)
    count = 0
    stack = []
    for y in range(h):
        for x in range(w):
            if not mask[y, x] or labels[y, x]:
                continue
            count += 1
            labels[y, x] = count
            stack.append((y, x))
            while stack:
                cy, cx = stack.pop()
                for ny, nx in ((cy - 1, cx), (cy + 1, cx), (cy, cx - 1), (cy, cx + 1)):
                    if 0 <= ny < h and 0 <= nx < w and mask[ny, nx] and not labels[ny, nx]:
                        labels[ny, nx] = count
                        stack.append((ny, nx))
    return count, labels


def largest_component(mask):
    count, labels = components(mask)
    if count == 0:
        return mask.copy()
    sizes = np.bincount(labels.ravel())
    sizes[0] = 0
    return labels == int(np.argmax(sizes))


def runs_along(mask_row):
    """Inclusive (start, end) runs of True in a 1-D mask."""
    out = []
    start = None
    for i, on in enumerate(mask_row):
        if on and start is None:
            start = i
        elif not on and start is not None:
            out.append((start, i - 1))
            start = None
    if start is not None:
        out.append((start, len(mask_row) - 1))
    return out


def row_runs(mask, row):
    return runs_along(mask[row])


def centerline_row(mask):
    """The row with the most ink, used as the scanline of a horizontal stroke."""
    counts = mask.sum(axis=1)
    return int(np.argmax(counts))


def area(mask):
    return int(mask.sum())
