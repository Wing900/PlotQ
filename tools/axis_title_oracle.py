"""Freeze original title orchestration with explicit measurement products."""
from pathlib import Path
from types import SimpleNamespace
import hashlib,itertools,json
import matplotlib as mpl
from matplotlib.axes._base import _AxesBase
from matplotlib.transforms import Bbox,Affine2D
import matplotlib.axes._base as source


class Title:
    def __init__(self,position,box,text,dy):
        self.position=position;self.box=box;self.text=text;self.dy=dy
    def get_text(self):return self.text
    def get_position(self):return self.position
    def set_position(self,position):self.position=position
    def get_window_extent(self,renderer):
        delta=self.dy*(self.position[1]-1.)
        return Bbox.from_extents(self.box[0],self.box[1]+delta,self.box[2],self.box[3]+delta)
    get_tightbbox=get_window_extent


class Sibling:
    def __init__(self,index,top,offset):
        self.index=index
        self.child_axes=[]
        self.spines={}
        self.xaxis=SimpleNamespace(get_ticks_position=lambda:'bottom',get_label_position=lambda:'bottom')
        offset=SimpleNamespace(get_visible=lambda visible=offset is not None:visible,get_text=lambda:'offset',
                               get_tightbbox=lambda renderer:Bbox.from_extents(*self.offset) if self.offset else None)
        self.yaxis=SimpleNamespace(offsetText=offset,get_tightbbox=lambda renderer:None)
        self.top=top
    def __hash__(self):return self.index
    def get_window_extent(self):return Bbox.from_extents(0.,self.top-100.,100.,self.top)


def main():
    assert mpl.__version__=='3.11.2'
    rows=[]
    positions=[[.5,.7],[0.,1.4],[1.,-.2]]
    boxes=[[40.,145.,60.,158.],[-10.,151.,10.,162.],[90.,141.,110.,157.]]
    for mask,automatic,tops,offsets,scale in itertools.product(range(8),[None,False,True],
            [[120.],[160.],[190.,210.],[-40.,-10.]],
            [[None],[[-20.,135.,120.,170.]],[[-20.,140.,120.,156.],[-20.,140.,120.,180.]],[None,[-20.,80.,120.,95.]]],
            [100.,120.5]):
        siblings=[]
        for index in range(max(len(tops),len(offsets))):
            offset=offsets[index%len(offsets)]
            sibling=Sibling(index+1,tops[index%len(tops)],offset)
            sibling.offset=offset
            siblings.append(sibling)
        titles=[Title(list(position),box,'title' if mask&(1<<i) else '',scale) for i,(position,box) in enumerate(zip(positions,boxes))]
        affine=Affine2D().scale(100.,scale).translate(0.,50.)
        owner=SimpleNamespace(_autotitlepos=automatic,title=titles[0],_left_title=titles[1],_right_title=titles[2],child_axes=[],
            _twinned_axes=SimpleNamespace(get_siblings=lambda _:siblings),
            get_figure=lambda root=False:SimpleNamespace(_align_label_groups={'title':SimpleNamespace(get_siblings=lambda _:[])}),
            transAxes=affine)
        _AxesBase._update_title_position(owner,None)
        ordered=list(set(siblings))
        inverse=affine.inverted().get_matrix()
        rows.append(dict(mask=mask,automatic=automatic is not False,positions=positions,boxes=boxes,dy=scale,
            tops=[s.top for s in ordered],offsets=[s.offset for s in ordered if s.offset is not None],
            inverse=[float(inverse[1,1]),float(inverse[1,2])],result=[list(t.get_position()) for t in titles]))
    output=Path('tests/fixtures/axis-title-oracle');output.mkdir(parents=True,exist_ok=True)
    path=output/'cases.json';path.write_text(json.dumps(rows,indent=2)+'\n',encoding='utf-8',newline='\n')
    rust=['// Independent official Axes._update_title_position oracle.','const TITLES: &[TitleCase] = &[']
    for row in rows:
        fields=[]
        for key,value in row.items():
            encoded=json.dumps(value)
            if key in ['tops','offsets']:encoded='&'+encoded
            fields.append(key+': '+encoded)
        rust.append('TitleCase { '+', '.join(fields)+' },')
    rust.append('];\n');rfile=output/'cases.rs';rfile.write_text('\n'.join(rust),encoding='utf-8',newline='\n')
    manifest=dict(matplotlib=mpl.__version__,cases=len(rows),source_sha256=hashlib.sha256(Path(source.__file__).read_bytes()).hexdigest(),
        fixture_sha256=hashlib.sha256(path.read_bytes()).hexdigest(),rust_fixture_sha256=hashlib.sha256(rfile.read_bytes()).hexdigest(),
        method='official title orchestration with explicit independent boxes and transforms; no GX import')
    (output/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n',encoding='utf-8',newline='\n');print(json.dumps(manifest,indent=2))


if __name__=='__main__':main()
