"""Inventory exact upstream source boundaries for the planned facade build.

Run with the independent official Matplotlib environment. This tool only reads
source and writes hashes/symbol locations; it never patches or vendors a package.
"""
import argparse
import ast
import hashlib
import importlib.metadata
import json
from pathlib import Path
from matplotlib_facade_build import resolve_symbol


TARGETS = {
    'matplotlib/transforms.py': {'Affine2DBase': ['transform_affine'], 'Affine2D': ['rotate']},
    'matplotlib/ticker.py': {'LinearLocator': ['tick_values'], 'MaxNLocator': ['tick_values', '_raw_ticks'], 'ScalarFormatter': ['_compute_offset', '_set_order_of_magnitude', '_set_format'], 'LogitFormatter': ['set_locs']},
    'matplotlib/category.py': {'StrCategoryFormatter': ['format_ticks']},
    'matplotlib/quiver.py': {'Quiver': ['draw']},
    'mpl_toolkits/mplot3d/axes3d.py': {
        'Axes3D': ['__init__', 'apply_aspect', 'get_proj', 'set_box_aspect', 'view_init', '_on_move',
                   'drag_pan', '_calc_coord', '_get_camera_loc', '_set_view_from_bbox',
                   '_zoom_data_limits', '_scale_axis_limits', '_set_lims_from_transformed',
                   '_autoscale_axis', '_set_lim3d'],
    },
    'matplotlib/backend_bases.py': {
        'LocationEvent': ['__init__', '_set_inaxes'],
        'FigureCanvasBase': ['inaxes'],
    },
    'matplotlib/figure.py': {'FigureBase': ['__init__']},
    'matplotlib/axis.py': {
        'Axis': ['_set_lim', '_get_ticklabel_bboxes', '_update_ticks'],
        'XAxis': ['_update_label_position', '_update_offset_text_position'],
        'YAxis': ['_update_label_position', '_update_offset_text_position'],
    },
    'matplotlib/axes/_base.py': {'_AxesBase': ['_update_title_position', 'apply_aspect', '_unstale_viewLim', 'autoscale_view']},
    'matplotlib/spines.py': {'Spine': ['get_window_extent']},
    'matplotlib/text.py': {'Text': ['_get_layout', '_get_wrapped_text',
        '_get_wrap_line_width', '_get_dist_to_box', '_get_rendered_text_width']},
    'matplotlib/colors.py': {
        'Colormap': ['__call__', '_get_rgba_and_mask', '_update_lut_extremes'],
        'ListedColormap': ['_init'],
        'MultivarColormap': ['__call__'],
        'BivarColormap': ['__call__', '_clip'],
        'BivarColormapFromImage': ['__init__'],
        'SegmentedBivarColormap': ['_init'],
        'LinearSegmentedColormap': ['_init', 'set_gamma'],
        'Normalize': ['__call__', 'autoscale', 'autoscale_None', 'inverse'],
        'TwoSlopeNorm': ['__call__', 'autoscale_None', 'inverse'],
        'CenteredNorm': ['autoscale', 'autoscale_None'],
        'PowerNorm': ['__call__', 'inverse'],
        'BoundaryNorm': ['__call__'],
        'NoNorm': ['__call__', 'inverse'],
        '_make_norm_from_scale.ScaleNorm': ['__call__', 'autoscale_None', 'inverse'],
    },
    'matplotlib/colorizer.py': {
        'Colorizer': ['to_rgba', '_pass_image_data', 'autoscale', 'autoscale_None'],
        '_ColorizerInterface': ['to_rgba'],
    },
}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    distribution = importlib.metadata.distribution('matplotlib')
    if distribution.version != '3.11.2':
        raise SystemExit(f'expected unchanged Matplotlib 3.11.2, found {distribution.version}')
    files = []
    for relative, classes in TARGETS.items():
        path = Path(distribution.locate_file(relative))
        data = path.read_bytes()
        source = data.decode('utf-8')
        lines = source.splitlines(keepends=True)
        tree = ast.parse(source)
        found = {}
        for class_name in classes:
            cls = resolve_symbol(tree, class_name)
            for node in cls.body:
                if isinstance(node, ast.FunctionDef) and node.name in classes[class_name]:
                    start = min([node.lineno, *[d.lineno for d in node.decorator_list]])
                    segment = ''.join(lines[start-1:node.end_lineno]).encode('utf-8')
                    found[f'{class_name}.{node.name}'] = dict(
                        line=start, end_line=node.end_lineno,
                        source_sha256=hashlib.sha256(segment).hexdigest())
        expected = {f'{cls}.{method}' for cls, methods in classes.items() for method in methods}
        if set(found) != expected:
            raise SystemExit(f'missing symbols in {relative}: {expected-set(found)}')
        files.append(dict(path=relative, sha256=hashlib.sha256(data).hexdigest(), symbols=found))
    manifest = dict(schema_version=1, status='inventory only; no rewrite applied',
                    upstream_distribution='matplotlib', upstream_version=distribution.version,
                    provider_abi=1, files=files)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(manifest, indent=2), encoding='utf-8', newline='\n')
    print(f'{len(files)} files; {sum(len(f["symbols"]) for f in files)} source boundaries frozen')


if __name__ == '__main__':
    main()
