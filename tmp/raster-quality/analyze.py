from pathlib import Path
import json, hashlib, platform
import numpy as np
from PIL import Image,ImageDraw,ImageFont
import matplotlib
ROOT=Path(__file__).resolve().parent
NAMES=['agg','canvas','svg','webgl','gx']
TITLES=['Matplotlib Agg','Canvas 2D / Edge','SVG / Edge','PixiJS / WebGL2','PlotQ / wgpu']
for phase in range(4):
    Image.fromarray(np.fromfile(ROOT/f'gx-phase{phase}.rgba',dtype=np.uint8).reshape(1080,1920,4)).convert('RGB').save(ROOT/f'gx-phase{phase}.png')
images={name:[np.array(Image.open(ROOT/f'{name}-phase{i}.png').convert('RGB')) for i in range(4)] for name in NAMES}
regions={'thin':[80,105,600,420],'curves':[690,90,1220,470],'angles':[1330,145,1850,440],
         'dash_join':[55,560,620,910],'text':[695,565,1270,865],'dense':[1330,600,1865,915]}
crops={'thin':[100,105,280,190],'curves':[750,110,930,220],'angles':[1350,230,1530,340],
       'dash_join':[80,600,260,710],'text':[695,570,925,640],'dense':[1480,690,1660,800]}
reference=np.array(Image.open(ROOT/'agg-4x-area-reference.png').convert('RGB'))
metrics={}
for name in NAMES:
    a=images[name][0];metrics[name]={'thin_effective_width':{},'regions':{}}
    for i,width in enumerate([.5,1.,1.5]):
        values=[]
        for phase in range(4):
            y=int(116+i*112+phase*18+phase*.25)
            ink=(255-a[y-4:y+5,100:550].mean(axis=2))/(255-np.mean([32,40,43]))
            values.append(float(ink.sum(axis=0).mean()))
        metrics[name]['thin_effective_width'][str(width)]=values
    for key,(x0,y0,x1,y1) in regions.items():
        part=a[y0:y1,x0:x1].astype(float);base=images['agg'][0][y0:y1,x0:x1].astype(float)
        area=np.mean(255-part,axis=2)
        masses=[float((255-im[y0:y1,x0:x1].mean(axis=2)).sum()) for im in images[name]]
        union=(np.max(255-part,axis=2)>8)|(np.max(255-base,axis=2)>8)
        error=np.abs(part-base)
        metrics[name]['regions'][key]={'mean_abs_rgb_difference_to_agg':float(error.mean()),
          'mean_abs_rgb_difference_on_ink_union':float(error[union].mean()) if union.any() else 0,
          'ink_mass_phases':masses,'ink_mass_phase_range_percent':float(100*(max(masses)-min(masses))/np.mean(masses)),
          'rgb_difference_to_4x_agg_area_reference':float(np.abs(part-reference[y0:y1,x0:x1]).mean())}
font=ImageFont.truetype(str(ROOT/'font.ttf'),22)
for key,box in crops.items():
    width=(box[2]-box[0])*4;height=(box[3]-box[1])*4
    strip=Image.new('RGB',(width*5,height+42),'#f1f3f3');draw=ImageDraw.Draw(strip)
    for i,name in enumerate(NAMES):
        draw.text((i*width+12,8),TITLES[i],font=font,fill='#20282b')
        crop=Image.fromarray(images[name][0]).crop(box).resize((width,height),Image.Resampling.NEAREST)
        strip.paste(crop,(i*width,42))
    strip.save(ROOT/f'compare-{key}-400.png')
overview=Image.new('RGB',(960*5,540+42),'#f1f3f3');draw=ImageDraw.Draw(overview)
for i,name in enumerate(NAMES):
    draw.text((i*960+12,8),TITLES[i],font=font,fill='#20282b')
    overview.paste(Image.fromarray(images[name][0]).resize((960,540),Image.Resampling.LANCZOS),(i*960,42))
overview.save(ROOT/'overview.png')
report={'canvas':[1920,1080],'native_device':(ROOT/'gx-phase0-adapter.txt').read_text(),
        'browser':json.loads((ROOT/'browser-metadata.json').read_text()),
        'svg_dom':[json.loads((ROOT/f'svg-dom-phase{i}.json').read_text()) for i in range(4)],'matplotlib':matplotlib.__version__,
        'font':json.loads((ROOT/'font.json').read_text()),'regions':regions,'crops':crops,'metrics':metrics,
        'limits':['Pixel difference is not a quality score','4x Agg is an Agg-derived surrogate, not independent ground truth',
                  'Only 4 static X phases; not a complete temporal animation study','WebGL text is a Canvas2D bitmap',
                  'Unicode math/Greek glyphs only; not TeX/MathJax/MathText formula layout',
                  'SVG is direct browser DOM screenshot at 1:1 with verified shared font, not an arbitrary SVG viewer',
                  'WebGL represents pinned PixiJS 8.14.0, not every possible WebGL line renderer'],
        'native_source_sha256':hashlib.sha256((ROOT/'gx/src/main.rs').read_bytes()).hexdigest(),
        'hashes':{p.name:hashlib.sha256(p.read_bytes()).hexdigest() for p in ROOT.iterdir() if p.is_file() and p.name not in ('metrics.json','summary.json','index.html') and p.suffix in ('.png','.json','.py','.html','.rs')}}
(ROOT/'metrics.json').write_text(json.dumps(report,indent=2),encoding='utf-8')
options=''.join(f'<option value="{n}">{t}</option>' for n,t in zip(NAMES,TITLES))
gallery=''.join(f'<h2>{key} · 400% nearest-neighbor</h2><div class="strip"><img src="compare-{key}-400.png"></div>' for key in crops)
html='''<!doctype html><meta charset="utf-8"><title>PlotQ · 2D raster quality</title>
<style>body{margin:32px;font:15px system-ui;color:#222;background:#fafafa}h1{font-size:26px}h2{font-size:17px;margin-top:36px}.strip{overflow:auto;border:1px solid #ddd;background:white}.strip img{display:block;max-width:none}.controls{display:flex;gap:18px;align-items:center;margin:20px 0}.pair{display:grid;grid-template-columns:1fr 1fr;gap:12px}.pane{height:560px;overflow:auto;border:1px solid #ddd;background:white}.pane img{display:block;max-width:none;image-rendering:pixelated}small{color:#666}select{padding:7px}</style>
<h1>二维画质对照 · 1920×1080</h1><p><strong>先看左右：左边 Agg，右边 PlotQ。</strong>这组细曲线里，Agg 的灰度过渡更连续；PlotQ 的边缘明暗台阶更明显。400% 放大原像素，方便看差别。</p>
<small>WebGL = PixiJS 8.14.0 + 4× MSAA；其文字来自 Canvas。PlotQ = 原生曲线 + 常驻文字 + 4× MSAA。普通 Unicode 数学符号，未比较公式排版。</small>
<div class="controls"><label>左侧 <select id="left">OPTIONS</select></label><label>右侧 <select id="right">OPTIONS</select></label><label>缩放 <select id="zoom"><option value="1">100%</option><option value="4" selected>400%</option></select></label><label>位置 <select id="phase"><option value="0">0 px</option><option value="1">0.25 px</option><option value="2">0.5 px</option><option value="3">0.75 px</option></select></label></div>
<div class="pair"><div class="pane" id="lp"><img id="li"></div><div class="pane" id="rp"><img id="ri"></div></div>
<p><a href="metrics.json">逐项数据与限制</a> · <a href="REPORT.md">实验说明</a> · 下方五列顺序固定为 Agg / Canvas / SVG / WebGL / PlotQ。</p>GALLERY
<script>right.value='gx';function update(){for(const [sel,img] of [[left,li],[right,ri]]){img.src=sel.value+'-phase'+phase.value+'.png';img.style.width=(1920*Number(zoom.value))+'px';}}for(const s of [left,right,zoom,phase])s.onchange=update;let busy=false;for(const [a,b] of [[lp,rp],[rp,lp]])a.onscroll=()=>{if(busy)return;busy=true;b.scrollLeft=a.scrollLeft;b.scrollTop=a.scrollTop;requestAnimationFrame(()=>busy=false)};update();</script>'''.replace('OPTIONS',options).replace('GALLERY',gallery)
(ROOT/'index.html').write_text(html,encoding='utf-8')
print(json.dumps({n:{'widths':metrics[n]['thin_effective_width'],'curves_phase_range_percent':metrics[n]['regions']['curves']['ink_mass_phase_range_percent'],'dense_phase_range_percent':metrics[n]['regions']['dense']['ink_mass_phase_range_percent']} for n in NAMES},indent=2))
