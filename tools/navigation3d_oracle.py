"""Freeze standard Matplotlib 3.11.2 navigation outputs in an isolated process."""
from pathlib import Path
import hashlib
import inspect
import json
from types import SimpleNamespace
import warnings
import matplotlib as mpl
from matplotlib.figure import Figure
from mpl_toolkits.mplot3d import Axes3D
import numpy as np


ROOT = Path(__file__).resolve().parents[1]


def array(value):
    return np.asarray(value).tolist()


def limits(ax):
    return [list(getattr(ax, f'get_{axis}lim')()) for axis in 'xyz']


def make(scales=False):
    fig = Figure(figsize=(6, 4), dpi=100)
    ax = fig.add_subplot(projection='3d')
    if scales:
        ax.set_xscale('log', base=10)
        ax.set_zscale('log', base=2)
        ax.set(xlim=(100., .1), ylim=(-3., 4.), zlim=(.5, 16.))
    else:
        ax.set(xlim=(3., -2.), ylim=(-3., 4.), zlim=(-1., 7.))
    ax.set_box_aspect((1., 2., 3.), zoom=1.2)
    ax.view_init(elev=35, azim=-47, roll=13)
    ax.apply_aspect()
    ax.M = ax.get_proj()
    ax.invM = np.linalg.inv(ax.M)
    return fig, ax


def rust(value):
    if isinstance(value, np.ndarray):
        value = value.tolist()
    if isinstance(value, bool):
        return str(value).lower()
    if isinstance(value, (list, tuple)):
        return '[' + ', '.join(rust(v) for v in value) + ']'
    if value is None:
        return 'None'
    return repr(float(value))


def main():
    assert mpl.__version__ == '3.11.2', mpl.__version__
    rows = dict(rotation=[], pan=[], zoom=[], shared=None)
    code = ['// Generated only by tools/navigation3d_oracle.py; official Matplotlib 3.11.2.']
    styles = ['azel', 'trackball', 'sphere', 'arcball']
    code.append('const ORBITS: &[OrbitCase] = &[')
    for style_index, style in enumerate(styles):
        for angles in ([30., -60., 0.], [88., 179., 15.], [-125., 270., -40.]):
            for previous, current in [([0., 0.], [.01, .02]), ([.03, -.02], [-.04, .06]),
                                      ([.3, 0.], [-.3, 0.]), ([.05, .01], [.05, .01])]:
                for size, border in ((.667, .2), (1., 0.)):
                    for control in (False, True):
                        fig, ax = make()
                        ax.view_init(*angles)
                        ax._dist = 7.5
                        ax._sx, ax._sy = previous
                        ax.button_pressed = 1
                        calls = []
                        fig.canvas.draw_idle = lambda: calls.append('draw_idle')
                        event = SimpleNamespace(inaxes=ax, xdata=current[0], ydata=current[1],
                                                key='control' if control else None)
                        with mpl.rc_context({'axes3d.mouserotationstyle': style,
                                             'axes3d.trackballsize': size,
                                             'axes3d.trackballborder': border}), warnings.catch_warnings(record=True) as ws:
                            warnings.simplefilter('always')
                            ax._on_move(event)
                        result = [float(ax.elev), float(ax.azim), float(ax.roll)]
                        changed = previous != current
                        record = dict(style=style, angles=angles, previous=previous, current=current,
                                      pseudo=[ax._pseudo_w, ax._pseudo_h], size=size, border=border,
                                      control=control, result=result, ambiguous=bool(ws),
                                      distance=float(ax._dist), callbacks=calls)
                        rows['rotation'].append(record)
                        code.append('OrbitCase { style: %d, angles:%s, previous:%s, current:%s, pseudo:%s, size:%s, border:%s, control:%s, expected:%s, changed:%s, ambiguous:%s },' % (
                            style_index, rust(angles), rust(previous), rust(current), rust(record['pseudo']),
                            rust(size), rust(border), rust(control), rust(result), rust(changed), rust(bool(ws))))
    code.append('];\nconst PANS: &[PanCase] = &[')
    for log_scales in (False, True):
        for key_index, key in enumerate((None, 'x', 'y')):
            for delta_pixels in ([15.25, -9.5], [-80., 42.], [0., 0.]):
                fig, ax = make(log_scales)
                before = limits(ax)
                origin = [310.25, 190.75]
                current = np.add(origin, delta_pixels)
                projected = ax.transData.inverted().transform([origin, current])
                delta = projected[1] - projected[0]
                basis = array([ax._view_u, ax._view_v, ax._view_w])
                aspect = array(ax._box_aspect)
                ax.start_pan(*origin, 2)
                ax.drag_pan(2, key, *current)
                expected = limits(ax)
                rows['pan'].append(dict(log_scales=log_scales, key=key, limits=before, delta=array(delta),
                                        basis=basis, aspect=aspect, distance=ax._dist, result=expected))
                code.append('PanCase { logarithmic:%s, constraint:%d, limits:%s, delta:%s, basis:%s, aspect:%s, distance:%s, expected:%s },' % (
                    rust(log_scales), key_index, rust(before), rust(delta), rust(basis), rust(aspect), rust(ax._dist), rust(expected)))
    code.append('];\nconst ZOOMS: &[ZoomCase] = &[')
    for log_scales in (False, True):
        for aspect_name, mask in [('auto', [False]*3), ('equalxy', [True, True, False]), ('equal', [True]*3)]:
            for factors in ([.75]*3, [1.25]*3, [.5, 1.2, 1.6], [1., 1.+1e-7, 1.-1e-7]):
                fig, ax = make(log_scales)
                ax.set_aspect(aspect_name, adjustable='box')
                before = limits(ax)
                basis = array([ax._view_u, ax._view_v, ax._view_w])
                ax._zoom_data_limits(*factors)
                expected = limits(ax)
                rows['zoom'].append(dict(log_scales=log_scales, limits=before, basis=basis,
                                         factors=factors, equal_axes=mask, result=expected))
                code.append('ZoomCase { logarithmic:%s, limits:%s, basis:%s, factors:%s, equal_axes:%s, expected:%s },' % (
                    rust(log_scales), rust(before), rust(basis), rust(factors), rust(mask), rust(expected)))
    code.append('];')
    # Shared setter callbacks can observe intermediate XYZ and sibling state.
    first_fig, first = make()
    second = first_fig.add_subplot(122, projection='3d', sharex=first, sharez=first)
    other_fig, third = make()
    third.sharex(first)
    axes = [first, second, third]
    groups = [[axes.index(a) for a in first._axis_map[axis]._get_shared_axes()] for axis in 'xyz']
    events = []
    for i, ax in enumerate(axes):
        for coordinate in 'xyz':
            ax.callbacks.connect(coordinate+'lim_changed', lambda _, i=i, coordinate=coordinate:
                                 events.append(dict(kind='notify', view=i, axis='xyz'.index(coordinate), limits=[limits(a) for a in axes])))
    other_fig.canvas.draw_idle = lambda: events.append(dict(kind='draw_idle', view=2))
    before = [limits(a) for a in axes]
    first._scale_axis_limits(.5, .75, 1.25)
    rows['shared'] = dict(groups=groups, before=before, after=[limits(a) for a in axes], events=events)
    code.append('const SHARED_GROUPS: [&[usize];3] = [%s];' % ','.join('&['+','.join(str(i) for i in group)+']' for group in groups))
    code.append('const SHARED_BEFORE: [[[f64;2];3];3] = %s;' % rust(before))
    code.append('const SHARED_AFTER: [[[f64;2];3];3] = %s;' % rust([limits(a) for a in axes]))
    code.append('const SHARED_EVENTS: &[SharedEvent] = &[')
    for event in events:
        if event['kind'] == 'notify':
            code.append('SharedEvent::Notify(%d,%d,%s),' % (event['view'], event['axis'], rust(event['limits'])))
        else:
            code.append('SharedEvent::DrawIdle(%d),' % event['view'])
    code.append('];')
    first, second, third = axes
    second.shareview(first)
    first._dist, second._dist, third._dist = 7.5, 12., 6.
    initial_angles = [[float(a.elev), float(a.azim), float(a.roll)] for a in axes]
    first._sx, first._sy = 0., 0.
    first.button_pressed = 1
    first_fig.canvas.draw_idle = lambda: None
    first._on_move(SimpleNamespace(inaxes=first, xdata=.01, ydata=.02, key=None))
    expected_angles = [[float(a.elev), float(a.azim), float(a.roll)] for a in axes]
    distances = [float(a._dist) for a in axes]
    rows['shared_view'] = dict(before=initial_angles, angles=expected_angles, distances=distances)
    code.append('const SHARED_VIEW_BEFORE: [[f64;3];3] = %s;' % rust(initial_angles))
    code.append('const SHARED_VIEW_ANGLES: [[f64;3];3] = %s;' % rust(expected_angles))
    code.append('const SHARED_VIEW_DISTANCES: [f64;3] = %s;' % rust(distances))
    source = Path(inspect.getfile(Axes3D))
    rows['reference'] = dict(matplotlib=mpl.__version__, numpy=np.__version__,
                             axes3d_sha256=hashlib.sha256(source.read_bytes()).hexdigest(),
                             defaults={key: mpl.rcParams['axes3d.'+key] for key in
                                       ('mouserotationstyle','trackballsize','trackballborder','snap_rotation')})
    (ROOT/'tests/fixtures/navigation3d.json').write_text(json.dumps(rows, indent=2), encoding='utf-8', newline='\n')
    (ROOT/'src-core/gx-engine/src/interaction/navigation3d/reference_cases.rs').write_text('\n'.join(code)+'\n', encoding='utf-8', newline='\n')
    print({key: len(value) for key, value in rows.items() if isinstance(value, list)})


if __name__ == '__main__':
    main()
