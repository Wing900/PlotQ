import base64, hashlib, json, math, shutil, urllib.request
from pathlib import Path
import numpy as np
from PIL import Image
from matplotlib.backends.backend_agg import RendererAgg
from matplotlib.path import Path as MPath
from matplotlib.transforms import Affine2D
from matplotlib.font_manager import FontProperties

ROOT=Path(__file__).resolve().parent
W,H=1920,1080
FONT=ROOT.parents[1]/'src-core/plotq/assets/DejaVuSans.ttf'
shutil.copyfile(FONT,ROOT/'font.ttf')
(ROOT/'font.json').write_text(json.dumps({'family':'DejaVu Sans','sha256':hashlib.sha256(FONT.read_bytes()).hexdigest()}))
paths=[]; texts=[]
def path(commands,width=1.,color='#20282b',dash=None):
    paths.append(dict(commands=commands,width=width,color=color,dash=dash))
def text(s,x,y,size=20,color='#20282b'):
    texts.append(dict(text=s,x=x,y=y,size=size,color=color))
for title,x in [('01  THIN LINES',60),('02  CURVES',700),('03  ANGLES',1340)]:text(title,x,55,18)
for title,x in [('04  DASH / JOIN',60),('05  MATH / GREEK',700),('06  DENSE CURVES',1340)]:text(title,x,535,18)
# Three widths, with four distinct subpixel Y phases in each group.
for i,width in enumerate([.5,1.,1.5]):
    text(f'{width:g} px',60,98+i*112,14,'#6d777b')
    for phase in range(4):
        y=116+i*112+phase*18+phase*.25
        path([['M',60,y],['L',610,y]],width)
# Each circular arc is the SAME pair of cubic segments in all five engines.
k=.5522847498307936
for i,width in enumerate([.5,1.,1.5]):
    y=110+i*112
    path([['M',700,y+65],['C',740,y-65,800,y+150,875,y+30],['C',925,y-45,1010,y+130,1060,y+10]],width)
    cx=1150; cy=y+40; r=44
    path([['M',cx-r,cy],['C',cx-r,cy-k*r,cx-k*r,cy-r,cx,cy-r],['C',cx+k*r,cy-r,cx+r,cy-k*r,cx+r,cy]],width)
    path([['M',700,y+85],['Q',850,y-10,1060,y+85]],width)
for i,width in enumerate([.5,1.,1.5]):
    ox=1360+i*170;oy=285
    text(f'{width:g} px',ox,130,14,'#6d777b')
    for degrees in [-80,-60,-40,-20,-5,0,20,40,60,80]:
        a=math.radians(degrees)
        path([['M',ox,oy],['L',ox+135*math.cos(a),oy+135*math.sin(a)]],width)
for i,width in enumerate([.5,1.,1.5]):
    y=590+i*115
    path([['M',60,y],['L',610,y]],width,dash=[7.,4.])
    path([['M',60,y+65],['L',130,y+15],['L',138,y+65],['L',225,y+15],['L',310,y+65],['L',400,y+15],['L',405,y+65],['L',610,y+40]],width)
for i,size in enumerate([12,16,24,32]):
    text('y = α sin(βx) + γ',700,595+i*68,size)
    text('π  θ  Δ  Σ  ∫  √  x² + y² = r²',700,619+i*68,size)
x=np.linspace(1340,1850,420)
for i in range(42):
    y=760+125*np.sin((x-1340)/510*math.tau*(1+i*.013)+i*.19)
    path([['M' if j==0 else 'L',float(a),float(b)] for j,(a,b) in enumerate(zip(x,y))],[.5,1.,1.5][i%3],['#20282b','#25847f','#787f83'][i%3])
text('1920 × 1080  /  DejaVu Sans  /  DPR 1  /  butt cap  /  miter join (limit 4)',60,1030,16,'#6d777b')
scene={'width':W,'height':H,'paths':paths,'texts':texts,'phases':[0,.25,.5,.75]}
(ROOT/'scene.json').write_text(json.dumps(scene),encoding='utf-8')

def agg(phase=0,scale=1):
    renderer=RendererAgg(W*scale,H*scale,72*scale)
    renderer.clear()
    transform=Affine2D().translate(phase,0).scale(scale,-scale).translate(0,H*scale)
    for p in paths:
        gc=renderer.new_gc();gc.set_foreground(p['color']);gc.set_linewidth(p['width']);gc.set_antialiased(True);gc.set_snap(False);gc.set_capstyle('butt');gc.set_joinstyle('miter')
        if p['dash']:gc.set_dashes(0,p['dash'])
        vertices=[];codes=[]
        for c in p['commands']:
            vertices.extend(list(zip(c[1::2],c[2::2])))
            codes.extend({'M':[1],'L':[2],'Q':[3,3],'C':[4,4,4]}[c[0]])
        mp=MPath(vertices,codes);mp.should_simplify=False
        renderer.draw_path(gc,mp,transform)
    for t in texts:
        gc=renderer.new_gc();gc.set_foreground(t['color'])
        renderer.draw_text(gc,(t['x']+phase)*scale,t['y']*scale,t['text'],FontProperties(fname=str(FONT),size=t['size']),0,ismath=False)
    a=np.asarray(renderer.buffer_rgba()).copy()
    # Composite on white: Agg's cleared buffer has transparent white pixels.
    alpha=a[:,:,3:4].astype(np.float32)/255
    rgb=np.rint(a[:,:,:3]*alpha+255*(1-alpha)).astype(np.uint8)
    return Image.fromarray(rgb)
for phase in range(4):agg(phase*.25).save(ROOT/f'agg-phase{phase}.png')
# Higher sampling reference, for geometry only; not an independent ground truth.
agg(0,4).resize((W,H),Image.Resampling.BOX).save(ROOT/'agg-4x-area-reference.png')
if not (ROOT/'pixi.min.js').exists():
    urllib.request.urlretrieve('https://cdn.jsdelivr.net/npm/pixi.js@8.14.0/dist/pixi.min.js',ROOT/'pixi.min.js')
(ROOT/'pixi-source.json').write_text(json.dumps({'version':'8.14.0','url':'https://cdn.jsdelivr.net/npm/pixi.js@8.14.0/dist/pixi.min.js','sha256':hashlib.sha256((ROOT/'pixi.min.js').read_bytes()).hexdigest()}))
print('Prepared common scene, Agg images, exact shared font and pinned PixiJS.',flush=True)
