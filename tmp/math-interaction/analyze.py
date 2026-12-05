from pathlib import Path
import json,csv,hashlib,ast
import numpy as np
from PIL import Image,ImageDraw,ImageFont
ROOT=Path(__file__).resolve().parent
result=json.loads((ROOT/'formal/results.json').read_text())
summary={(r['mode'],r['backend']):r for r in result['summary']}
names=['agg','webgl','gx'];titles=['Matplotlib Agg','WebGL 2','PlotQ / wgpu']
font=ImageFont.truetype(str(ROOT/'../raster-quality/font.ttf'),22)
out=Image.new('RGB',(1920,401),'#f3f5f5');draw=ImageDraw.Draw(out)
for col,(name,title) in enumerate(zip(names,titles)):
    draw.text((col*640+14,9),title,font=font,fill='#243134')
    out.paste(Image.open(ROOT/f'formal/{name}.png').convert('RGB').resize((640,360),Image.Resampling.LANCZOS),(col*640,41))
out.save(ROOT/'comparison.png')
geometry={};gx=np.array(Image.open(ROOT/'formal/gx.png').convert('RGB'))
for name in names:
    image=np.array(Image.open(ROOT/f'formal/{name}.png').convert('RGB'));mask=np.any(gx<250,2)|np.any(image<250,2)
    geometry[name]={'mean_rgb_difference_on_object_union':float(np.abs(gx.astype(float)-image)[mask].mean())}
(ROOT/'image-check.json').write_text(json.dumps(geometry,indent=2))
fields=['backend','mode','batch','index','phase','build_ns','submit_ns','gpu_wait_ns','complete_ns','roundtrip_ns','geometry_upload_bytes','camera_upload_bytes','fence_polls','params']
with open(ROOT/'formal/frames.csv','w',newline='',encoding='utf-8') as f:
    writer=csv.DictWriter(f,fields);writer.writeheader()
    for row in result['rows']:
        item=row.copy();item['params']=json.dumps(item['params']);writer.writerow(item)
offline=(ROOT/'web.html').read_text(encoding='utf-8').replace("let cs=await(await fetch('cameras.json')).json()",'let cs='+(ROOT/'cameras.json').read_text())
(ROOT/'web-standalone.html').write_text(offline,encoding='utf-8')
rows=''
for mode,label in [('rotate','只旋转'),('deform','曲面变形'),('mixed','变形＋旋转')]:
    cells=''.join(f'<td>{summary[mode,name]["mean_ms"]:.2f} ms<br><small>p95 {summary[mode,name]["p95_ms"]:.2f} ms</small></td>' for name in ['gx','agg','webgl'])
    rows+=f'<tr><th>{label}</th>{cells}</tr>'
html='''<!doctype html><meta charset="utf-8"><title>数学交互 · PlotQ / Agg / WebGL</title><style>body{margin:32px auto;padding:0 24px;max-width:1450px;font:16px system-ui;color:#273235;background:#fafbfb}h1{font-size:28px}table{width:100%;border-collapse:collapse;background:white}td,th{text-align:left;padding:18px;border-bottom:1px solid #e2e7e7}small,p{color:#68777a}a{color:#187d79}img{width:100%;margin:20px 0}.button{display:inline-block;padding:10px 20px;background:#187d79;color:white;text-decoration:none;border-radius:6px}</style>
<h1>数学波面：交互是否更快？</h1><p>129×129 网格 · 32,768 个三角形 · 1920×1080 · 相同参数、相机、明暗</p>
<table><thead><tr><th>操作</th><th>PlotQ</th><th>Matplotlib Agg</th><th>WebGL</th></tr></thead><tbody>ROWS</tbody></table>
<p>表中是收到参数到整帧完成的时间，排除了图像导出、通信和屏幕刷新。WebGL 等待 GPU 信号的事件循环开销计入，不能把差值全当作 GPU 绘制速度。</p>
<a class="button" href="web-standalone.html" target="_blank">打开 WebGL 互动波面</a> <a href="run-gx.cmd">PlotQ 启动文件</a> · <a href="REPORT.md">完整记录</a> · <a href="formal/results.json">逐帧结果</a>
<img src="comparison.png"><p>PlotQ 窗口：拖动上方 A/k 刻度调整参数，拖动曲面水平旋转，空格播放，R 重置。Matplotlib 窗口与网页提供滑条和播放按钮。</p>
<p>这次已经证明 PlotQ 相对 Matplotlib 在该三维交互场景中有明显完成速度优势。WebGL 也具备流畅交互能力。未测鼠标硬件到屏幕的延迟，连续运动的细节稳定性仍需观察，不能仅由此表判断。</p>'''.replace('ROWS',rows)
(ROOT/'index.html').write_text(html,encoding='utf-8')
(ROOT/'source-hashes.json').write_text(json.dumps({str(p.relative_to(ROOT)):hashlib.sha256(p.read_bytes()).hexdigest() for p in ROOT.glob('*') if p.is_file() and p.suffix in ['.py','.html','.json'] and p.name!='source-hashes.json'},indent=2))
for p in ROOT.glob('*.py'):ast.parse(p.read_text(encoding='utf-8'))
print(json.dumps({'source_syntax':'OK','image_check':geometry,'webgl':result['webgl']},indent=2))
