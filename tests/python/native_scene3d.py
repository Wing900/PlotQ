"""Camera/decoration cutover guards and same-renderer pixel comparison."""
import argparse
from contextlib import ExitStack
from pathlib import Path
from unittest.mock import patch
import numpy as np
from matplotlib.figure import Figure
from mpl_toolkits.mplot3d import Axes3D, proj3d
from matplotlib_gx.frontend.backend import FigureCanvasGX


def scenarios():
    for projection in ('persp', 'ortho'):
        for dpi in (100, 144):
            for position in ([.1, .1, .8, .8], [-.2, .15, .8, .8]):
                yield projection, dpi, position


def run(directory, capture=False, guard=False):
    directory.mkdir(parents=True, exist_ok=True)
    pixels = 0
    for index, (projection, dpi, position) in enumerate(scenarios()):
        figure = Figure(figsize=(6, 4), dpi=dpi)
        canvas = FigureCanvasGX(figure)
        ax = figure.add_axes(position, projection='3d')
        line, = ax.plot([-2., 2.], [1., 0.], [0., 1.], color='darkred')
        ax.set(xlim=(2., -2.), ylim=(-1., 3.), zlim=(-2., 2.),
               xlabel='X label', ylabel='Y label', zlabel='Z label')
        ax.set_proj_type(projection)
        ax.set_box_aspect((1., 2., 3.), zoom=1.17)
        try:
            for frame in range(4):
                ax.view_init(elev=15 + frame * 27, azim=-60 + frame * 21)
                if frame == 1:
                    ax.set_xlabel('Long X label')
                    line.set_data_3d([-2., 2.], [0., 2.], [0., 1.5])
                if frame == 2:
                    ax.zaxis.label.set_visible(False)
                    ax.set_xlim(-3., 2.)
                if frame == 3:
                    figure.set_size_inches(7, 4.5)
                    ax.set_axis_off()
                expected_matrix = ax.get_proj().copy()
                expected_inverse = np.linalg.inv(expected_matrix)
                basis = np.array([ax._view_u, ax._view_v, ax._view_w])
                with ExitStack() as stack:
                    if guard:
                        def forbidden(*args, **kwargs):
                            raise AssertionError('legacy 3D projection/inversion called')
                        stack.enter_context(patch.object(Axes3D, 'get_proj', forbidden))
                        stack.enter_context(patch.object(proj3d, 'proj_transform', forbidden))
                        stack.enter_context(patch.object(np.linalg, 'inv', forbidden))
                    canvas.draw()
                np.testing.assert_allclose(ax.M, expected_matrix, rtol=2e-13, atol=2e-13)
                np.testing.assert_allclose(ax.invM, expected_inverse, rtol=2e-13, atol=2e-13)
                np.testing.assert_allclose([ax._view_u, ax._view_v, ax._view_w], basis, rtol=2e-13, atol=2e-13)
                image = canvas.buffer_rgba().copy()
                target = directory / f'{index}-{frame}.npy'
                if capture:
                    np.save(target, image)
                else:
                    reference = np.load(target)
                    np.testing.assert_array_equal(image, reference)
                    pixels += image.shape[0] * image.shape[1]
        finally:
            canvas.close()
    return pixels


def failure_preserves_queries():
    figure = Figure(figsize=(6, 4), dpi=100)
    canvas = FigureCanvasGX(figure)
    first = figure.add_subplot(121, projection='3d')
    last = figure.add_subplot(122, projection='3d')
    for ax in (first, last):
        ax.plot([0., 1.], [0., 1.], [0., 1.])
        ax.set(xlim=(0., 1.), ylim=(0., 1.), zlim=(0., 1.), xlabel='X')
    try:
        canvas.draw()
        matrices = [ax.M.copy() for ax in (first, last)]
        inverse = [ax.invM.copy() for ax in (first, last)]
        old_pixels = canvas.buffer_rgba().copy()
        first.view_init(elev=50, azim=25)
        old_distance = last._dist
        last._dist = 0
        try:
            canvas.draw()
        except ValueError:
            pass
        else:
            raise AssertionError('invalid last camera accepted')
        for index, ax in enumerate((first, last)):
            np.testing.assert_array_equal(ax.M, matrices[index])
            np.testing.assert_array_equal(ax.invM, inverse[index])
        np.testing.assert_array_equal(canvas.buffer_rgba(), old_pixels)
        last._dist = old_distance
        canvas.draw()
        assert not np.array_equal(first.M, matrices[0])
    finally:
        canvas.close()


def off_target_label_validation():
    from matplotlib_gx.frontend.errors import UnsupportedProfileError
    figure = Figure(figsize=(6, 4), dpi=100)
    canvas = FigureCanvasGX(figure)
    ax = figure.add_axes([2., .1, .8, .8], projection='3d')
    ax.plot([0., 1.], [0., 1.], [0., 1.])
    ax.set(xlim=(0., 1.), ylim=(0., 1.), zlim=(0., 1.), xlabel='$x$', ylabel='Y')
    ax.yaxis.label.set_fontfamily('DejaVu Serif')
    try:
        canvas.draw()  # Undemanded labels preserve the previous support contract.
        matrix, inverse = ax.M.copy(), ax.invM.copy()
        pixels = canvas.buffer_rgba().copy()
        ax.set_position([.1, .1, .8, .8])
        ax.view_init(elev=45, azim=25)
        for plain_x in (False, True):
            if plain_x:
                ax.set_xlabel('X')  # Now the unsupported Y font is the refusal.
            try:
                canvas.draw()
            except UnsupportedProfileError:
                pass
            else:
                raise AssertionError('visible unsupported axis label accepted')
            np.testing.assert_array_equal(ax.M, matrix)
            np.testing.assert_array_equal(ax.invM, inverse)
            np.testing.assert_array_equal(canvas.buffer_rgba(), pixels)
        ax.yaxis.label.set_fontfamily('DejaVu Sans')
        canvas.draw()
        assert not np.array_equal(ax.M, matrix)
    finally:
        canvas.close()


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('directory', type=Path)
    parser.add_argument('--capture', action='store_true')
    parser.add_argument('--guard', action='store_true')
    args = parser.parse_args()
    pixels = run(args.directory, args.capture, args.guard)
    if not args.capture:
        failure_preserves_queries()
        off_target_label_validation()
    print(dict(cases=32, compared_pixels=pixels, captured=args.capture, guarded=args.guard))
