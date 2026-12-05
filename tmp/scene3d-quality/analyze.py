from pathlib import Path
import json,hashlib
import numpy as np
from PIL import Image,ImageDraw,ImageFont
ROOT=Path(__file__).resolve().parent
names=['agg','agg-aa','canvas','svg','webgl','gx']
titles={'agg':'Agg / AA off','agg-aa':'Agg / AA on','canvas':'Canvas projected','svg':'SVG projected','webgl':'WebGL 2','gx':'PlotQ / wgpu'}
for i in range(3):
    Image.fromarray(np.fromfile(ROOT/f'gx-view{i}.rgba',dtype=np.uint8).reshape(1080,1920,4)).convert('RGB').save(ROOT/f'gx-view{i}.png')
images={name:[np.array(Image.open(ROOT/f'{name}-view{i}.png').convert('RGB')) for i in range(3)] for name in names}
font=ImageFont.truetype(str(ROOT/'../raster-quality/font.ttf'),22)
metrics={}
for i in range(3):
    reference=images['gx'][i];metrics[str(i)]={}
    for name in names:
        a=images[name][i];mask=np.any(a<250,axis=2)|np.any(reference<250,axis=2)
        error=np.abs(a.astype(float)-reference)
        metrics[str(i)][name]={'mean_rgb_difference_on_object_union':float(error[mask].mean()),
            'object_union_pixel_count':int(mask.sum()),'object_union_pixel_error_over32_percent':float(100*np.mean(np.max(error,axis=2)[mask]>32))}
    shown=['agg','webgl','gx'];crop=(430,125,1490,925)
    output=Image.new('RGB',(1920,524),'#f3f5f5');draw=ImageDraw.Draw(output)
    for col,name in enumerate(shown):
        draw.text((col*640+16,10),titles[name],font=font,fill='#20282b')
        output.paste(Image.fromarray(images[name][i]).crop(crop).resize((640,483),Image.Resampling.LANCZOS),(col*640,41))
    output.save(ROOT/f'compare-view{i}.png')
    contact=(720,540,880,650)
    strip=Image.new('RGB',(640*3,482),'#f3f5f5');draw=ImageDraw.Draw(strip)
    for col,name in enumerate(shown):
        draw.text((col*640+16,10),titles[name],font=font,fill='#20282b')
        strip.paste(Image.fromarray(images[name][i]).crop(contact).resize((640,440),Image.Resampling.NEAREST),(col*640,42))
    strip.save(ROOT/f'detail-view{i}-400.png')
    if i==0:
        edge=Image.new('RGB',(1920,482),'#f3f5f5');draw=ImageDraw.Draw(edge)
        for col,name in enumerate(shown):
            draw.text((col*640+16,10),titles[name],font=font,fill='#20282b')
            edge.paste(Image.fromarray(images[name][i]).crop((525,505,685,615)).resize((640,440),Image.Resampling.NEAREST),(col*640,42))
        edge.save(ROOT/'edge-view0-400.png')
report={'scene':json.loads((ROOT/'scene.json').read_text()),'browser':json.loads((ROOT/'browser-info.json').read_text()),
        'gx':(ROOT/'gx-adapter.txt').read_text(),'metrics':metrics,'note':'Pixel differences are not quality rankings; all images have opaque flat per-face baked shading.',
        'files':{p.name:hashlib.sha256(p.read_bytes()).hexdigest() for p in ROOT.iterdir() if p.is_file() and p.suffix in ('.png','.bin','.py') }}
(ROOT/'metrics.json').write_text(json.dumps(report,indent=2))
options=''.join(f'<option value="{n}">{titles[n]}</option>' for n in names)
html='''<!doctype html><meta charset="utf-8"><title>3D · PlotQ / Agg / WebGL</title>
<style>body{margin:28px;font:15px system-ui;background:#fafbfb;color:#23282b}h1{font-size:25px;margin-bottom:8px}p{color:#677276}button,select{padding:8px 14px;border:1px solid #d9dede;border-radius:7px;background:white;font:inherit;cursor:pointer}.row{display:flex;gap:12px;align-items:center;flex-wrap:wrap}.three{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:14px;margin-top:22px}.card{background:white;border:1px solid #e2e6e6;border-radius:10px;overflow:hidden}.card h2{font-size:15px;margin:15px 18px}.card img{width:100%;display:block}.crop{aspect-ratio:1.325;overflow:hidden;position:relative}.crop img{position:absolute;width:181.132%;left:-40.566%;top:-15.625%}.pair{display:grid;grid-template-columns:1fr 1fr;gap:14px;margin-top:20px}.pane{overflow:auto;height:490px;background:white;border:1px solid #ddd}.pane img{max-width:none;image-rendering:pixelated}summary{cursor:pointer;padding:14px 0}small{color:#718084}</style>
<h1>3D 场景对照</h1><p>同一网格 · 同一相机 · 同一颜色 · 不透明表面</p>
<div class="row"><button data-view="0">正面</button><button data-view="1">侧面</button><button data-view="2">俯视</button><small>共同切换三个视角；下方可以放大看细节。</small></div>
<div class="three"><section class="card"><h2>Matplotlib mplot3d → Agg</h2><div class="crop"><img data-backend="agg"></div></section><section class="card"><h2>浏览器 WebGL 2 · 4× MSAA</h2><div class="crop"><img data-backend="webgl"></div></section><section class="card"><h2>PlotQ wgpu · 4× MSAA</h2><div class="crop"><img data-backend="gx"></div></section></div>
<details open><summary>逐像素对照 · 400%</summary><div class="row"><select id="left">OPTIONS</select><select id="right">OPTIONS</select><select id="zoom"><option value="1">100%</option><option value="4" selected>400%</option></select></div><div class="pair"><div class="pane" id="lp"><img id="li"></div><div class="pane" id="rp"><img id="ri"></div></div></details>
<p><a href="REPORT.md">说明与限制</a> · <a href="metrics.json">原始指标</a></p><small>Agg 同时提供开启与关闭面抗锯齿的版本。Canvas / SVG 使用三维投影加三角形排序；WebGL / PlotQ 使用深度缓冲。</small>
<script>const left=document.getElementById('left'),right=document.getElementById('right'),zoom=document.getElementById('zoom'),lp=document.getElementById('lp'),rp=document.getElementById('rp'),li=document.getElementById('li'),ri=document.getElementById('ri');let view=0;right.value='gx';function update(){document.querySelectorAll('[data-backend]').forEach(img=>img.src=img.dataset.backend+'-view'+view+'.png');for(const [select,img,pane] of [[left,li,lp],[right,ri,rp]]){img.onload=()=>{pane.scrollLeft=720*Number(zoom.value);pane.scrollTop=540*Number(zoom.value)};img.src=select.value+'-view'+view+'.png';img.style.width=1920*Number(zoom.value)+'px'}}document.querySelectorAll('[data-view]').forEach(b=>b.onclick=()=>{view=Number(b.dataset.view);update()});for(const s of [left,right,zoom])s.onchange=update;let busy=false;for(const [a,b] of [[lp,rp],[rp,lp]])a.onscroll=()=>{if(busy)return;busy=true;b.scrollLeft=a.scrollLeft;b.scrollTop=a.scrollTop;requestAnimationFrame(()=>busy=false)};update();</script>'''.replace('OPTIONS',options)
(ROOT/'index.html').write_text(html,encoding='utf-8')
print(json.dumps(metrics,indent=2))
