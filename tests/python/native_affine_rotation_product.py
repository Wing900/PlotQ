"""Cold/update/stable GX pixels and the standard affine source entrypoint."""
import argparse
from pathlib import Path
from unittest.mock import patch
import numpy as np
import matplotlib
matplotlib.use('module://matplotlib_gx.frontend.backend', force=True)
from matplotlib import pyplot as plt
from matplotlib.patches import Rectangle
from matplotlib.transforms import Affine2D
from matplotlib_gx import _native


def exercise(directory, check):
    if check:
        with patch('math.sin', side_effect=AssertionError('Python sine forbidden')), \
             patch('math.cos', side_effect=AssertionError('Python cosine forbidden')):
            assert Affine2D().rotate(.37).get_matrix().shape == (3, 3)
    directory.mkdir(parents=True, exist_ok=True)
    calls = []
    original = getattr(_native, 'affine_rotate_matrix', None)
    def track(*args):
        calls.append(1)
        return original(*args)
    from contextlib import nullcontext
    with patch.object(_native, 'affine_rotate_matrix', track) if check else nullcontext():
        fig, ax = plt.subplots(figsize=(3.6, 2.4), dpi=100)
        try:
            line, = ax.plot([0., .4, 1.], [.1, .9, .3], marker='^', markersize=11)
            rectangle = Rectangle((.1, .2), .35, .2, alpha=.8)
            ax.add_patch(rectangle)
            label = ax.text(.5, .5, 'Rotate ffi', rotation=33)
            ax.set(xlim=(-.3, 1.3), ylim=(-.3, 1.3))
            for frame in range(4):
                if frame == 1:
                    label.set_rotation(-27)
                    line.set_marker('_')
                elif frame == 2:
                    rectangle.set_facecolor('orange')
                    ax.set_xlim(-.5, 1.6)
                fig.canvas.draw()
                pixels = np.asarray(fig.canvas.buffer_rgba()).copy()
                target = directory/f'{frame}.npy'
                if check:
                    np.testing.assert_array_equal(pixels, np.load(target))
                else:
                    np.save(target, pixels)
            if check:
                assert calls, 'standard product did not enter the native rotate bridge'
        finally:
            plt.close(fig)
    print(dict(frames=4, pixels=4*360*240, native_rotation_calls=len(calls)))


if __name__ == '__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('directory',type=Path)
    parser.add_argument('--check',action='store_true')
    args=parser.parse_args()
    exercise(args.directory,args.check)
