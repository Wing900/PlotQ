"""Vector teaching plate, using only the trajectory computed by Rust."""
from pathlib import Path
import csv
import html

root = Path(__file__).resolve().parent
rows = list(csv.DictReader((root / 'default-flight.csv').open(encoding='utf-8-sig')))
rows = [{k: float(v) for k, v in row.items()} for row in rows]
ink, muted, red = '#292c30', '#969c9f', '#a7473c'
parts = ['''<svg xmlns="http://www.w3.org/2000/svg" width="1440" height="900" viewBox="0 0 1440 900">
<defs>
<linearGradient id="metal" x2="0" y2="1"><stop stop-color="#f6f7f7"/><stop offset=".5" stop-color="#d7dcde"/><stop offset="1" stop-color="#aeb8bc"/></linearGradient>
<marker id="arrow" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse"><path d="M0,0 10,5 0,10" fill="#969c9f"/></marker>
</defs><rect width="1440" height="900" fill="white"/>
<g font-family="Microsoft YaHei, sans-serif" fill="#292c30">''']

def line(points, color=ink, width=1, extra=''):
    parts.append(f'<polyline points="{" ".join(f"{x:.3f},{y:.3f}" for x,y in points)}" fill="none" stroke="{color}" stroke-width="{width}" {extra}/>')

def text(value, x, y, size=16, color=ink, extra=''):
    parts.append(f'<text x="{x}" y="{y}" font-size="{size}" fill="{color}" {extra}>{html.escape(value)}</text>')

def point(x, y):
    return 100 + x * 850, 620 - y * 850

text('带电粒子的偏转', 90, 78, 31)
text('质子 · 理想匀强场 · 实际运动记录', 90, 108, 14, muted)
line([(90, 128), (1350, 128)], '#bec3c5', .8)
text('电场', 350, 202, 18)
text('磁场', 743, 202, 18)
text('探测屏', 1110, 202, 18)

# Magnet pole region: a restrained tint and explicit out-of-page field symbols.
bx, by = point(.57, .52)
parts.append(f'<rect x="{bx}" y="{by}" width="365.5" height="399.5" fill="#f7f9f9" stroke="#dce1e2" stroke-dasharray="4 5"/>')
for y in range(215, 558, 45):
    for x in range(610, 941, 45):
        parts.append(f'<circle cx="{x}" cy="{y}" r="5.5" fill="none" stroke="#c1c9cc" stroke-width=".8"/><circle cx="{x}" cy="{y}" r="1.2" fill="#aeb9bd"/>')

# Electrodes have visible thickness, terminal wires and correct potential signs.
for y, sign in [(280, '−'), (450, '+')]:
    parts.append(f'<rect x="338" y="{y-5}" width="136" height="10" rx="1" fill="url(#metal)" stroke="#7b868c" stroke-width=".8"/>')
    text(sign, 397, y - 14 if sign == '−' else y + 30, 19)
    line([(406, y - 6 if sign == '−' else y + 6), (406, y - 35 if sign == '−' else y + 35), (492, y - 35 if sign == '−' else y + 35)], muted, .8)
for x in [356, 391, 426, 461]:
    line([(x, 425), (x, 307)], '#bdc4c7', .8, 'marker-end="url(#arrow)"')
text('E', 488, 370, 18, muted, 'font-style="italic"')

# Source and detector are apparatus silhouettes rather than dashboard panels.
parts.append('<path d="M125 349 H161 L174 358 V372 L161 381 H125 Z" fill="#e8ebec" stroke="#606b71" stroke-width="1.1"/>')
parts.append('<ellipse cx="174" cy="365" rx="4" ry="8" fill="white" stroke="#606b71"/>')
text('质子源', 115, 411, 14, muted)
line([(190, 365), (246, 365)], muted, 1, 'marker-end="url(#arrow)"')
text('v₀', 210, 350, 17, muted)
tx, ty = point(1.16, .263)
line([(tx, 232), (tx, 555)], '#69767e', 3)
line([(tx, ty-22), (tx, ty+22)], red, 5)
for y in range(235, 556, 13):
    line([(tx+3, y), (tx+11, y-7)], '#b3bdc1', .7)
text('靶心', tx + 19, ty + 5, 13, red)

trajectory = [point(r['x'], r['y']) for r in rows]
line(trajectory, red, 1.7)
for index in [0, 90, 170, 280, 400, 520]:
    if index < len(trajectory):
        x, y = trajectory[index]
        parts.append(f'<circle cx="{x}" cy="{y}" r="2.1" fill="{red}" opacity=".55"/>')
x, y = trajectory[-1]
parts.append(f'<circle cx="{x}" cy="{y}" r="5" fill="{red}"/>')
text('命中', 1180, 372, 17, red)

text('v₀  200 km/s', 120, 604, 16)
text('U  +180 V', 390, 604, 16)
text('B  +4.0 mT', 675, 604, 16)
text('q  +e', 950, 604, 16)
text('I   速度', 120, 670, 17)
text('II   动能', 800, 670, 17)
for left, key, scale, zero, unit in [(120, 'speed', .002, 0, 'km/s'), (800, 'energy', .75, 0, 'eV')]:
    line([(left, 698), (left, 805), (left+490, 805)], '#7f898e', .8)
    for i in [0, 2, 4, 6]:
        px = left + i / 6 * 490
        line([(px, 805), (px, 810)], muted, .7)
        text(str(i), px - 3, 830, 12, muted)
    text('t / μs', left+462, 853, 13, muted)
    if key == 'speed':
        curve = [(left+r['time']*1e6/6*490, 787-(r[key]/1e3-190)*2.5) for r in rows]
        text('190', left-31, 790, 11, muted)
        text('220', left-31, 715, 11, muted)
    else:
        curve = [(left+r['time']*1e6/6*490, 787-(r[key]-200)*2) for r in rows]
        text('200', left-31, 790, 11, muted)
        text('240', left-31, 710, 11, muted)
    text(unit, left, 695, 12, muted)
    line(curve, red, 1.4)
    x, y = curve[-1]
    parts.append(f'<circle cx="{x}" cy="{y}" r="2.6" fill="{red}"/>')
text('电场中动能增加；进入磁场后，速度大小与动能保持不变。', 120, 881, 13, muted)
parts.append('</g></svg>')
(root / 'preview.svg').write_text('\n'.join(parts), encoding='utf-8')
print(root / 'preview.svg')
