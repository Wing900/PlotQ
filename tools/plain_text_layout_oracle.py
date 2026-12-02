"""Freeze Text._get_layout box arithmetic independently from any GX shaper."""
from pathlib import Path
import hashlib
import itertools
import json
import matplotlib as mpl
from matplotlib.backend_bases import RendererBase
from matplotlib.figure import Figure
from matplotlib.text import Text
import matplotlib.text as text_module


METRICS = {'Wide': (37.25, 10.5, 1.75), 'g': (8.5, 12.25, 3.5),
           'x': (6.125, 7.75, 0.0), '': (0., 0., 0.)}


class ExplicitMetrics(RendererBase):
    """Only supplies declared numeric inputs to official Text layout."""
    def __init__(self, font):
        super().__init__()
        self.font = font

    def get_text_width_height_descent(self, text, prop, ismath):
        if ismath:
            raise AssertionError('plain oracle must not invoke MathText')
        return METRICS[text]

    def _get_font_height_metrics(self, prop):
        return self.font


def main():
    if mpl.__version__ != '3.11.2':
        raise RuntimeError('Matplotlib 3.11.2 required')
    requests = []
    for index, (angle,ha,va,malign,mode) in enumerate(itertools.product(
            [0.,90.,180.,270.], ['left','center','right'],
            ['top','bottom','center','baseline','center_baseline'],
            ['left','center','right'], ['default','anchor','xtick','ytick'])):
        requests.append(('Wide\ng\nx',angle,ha,va,malign,mode,['normal',0.75,1.8][index%3]))
    for text,angle,mode,spacing in itertools.product(
            ['', 'g', 'Wide\n', '\n\n', 'g\n\nWide', 'x\nWide\nx\ng'],
            [0.,90.,180.,270.], ['default','anchor','xtick','ytick'], ['normal',0.75,1.8]):
        requests.append((text,angle,'right','center_baseline','center',mode,spacing))
    rows=[]
    figure=Figure(dpi=100.)
    for index,(text,angle,ha,va,malign,mode,spacing) in enumerate(requests):
        font=(9.125,3.25,2.5) if index%2 else (11.,2.,0.)
        renderer=ExplicitMetrics(font)
        artist=Text(text=text,rotation=angle,horizontalalignment=ha,verticalalignment=va,
                    multialignment=malign,rotation_mode=mode,linespacing=spacing,parse_math=False)
        artist.set_figure(figure)
        bbox,info,box=artist._get_layout(renderer)
        rows.append(dict(text=text,angle=angle,ha=ha,va=va,malign=malign,mode=mode,
                         spacing=None if spacing=='normal' else spacing,font=font,
                         lines=[METRICS[line] for line in text.split('\n')],
                         bbox=list(bbox.bounds),output=[[*metrics,*xy] for _,metrics,xy in info],
                         corner=list(box[0]),size=list(box[1])))
    output=Path('tests/fixtures/plain-text-layout-oracle')
    output.mkdir(parents=True,exist_ok=True)
    fixture=output/'cases.json'
    fixture.write_text(json.dumps(rows,ensure_ascii=False,indent=2)+'\n',encoding='utf-8',newline='\n')
    rust=['// Generated from official Text._get_layout; no GX imports.',
          'const CASES: &[Case] = &[']
    for row in rows:
        fields=[]
        for key,value in row.items():
            if key=='spacing':
                value='None' if value is None else 'Some('+repr(float(value))+')'
            elif isinstance(value,str): value=json.dumps(value)
            elif key in ['lines','output']:
                value='&'+repr([list(map(float,v)) for v in value])
            elif isinstance(value,(list,tuple)): value=repr(list(map(float,value)))
            else:value=repr(float(value))
            fields.append(key+': '+value)
        rust.append('Case { '+', '.join(fields)+' },')
    rust.append('];\n')
    rust_file=output/'cases.rs'
    rust_file.write_text('\n'.join(rust),encoding='utf-8',newline='\n')
    manifest=dict(matplotlib=mpl.__version__,cases=len(rows),
                  text_source_sha256=hashlib.sha256(Path(text_module.__file__).read_bytes()).hexdigest(),
                  fixture_sha256=hashlib.sha256(fixture.read_bytes()).hexdigest(),
                  rust_fixture_sha256=hashlib.sha256(rust_file.read_bytes()).hexdigest(),
                  method='official Text._get_layout with explicit independent line/font metrics; no GX import')
    (output/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n',encoding='utf-8',newline='\n')
    print(json.dumps(manifest,indent=2))


if __name__=='__main__':main()
