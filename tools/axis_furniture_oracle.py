"""Independent original Axis label/offset and Spine extent observations."""
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch
import hashlib
import itertools
import json
import matplotlib as mpl
from matplotlib.figure import Figure
from matplotlib.transforms import Bbox
from matplotlib.patches import Patch
import matplotlib.axis as axis_source
import matplotlib.spines as spine_source


def main():
    assert mpl.__version__ == '3.11.2'
    figure=Figure(figsize=(4,3),dpi=100)
    axes=figure.add_axes([.1,.2,.7,.6])
    furniture=[]
    boxes=[[],[[12.,25.,80.,38.]],[[12.,25.,80.,38.],[90.,14.,122.,42.]]]
    for name,side,dpi,pad,kind,automatic,outline in itertools.product(
            ['x','y'],['primary','secondary'],[72.,100.,123.4],[-2.,0.,7.5],range(3),[False,True],[False,True]):
        axis=axes.xaxis if name=='x' else axes.yaxis
        figure.set_dpi(dpi)
        primary=[Bbox.from_extents(*b) for b in boxes[kind]]
        secondary=[Bbox.from_extents(b[0]+10,b[1]+200,b[2]+10,b[3]+200) for b in boxes[kind]]
        # An aligned sibling can extend label placement without changing the
        # axis's own offset-text tick-label union.
        aligned_primary=primary+[Bbox.from_extents(-20.,8.,100.,48.)] if kind==2 else primary
        aligned_secondary=secondary+[Bbox.from_extents(-30.,230.,140.,260.)] if kind==2 else secondary
        axis._get_tick_boxes_siblings=lambda renderer=None: (aligned_primary,aligned_secondary)
        label_side=({'primary':'bottom','secondary':'top'} if name=='x' else {'primary':'left','secondary':'right'})[side]
        axis.set_label_position(label_side)
        axis._autolabelpos=automatic
        axis.labelpad=pad
        axis.label.set_position((.37,.42))
        axis.offsetText.set_position((.91,.13))
        axis._tick_position='bottom' if side=='primary' else 'top'
        spine=Bbox.from_extents(18.,36.,292.,221.)
        axes.spines[label_side].get_window_extent=lambda renderer=None:spine
        if outline:
            axes.spines['outline']=SimpleNamespace(get_window_extent=lambda:Bbox.from_extents(0.,0.,300.,260.))
        elif 'outline' in axes.spines:
            del axes.spines['outline']
        axis._update_label_position(None)
        axis._update_offset_text_position(primary,secondary)
        furniture.append(dict(axis=name,side=label_side,dpi=dpi,pad=pad,automatic=automatic,
            axes=list(axes.bbox.extents),spine=list(spine.extents),outline=[0.,0.,300.,260.] if outline else None,
            aligned_primary=[list(b.extents) for b in aligned_primary],aligned_secondary=[list(b.extents) for b in aligned_secondary],
            primary=[list(b.extents) for b in primary],secondary=[list(b.extents) for b in secondary],
            label=list(axis.label.get_position()),offset=list(axis.offsetText.get_position()),offset_pad=float(axis.OFFSETTEXTPAD)))

    class Tick:
        def __init__(self,size,direction,first,second):
            self._size=size;self._tickdir=direction
            self.tick1line=SimpleNamespace(get_visible=lambda:first)
            self.tick2line=SimpleNamespace(get_visible=lambda:second)

    spines=[]
    for side,dpi,direction,size,first,second,present,visible in itertools.product(
            ['left','right','bottom','top'],[72.,123.4],['in','out','inout'],[0.,3.5,8.2],[False,True],[False,True],range(4),[False,True]):
        figure.set_dpi(dpi)
        spine=axes.spines[side]
        # Reset instance-level observation helpers used above.
        if 'get_window_extent' in vars(spine):del spine.get_window_extent
        spine._adjust_location=lambda:None
        major=Tick(size,direction,first,second)
        minor=Tick(size*.6,'inout',first,second)
        drawn=([major] if present&1 else [])+([minor] if present&2 else [])
        spine.axis=SimpleNamespace(get_visible=lambda:visible,_update_ticks=lambda:drawn,majorTicks=[major],minorTicks=[minor])
        base=dict(left=[10.,20.,10.,120.],right=[110.,20.,110.,120.],bottom=[10.,20.,110.,20.],top=[10.,120.,110.,120.])[side]
        with patch.object(Patch,'get_window_extent',return_value=Bbox.from_extents(*base)):
            result=spine.get_window_extent()
        spines.append(dict(side=side,dpi=dpi,direction=direction,size=size,first=first,second=second,present=present,visible=visible,base=base,result=list(result.extents)))
    output=Path('tests/fixtures/axis-furniture-oracle');output.mkdir(parents=True,exist_ok=True)
    path=output/'cases.json'
    path.write_text(json.dumps(dict(furniture=furniture,spines=spines),indent=2)+'\n',encoding='utf-8',newline='\n')
    rust=['// Independent official Axis/Spine composition fixtures.']
    for const,typ,rows in [('FURNITURE','FurnitureCase',furniture),('SPINES','SpineCase',spines)]:
        rust.append(f'const {const}: &[{typ}] = &[')
        for row in rows:
            fields=[]
            for key,value in row.items():
                if key=='outline': encoded='None' if value is None else 'Some('+json.dumps(value)+')'
                elif key in ['aligned_primary','aligned_secondary','primary','secondary']:encoded='&'+json.dumps(value)
                else:encoded=json.dumps(value)
                fields.append(key+': '+encoded)
            rust.append(typ+' { '+', '.join(fields)+' },')
        rust.append('];\n')
    rust_file=output/'cases.rs';rust_file.write_text('\n'.join(rust),encoding='utf-8',newline='\n')
    manifest=dict(matplotlib=mpl.__version__,furniture_cases=len(furniture),spine_cases=len(spines),
        axis_source_sha256=hashlib.sha256(Path(axis_source.__file__).read_bytes()).hexdigest(),
        spine_source_sha256=hashlib.sha256(Path(spine_source.__file__).read_bytes()).hexdigest(),
        fixture_sha256=hashlib.sha256(path.read_bytes()).hexdigest(),rust_fixture_sha256=hashlib.sha256(rust_file.read_bytes()).hexdigest(),method='official methods with explicit independent measurement inputs; no GX import')
    (output/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n',encoding='utf-8',newline='\n')
    print(json.dumps(manifest,indent=2))


if __name__=='__main__':main()
