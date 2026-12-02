"""Compare the built CPU bridge/provider against independent official methods."""
import argparse
import hashlib
import itertools
import json
from pathlib import Path
import sys


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--site', type=Path, required=True)
    parser.add_argument('--report', type=Path, required=True)
    args = parser.parse_args()
    sys.path.insert(0, str(args.site.resolve()))
    import numpy as np
    import matplotlib as mpl
    from matplotlib.figure import Figure
    from matplotlib.backends.backend_agg import FigureCanvasAgg
    from matplotlib_gx import _native
    from matplotlib_gx import facade_axis_layout as facade
    assert mpl.__version__ == '3.11.2'
    session = _native.NativeFigureSession()
    cases = json.loads(Path('tests/fixtures/axis-furniture-oracle/cases.json').read_text(encoding='utf-8'))
    for row in cases['furniture']:
        result = session.query_axis_layout(dict(operation='furniture', side=row['side'],
            automatic_label=row['automatic'], label_position=[.37,.42], offset_position=[.91,.13],
            axes=row['axes'], label_spine=row['spine'], outline=row['outline'],
            primary=row['primary'], secondary=row['secondary'], aligned_primary=row['aligned_primary'],
            aligned_secondary=row['aligned_secondary'], offset_at_top=row['side'] in ('top','right'),
            label_pad_pt=row['pad'], offset_pad_pt=row['offset_pad'], dpi=row['dpi']))
        np.testing.assert_allclose(result['label_position'],row['label'],rtol=0,atol=1e-12)
        np.testing.assert_allclose(result['offset_position'],row['offset'],rtol=0,atol=1e-12)
    for row in cases['spines']:
        ticks=[]
        if row['present'] & 1: ticks.append((row['size'],row['direction'],row['first'],row['second']))
        if row['present'] & 2: ticks.append((row['size']*.6,'inout',row['first'],row['second']))
        result=session.query_axis_layout(dict(operation='spine',base=row['base'],side=row['side'],
            dpi=row['dpi'],axis_visible=row['visible'],ticks=ticks))
        np.testing.assert_allclose(result['bounds'],row['result'],rtol=0,atol=1e-12)
    title_cases=json.loads(Path('tests/fixtures/axis-title-oracle/cases.json').read_text(encoding='utf-8'))
    for row in title_cases:
        positions=[list(position) for position in row['positions']]
        if row['automatic'] and row['mask']:
            top=session.query_axis_layout(dict(operation='title_top',tops=row['tops']))['top']
            for i,box in enumerate(row['boxes']):
                positions[i][1]=1.
                if row['mask'] & (1 << i):
                    for offset in row['offsets']:
                        top=session.query_axis_layout(dict(operation='title_collision',top=top,
                            title=box,offset=offset))['top']
                if top<0: break
                y=session.query_axis_layout(dict(operation='title_raise',top=top,bottom=box[1],
                    inverse_axes_y=row['inverse'],correction=False))['position']
                if y is not None:
                    bottom=box[1]+row['dy']*(y-1.)
                    corrected=session.query_axis_layout(dict(operation='title_raise',top=top,bottom=bottom,
                        inverse_axes_y=row['inverse'],correction=True))['position']
                    positions[i][1]=y if corrected is None else corrected
            else:
                positions=session.query_axis_layout(dict(operation='align_titles',positions=positions))['positions']
        np.testing.assert_allclose(positions,row['result'],rtol=0,atol=1e-12)
    count=0
    for dpi,side,direction,rotation,scale in itertools.product(
            (72,123.4),('primary','secondary'),('in','out','inout'),(0,45,90),('linear','log')):
        figure=Figure(figsize=(5,4),dpi=dpi)
        canvas=FigureCanvasAgg(figure)
        axes=figure.subplots()
        axes.plot([1,2,4],[1e6,2e6,4e6])
        axes.set_xscale(scale)
        axes.set_xlabel('horizontal')
        axes.set_ylabel('vertical')
        axes.set_title('center')
        axes.set_title('left',loc='left')
        axes.set_title('right',loc='right')
        axes.tick_params(direction=direction,labelrotation=rotation)
        if side=='secondary':
            axes.xaxis.tick_top();axes.xaxis.set_label_position('top')
            axes.yaxis.tick_right();axes.yaxis.set_label_position('right')
        canvas.draw()
        renderer=canvas.get_renderer()
        for axis in (axes.xaxis,axes.yaxis):
            original=axis.label.get_position()
            facade.update_label_position(axis,renderer)
            np.testing.assert_allclose(axis.label.get_position(),original,rtol=0,atol=1e-10)
            boxes=axis._get_ticklabel_bboxes(axis._update_ticks(),renderer)
            original=axis.offsetText.get_position()
            facade.update_offset_position(axis,*boxes)
            np.testing.assert_allclose(axis.offsetText.get_position(),original,rtol=0,atol=1e-10)
        for spine in axes.spines.values():
            np.testing.assert_allclose(facade.spine_window_extent(spine,renderer).extents,
                spine.get_window_extent(renderer).extents,rtol=0,atol=1e-10)
        titles=(axes.title,axes._left_title,axes._right_title)
        expected=[title.get_position() for title in titles]
        facade.update_title_position(axes,renderer)
        np.testing.assert_allclose([title.get_position() for title in titles],expected,rtol=0,atol=1e-10)
        count+=1
    report=dict(matplotlib=mpl.__version__, native_sha256=hashlib.sha256(Path(_native.__file__).read_bytes()).hexdigest(),
        provider_sha256=hashlib.sha256(Path(facade.__file__).read_bytes()).hexdigest(),
        provider_source='explicit current source overlay on built CPU wheel',
        furniture=len(cases['furniture']),spines=len(cases['spines']),titles=len(title_cases),actual_artist_scenarios=count,
        status='CPU bridge and direct provider parity; static wheel draw cutover not validated')
    args.report.write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8',newline='\n')
    print(json.dumps(report,indent=2))


if __name__=='__main__':
    main()
