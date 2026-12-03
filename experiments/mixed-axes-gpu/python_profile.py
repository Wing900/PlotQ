"""Standard-API frontend performance workload with guards outside timing."""
import argparse
import json
import time
import sys
import hashlib
from pathlib import Path
import numpy as np
from matplotlib.figure import Figure
from matplotlib_gx.frontend.backend import FigureCanvasGX


def make_figure(kinds):
    figure = Figure(figsize=(6, 4), dpi=100)
    canvas = FigureCanvasGX(figure)
    axes = []
    for index, kind in enumerate(kinds):
        ax = figure.add_subplot(2, 2, index+1, projection='3d' if kind else None)
        if kind:
            x, y = np.meshgrid(np.linspace(-1, 1, 16), np.linspace(-1, 1, 16))
            ax.plot_surface(x, y, .3*(x*x-y*y), color='royalblue', shade=False,
                            linewidth=0, antialiased=True)
            ax.plot([-1, 1], [0, 0], [-.2, .2], color='darkred')
            ax.set(xlim=(-1, 1), ylim=(-1, 1), zlim=(-1, 1), xlabel='X', ylabel='Y', zlabel='Z')
            if index % 2:
                ax.set_proj_type('ortho')
                ax.view_init(elev=40, azim=30)
        else:
            ax.plot(np.linspace(0, 1, 1024), np.sin(np.linspace(0, 6, 1024)))
            ax.set(xlabel='x', ylabel='y', xlim=(0, 1), ylim=(-1, 1))
        axes.append(ax)
    figure.text(.5, .98, 'GX views', ha='center', va='top')
    return figure, canvas, axes


def guards(figure, canvas, axes):
    started = time.perf_counter_ns()
    canvas.draw()
    cold_submit_ns = time.perf_counter_ns()-started
    initial = canvas.buffer_rgba().copy()
    assert initial.shape == (400, 600, 4)
    assert np.any(initial[:, :, :3] != 255)
    before = canvas._gx_receipt
    assert before['submissions'] == 1
    assert before['live_view_count'] == len(axes)
    identity = {ax: record.identity for ax, record in canvas._gx_composition.registry.records.items()}
    canvas.draw()
    assert np.array_equal(canvas.buffer_rgba(), initial)
    for scene in canvas._gx_receipt['scenes3d']:
        assert scene['geometry_upload_bytes'] == 0
        assert scene['camera_upload_bytes'] == 0
        assert scene['index_upload_bytes'] == 0
    three = [ax for ax in axes if ax.name == '3d']
    if three:
        three[0].view_init(elev=35, azim=17)
        canvas.draw()
        for scene in canvas._gx_receipt['scenes3d']:
            assert scene['geometry_upload_bytes'] == 0
            if tuple(scene['view_id']) != identity[three[0]]:
                assert scene['camera_upload_bytes'] == 0
                assert scene['index_upload_bytes'] == 0
        held = three[0]
        held.set_visible(False)
        canvas.draw()
        assert canvas._gx_receipt['live_view_count'] == len(axes)
        held.set_visible(True)
        canvas.draw()
        assert canvas._gx_composition.registry.records[held].identity == identity[held]
        assert all(scene['geometry_upload_bytes'] == 0 for scene in canvas._gx_receipt['scenes3d'])
    # Reorder changes painter order while every view identity stays stable.
    for index, ax in enumerate(axes):
        ax.set_zorder(len(axes)-index)
    canvas.draw()
    assert all(canvas._gx_composition.registry.records[ax].identity == identity[ax] for ax in axes)
    # Native revision rejection must preserve the last accepted color/revision.
    renderer = canvas._configure()
    renderer.begin_frame()
    description, _ = canvas._gx_composition.prepare(figure, renderer, canvas._gx_adapters,
                                                    canvas._gx_session, canvas._gx_renderer)
    description['composition']['revision'] = canvas._gx_receipt['accepted_revision']
    before = canvas.buffer_rgba().copy()
    try:
        canvas._gx_renderer.draw_composition(canvas._gx_session, description)
    except ValueError:
        pass
    else:
        raise AssertionError('stale composition revision accepted')
    assert np.array_equal(canvas.buffer_rgba(), before)
    canvas.draw()
    return cold_submit_ns


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--frames', type=int, default=30)
    parser.add_argument('--rounds', type=int, default=3)
    parser.add_argument('--output', type=Path, default=Path('output/mixed-axes-python'))
    parser.add_argument('--lifecycle-only', action='store_true')
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    import matplotlib
    import matplotlib_gx
    from matplotlib_gx import _native
    runtime = dict(python=sys.version, executable=sys.executable,
                   matplotlib=matplotlib.__version__, numpy=np.__version__,
                   package=matplotlib_gx.__file__, native=_native.__file__,
                   native_sha256=hashlib.sha256(Path(_native.__file__).read_bytes()).hexdigest())
    (args.output/'runtime.json').write_text(json.dumps(runtime, indent=2))
    rows = []
    legacy_scissor()
    lifecycle()
    if args.lifecycle_only:
        return
    for name, kinds in [('2d4', [0]*4), ('3d2', [1]*2), ('2d3d', [0, 1]),
                        ('3d2d3d', [1, 0, 1]), ('3d4', [1]*4)]:
        figure, canvas, axes = make_figure(kinds)
        try:
            cold_submit_ns = guards(figure, canvas, axes)
            from PIL import Image
            Image.fromarray(canvas.buffer_rgba()).save(args.output/f'{name}.png')
            for round_ in range(args.rounds):
                samples = []
                front_samples, native_samples, outside_samples = [], [], []
                for frame in range(args.frames+5):
                    started = time.perf_counter_ns()
                    canvas.draw()
                    elapsed = time.perf_counter_ns()-started
                    if frame >= 5:
                        samples.append(elapsed)
                        front = canvas._gx_receipt['frontend_prepare_ns']
                        native = canvas._gx_receipt['native_draw_ns']
                        front_samples.append(front)
                        native_samples.append(native)
                        outside_samples.append(elapsed-front-native)
                row = dict(case=name, round=round_, samples_ns=samples,
                           frontend_ns=front_samples, native_call_ns=native_samples,
                           outside_ns=outside_samples, max_ns=max(samples),
                           cold_submit_ns=cold_submit_ns, renderer=canvas._gx_renderer.stats(),
                           p50_ns=float(np.quantile(samples, .5)), p95_ns=float(np.quantile(samples, .95)),
                           receipt=canvas._gx_receipt)
                rows.append(row)
                print(json.dumps(row), flush=True)
        finally:
            canvas.close()
    (args.output/'profile.json').write_text(json.dumps(rows, indent=2))


def lifecycle():
    figure, canvas, axes = make_figure([1, 0, 1])
    try:
        canvas.draw()
        registry = canvas._gx_composition.registry
        removed_id = registry.records[axes[0]].identity
        axes[0].remove()
        canvas.draw()
        assert canvas._gx_receipt['live_view_count'] == 2
        assert len(canvas._gx_receipt['scenes3d']) == 1
        replacement = figure.add_subplot(221, projection='3d')
        replacement.plot([0, 1], [0, 1], [0, 1])
        canvas.draw()
        replacement_id = registry.records[replacement].identity
        assert replacement_id[1] == removed_id[1]
        assert replacement_id[2] > removed_id[2]
        assert registry.records[axes[2]].identity[2] == 1
        renderer = canvas._configure()
        renderer.begin_frame()
        description, _ = canvas._gx_composition.prepare(figure, renderer, canvas._gx_adapters,
                                                        canvas._gx_session, canvas._gx_renderer)
        before = canvas.buffer_rgba().copy()
        # The authoritative native tombstone rejects resurrection after slot reuse.
        for entry in description['composition']['live']:
            if tuple(entry['id']) == replacement_id:
                entry['id'] = removed_id
        try:
            canvas._gx_renderer.draw_composition(canvas._gx_session, description)
        except ValueError:
            pass
        else:
            raise AssertionError('retired view generation accepted')
        assert np.array_equal(canvas.buffer_rgba(), before)
        # A failure in the last native scene must preserve the accepted receipt.
        renderer.begin_frame()
        failed, _ = canvas._gx_composition.prepare(figure, renderer, canvas._gx_adapters,
                                                  canvas._gx_session, canvas._gx_renderer)
        scene_items = [item for view in failed['composition']['views'] for item in view['items']
                       if item['kind'] == 'scene3d']
        # Unknown membership now fails atomically during input receipt. Use a
        # complete but unrenderable primitive to keep exercising late GPU rollback.
        scene_items[-1]['scene']['active'].append(2**63)
        scene_items[-1]['scene']['changes'].append(dict(id=2**63, kind='line',
            xyz=np.array([[0., 0., 0.], [1e100, 1., 1.]]), color=[1., 0., 0., 1.],
            width=1., cap='butt', join='miter'))
        accepted = canvas._gx_renderer.composition_identity()['accepted_revision']
        try:
            canvas._gx_renderer.draw_composition(canvas._gx_session, failed)
        except RuntimeError as error:
            assert 'Precision' in str(error)
        else:
            raise AssertionError('unrenderable scene geometry accepted')
        assert canvas._gx_renderer.composition_identity()['accepted_revision'] == accepted
        assert np.array_equal(canvas.buffer_rgba(), before)
        position = axes[1].get_position().frozen()
        held = axes[2]
        held_id = registry.records[held].identity
        surface = held.collections[0]
        held.set_visible(False)
        canvas.draw()
        surface.set_verts([[[-1, -1, .8], [1, -1, .8], [1, 1, .8], [-1, 1, .8]]])
        canvas.draw()
        assert surface.stale, 'hidden geometry update was acknowledged without preparation'
        held.set_visible(True)
        canvas.draw()
        held_receipt = next(row for row in canvas._gx_receipt['scenes3d'] if tuple(row['view_id']) == held_id)
        assert held_receipt['geometry_upload_bytes'] > 0, 'hidden geometry update was lost'
        held_position = held.get_position().frozen()
        held.set_visible(False)
        canvas.draw()
        hidden_image = canvas.buffer_rgba().copy()
        held.set_visible(True)
        held.set_position([2, 2, .3, .3])
        canvas.draw()
        assert np.array_equal(canvas.buffer_rgba(), hidden_image), 'offscreen view leaked clamped labels'
        held.set_position(held_position)
        canvas.draw()
        axes[1].set_position([.5, .5, 0, 0])
        replacement.set_position([.5, .5, 0, 0])
        canvas.draw()
        assert canvas._gx_receipt['live_view_count'] == 3
        axes[1].set_position(position)
        replacement.set_position(position)
        canvas.draw()
        # Shared 2D axes, hidden/animated membership, and target/DPI changes.
        shared = figure.add_axes([.15, .05, .3, .15], sharex=axes[1])
        shared.plot([0, 1], [0, 1])
        axes[1].set_xlim(.1, .9)
        canvas.draw()
        assert tuple(shared.get_xlim()) == tuple(axes[1].get_xlim())
        shared.set_animated(True)
        canvas.draw()
        assert canvas._gx_receipt['live_view_count'] == 4
        assert canvas._gx_receipt['active_view_count'] == 3
        shared.set_animated(False)
        canvas.draw()
        old_target = canvas._gx_renderer.composition_identity()['target_generation']
        figure.set_dpi(150)
        canvas.draw()
        assert canvas.buffer_rgba().shape == (600, 900, 4)
        assert canvas._gx_renderer.composition_identity()['target_generation'] > old_target
        replacement.remove()
        canvas.draw()
        two = figure.add_subplot(221)
        two.plot([0, 1], [1, 0])
        canvas.draw()
        assert registry.records[two].identity[1] == replacement_id[1]
        assert registry.records[two].identity[2] > replacement_id[2]
        assert registry.records[two].kind == 'cartesian2d'
        for ax in list(figure.axes):
            ax.remove()
        canvas.draw()
        assert canvas._gx_receipt['live_view_count'] == 0
        assert not canvas._gx_receipt['scenes3d']
        print(json.dumps(dict(lifecycle='passed', final_revision=canvas._gx_receipt['accepted_revision'])), flush=True)
    finally:
        canvas.close()


def legacy_scissor():
    """Old native single-scene ABI retains its explicit Axes clip."""
    import hashlib
    from matplotlib import font_manager
    from matplotlib_gx import _native
    lines = _native.LineSession()
    renderer = _native.FigureRenderer(lines)
    try:
        font = font_manager.findfont(font_manager.FontProperties(family='DejaVu Sans'))
        renderer.configure_target(128, 128, 100, [255]*4, font,
                                  hashlib.sha256(Path(font).read_bytes()).hexdigest())
        description = dict(camera=dict(limits=[[-2, 2]]*3, box_aspect=[1]*3, zoom=1,
            elev=90, azim=-90, distance=10, projection='ortho'), bounds=[[-.125, .125]]*2,
            clip=[64, 0, 64, 128], active=[1], labels=[], changes=[dict(id=1, kind='mesh',
            xyz=np.array([[-1, -1, 0], [1, -1, 0], [1, 1, 0], [-1, 1, 0]], dtype=np.float64),
            indices=np.array([0, 1, 2, 0, 2, 3], dtype=np.uint32), color=[1, 0, 0, 1])])
        assert renderer.draw_scene3d(description)['submitted']
        image = renderer.readback_rgba()
        assert tuple(image[64, 60]) == (255, 255, 255, 255)
        assert tuple(image[64, 68]) == (255, 0, 0, 255)
        description.update(changes=[], clip=[0, 0, 64, 128])
        assert renderer.draw_scene3d(description)['geometry_upload_bytes'] == 0
        image = renderer.readback_rgba()
        assert tuple(image[64, 68]) == (255, 255, 255, 255)
        assert tuple(image[64, 60]) == (255, 0, 0, 255)
        print(json.dumps(dict(legacy_scissor='passed')), flush=True)
    finally:
        renderer.close()
        lines.close()


if __name__ == '__main__':
    main()
