import base64
import io
import os
import sys

sys.stdout.reconfigure(encoding="utf-8")

PERF = "D:/project_2/matplotlib-GX-dev/matplotlib-GX/output/2026-11-18/native-primitives-validation-r02/perf"


def b64(name):
    with open(os.path.join(PERF, name), "rb") as fh:
        return base64.b64encode(fh.read()).decode("ascii")


charts = [
    (
        "先看分布",
        "每一帧单独计时，横轴是耗时（对数刻度）。两个颜色分开得越远，说明两边差距越大；"
        "虚线是各自的中位数。",
        "chart-distribution.png",
    ),
    (
        "典型值与尾部",
        "实心柱是中位数，斜纹柱是 95% 分位。斜纹柱高出来的部分，就是少数偏慢的帧。",
        "chart-percentiles.png",
    ),
    (
        "差多少倍",
        "按倍数从小到大排。橙色那条改的是点的大小，Matplotlib 每次会重建整条标记路径，"
        "所以它的差距来自接口行为，不能当成纯渲染速度。",
        "chart-ratio.png",
    ),
    (
        "逐帧对照",
        "每个点是一帧，横轴我们的引擎、纵轴 Matplotlib。点全在斜线上方，说明每一帧都是它更慢。",
        "chart-scatter.png",
    ),
]

sections = []
for idx, (title, sub, fname) in enumerate(charts, 1):
    data = b64(fname)
    sections.append(f"""
  <section>
    <div class="section-head">
      <span class="num">{idx:02d}</span>
      <h2>{title}</h2>
    </div>
    <p class="sub">{sub}</p>
    <figure>
      <img src="data:image/png;base64,{data}" alt="{title}">
    </figure>
  </section>""")

html = f"""<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="UTF-8">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>渲染速度统计图</title>
<style>
  :root {{
    --paper: #fbfaf7;
    --ink: #2f3336;
    --ink-soft: #6b7378;
    --ink-faint: #9aa1a5;
    --line: #e8e5df;
    --gx: #7ba7a0;
    --agg: #d9a08f;
  }}

  * {{ box-sizing: border-box; }}

  body {{
    margin: 0;
    padding: 64px 24px 120px;
    background: var(--paper);
    color: var(--ink);
    font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", "PingFang SC",
                 "Hiragino Sans GB", "Microsoft YaHei", sans-serif;
    font-size: 16px;
    line-height: 1.75;
    -webkit-font-smoothing: antialiased;
  }}

  .wrap {{ max-width: 1060px; margin: 0 auto; }}

  header {{ margin-bottom: 76px; }}

  .eyebrow {{
    font-size: 13px;
    letter-spacing: 0.14em;
    color: var(--ink-faint);
    text-transform: uppercase;
    margin-bottom: 18px;
  }}

  h1 {{
    font-size: 34px;
    font-weight: 500;
    letter-spacing: -0.01em;
    margin: 0 0 20px;
    line-height: 1.35;
  }}

  .lede {{
    font-size: 17px;
    color: var(--ink-soft);
    max-width: 660px;
    margin: 0;
  }}

  .notice {{
    margin: 40px 0 0;
    padding: 18px 22px;
    background: #fff;
    border-left: 2px solid var(--agg);
    border-radius: 2px;
    font-size: 14.5px;
    color: var(--ink-soft);
  }}

  .notice strong {{ color: var(--ink); font-weight: 500; }}

  section {{ margin-bottom: 92px; }}

  .section-head {{
    display: flex;
    align-items: baseline;
    gap: 14px;
    margin-bottom: 10px;
  }}

  .section-head .num {{
    font-size: 13px;
    color: var(--ink-faint);
    font-variant-numeric: tabular-nums;
    letter-spacing: 0.08em;
  }}

  h2 {{
    font-size: 21px;
    font-weight: 500;
    margin: 0;
    letter-spacing: -0.005em;
  }}

  .sub {{
    font-size: 14.5px;
    color: var(--ink-soft);
    margin: 0 0 30px;
    max-width: 700px;
    padding-left: 30px;
  }}

  figure {{
    margin: 0;
    background: #fff;
    border: 1px solid var(--line);
    border-radius: 3px;
    padding: 22px;
  }}

  figure img {{
    display: block;
    width: 100%;
    height: auto;
  }}

  .legend {{
    display: flex;
    gap: 26px;
    font-size: 13.5px;
    color: var(--ink-soft);
    margin-bottom: 26px;
    padding-left: 30px;
    flex-wrap: wrap;
  }}

  .legend span {{ display: flex; align-items: center; gap: 9px; }}

  .swatch {{
    width: 11px; height: 11px; border-radius: 50%; display: inline-block;
  }}

  .swatch.gx {{ background: var(--gx); }}
  .swatch.agg {{ background: var(--agg); }}

  footer {{
    border-top: 1px solid var(--line);
    padding-top: 28px;
    font-size: 13px;
    color: var(--ink-faint);
    line-height: 2;
  }}

  footer code {{
    background: #f2f0eb;
    padding: 2px 6px;
    border-radius: 2px;
    font-size: 12px;
  }}
</style>
</head>
<body>
<div class="wrap">

<header>
  <div class="eyebrow">渲染速度统计</div>
  <h1>同一帧，两台引擎各画一遍</h1>
  <p class="lede">
    一张图、一次改动，分别交给两个绘图引擎。下面所有时间都是「从发起改动到画面真正画完」，
    单位毫秒。只有两边输入完全相同的帧才会被配对。
  </p>
  <div class="notice">
    <strong>目前是第一轮的数据。</strong>
    计划共跑五轮，两台引擎每轮都完整跑一遍；现在第一轮还在收尾，所以这里用的是已配对的
    1338 对帧。五轮齐了中位数会更稳。
  </div>
</header>

<div class="legend">
  <span><i class="swatch gx"></i>我们的引擎</span>
  <span><i class="swatch agg"></i>Matplotlib 官方引擎</span>
</div>
{''.join(sections)}

<footer>
  数据来源：<code>output/2026-11-18/native-primitives-validation-r02/perf/scheduled</code><br>
  口径：从发起改动起表，到 GPU 真正画完停表，改动本身的开销也算在内。<br>
  只采用输入指纹一致的帧配对，指纹不一致的帧会被丢弃而不是平均。<br>
  「改点的大小」那一组比较的是两种不同的接口行为，已单独标注。
</footer>

</div>
</body>
</html>
"""

out = os.path.join(PERF, "speed-charts.html")
with io.open(out, "w", encoding="utf-8", newline="\n") as fh:
    fh.write(html)

print("wrote", out, os.path.getsize(out))
