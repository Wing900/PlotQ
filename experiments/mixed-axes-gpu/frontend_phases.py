"""Opt-in CPU attribution; exclusive scopes sum to the observed draw time.

Instrumentation lives only in this performance executable. Timed native calls
include bridge and driver work, and must not be interpreted as GPU durations.
"""
import argparse
from collections import defaultdict
from contextlib import ExitStack
from functools import wraps
import json
from pathlib import Path
import time
from unittest.mock import patch

from python_profile import make_figure


class Scopes:
    def __init__(self):
        self.stack = []
        self.elapsed = defaultdict(int)
        self.calls = defaultdict(int)

    def wrap(self, name, function):
        @wraps(function)
        def measured(*args, **kwargs):
            frame = [time.perf_counter_ns(), 0]
            self.stack.append(frame)
            try:
                return function(*args, **kwargs)
            finally:
                elapsed = time.perf_counter_ns() - frame[0]
                self.stack.pop()
                self.elapsed[name] += elapsed - frame[1]
                self.calls[name] += 1
                if self.stack:
                    self.stack[-1][1] += elapsed
        return measured


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--frames', type=int, default=30)
    args = parser.parse_args()
    if args.frames < 1:
        parser.error('--frames must be positive')
    from matplotlib.axes import Axes
    from matplotlib.figure import Figure
    from matplotlib.text import Text
    from matplotlib_gx.frontend import semantics, composition
    from matplotlib_gx.frontend.scene3d.scene import Scene

    scopes = Scopes()
    hooks = [
        (composition.Composition, 'validate', 'validation'),
        (Figure, '_get_draw_artists', 'figure_layout'),
        (semantics, 'prepare_axis', 'axis_layout'),
        (Axes, '_update_title_position', 'title_layout'),
        (semantics, '_axis', 'axis_descriptors'),
        (semantics, '_text', 'text_descriptors'),
        (Text, '_get_layout', 'text_layout'),
        (semantics, 'describe_axes', 'axes_adapters'),
        (composition, 'describe_axes', 'axes_adapters'),
        (Scene, 'prepare_axes', 'scene3d_prepare'),
        (composition.Composition, 'prepare', 'composition'),
        (composition.Composition, 'commit', 'commit'),
    ]
    rows = []
    # Warm up before instrumenting, to exclude pipeline and glyph creation.
    for name, kinds in [('2d4', [0]*4), ('2d3d', [0, 1]),
                        ('3d2d3d', [1, 0, 1]), ('3d4', [1]*4)]:
        figure, canvas, _ = make_figure(kinds)
        try:
            for _ in range(8):
                canvas.draw()
            with ExitStack() as patches:
                for owner, attribute, label in hooks:
                    patches.enter_context(patch.object(
                        owner, attribute, scopes.wrap(label, getattr(owner, attribute))))
                draw = scopes.wrap('draw_other_including_native', canvas.draw)
                for frame in range(args.frames):
                    scopes.elapsed.clear()
                    scopes.calls.clear()
                    started = time.perf_counter_ns()
                    draw()
                    total = time.perf_counter_ns()-started
                    exclusive = dict(scopes.elapsed)
                    assert not scopes.stack
                    assert 0 <= total-sum(exclusive.values()) < total
                    row = dict(case=name, frame=frame, total_ns=total,
                               exclusive_ns=exclusive, calls=dict(scopes.calls),
                               unscoped_ns=total-sum(exclusive.values()),
                               frontend_ns=canvas._gx_receipt['frontend_prepare_ns'],
                               native_call_ns=canvas._gx_receipt['native_draw_ns'])
                    rows.append(row)
                    print(json.dumps(row), flush=True)
        finally:
            canvas.close()
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(rows, indent=2), encoding='utf-8')


if __name__ == '__main__':
    main()
