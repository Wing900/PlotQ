import {Physics, STEP} from './physics.mjs';
import {Drawing} from './webgl.mjs';

const n = Number(new URLSearchParams(location.search).get('n') || 20);
if (![20, 50, 100].includes(n)) throw new Error('n must be 20, 50 or 100');
const physics = new Physics(n);
const canvas = document.querySelector('#gpu');
const overlay = document.querySelector('#ink');
const ink = overlay.getContext('2d');
const gpu = new Drawing(canvas);
const screen = i => [120 + physics.p[2 * i] * 75, 200 + physics.p[2 * i + 1] * 75];
const INK = [42, 43, 44], GRAY = [173, 175, 175], RED = [161, 60, 53];
let playing = true, dragging = false, accumulator = 0, previous = null;
if (new URLSearchParams(location.search).has('still')) {
  for (let i = 0; i < 720; i++) physics.step();
  playing = false;
}
let mouse = null;
const keys = new Set();
const main = document.querySelector('main');
const net = new Float32Array(4 * 2 * n * (n - 1));
const braces = new Float32Array(4 * 2 * (n - 1) ** 2);
const points = new Float32Array(4 * n * n);
const trace = new Float32Array(4 * 610);
let solveMs = 0, drawSubmitMs = 0, frames = 0;

function segment(target, at, a, b) {
  target[at] = 120 + physics.p[2 * a] * 75;
  target[at + 1] = 200 + physics.p[2 * a + 1] * 75;
  target[at + 2] = 120 + physics.p[2 * b] * 75;
  target[at + 3] = 200 + physics.p[2 * b + 1] * 75;
}
function render() {
  let a = 0, b = 0;
  for (const [i, j, , weight] of physics.springs) {
    if (weight === 1) { segment(net, a, i, j); a += 4; }
    else { segment(braces, b, i, j); b += 4; }
  }
  for (let i = 0; i < n * n; i++) {
    points[4 * i] = 120 + physics.p[2 * i] * 75;
    points[4 * i + 1] = 200 + physics.p[2 * i + 1] * 75;
  }
  gpu.begin();
  gpu.draw('net', net, 1, GRAY);
  gpu.draw('braces', braces, 0.6, [220, 221, 221]);
  gpu.draw('dots', points, 3, INK, true);
  const selected = screen(physics.selected);
  const origin = [120 + physics.rest[2 * physics.selected] * 75, 200 + physics.rest[2 * physics.selected + 1] * 75];
  gpu.draw('guide', new Float32Array([...origin, ...selected]), 1, RED);
  gpu.draw('selected', new Float32Array([...selected, 0, 0]), 9, RED, true);
  const start = Math.max(0, physics.time - 10);
  const plot = p => [900 + (p[0] - start) * 42, 445 - p[1] * 110];
  let at = 0;
  for (let i = 1; i < physics.history.length; i++) {
    trace.set([...plot(physics.history[i - 1]), ...plot(physics.history[i])], at);
    at += 4;
  }
  gpu.draw('trace', trace.subarray(0, at), 1.8, RED, false, true);
  const last = physics.history.length ? plot(physics.history.at(-1)) : null;
  gpu.draw('cursor', new Float32Array(last && last[1] >= 320 && last[1] <= 555 ? [...last, 0, 0] : []), 5, RED, true);
  annotations(start);
}
function text(value, x, y, size = 16, color = INK) {
  ink.font = `${size}px "Microsoft YaHei", sans-serif`;
  ink.fillStyle = `rgb(${color})`;
  ink.fillText(value, x, y);
}
function path(points, width = 1, color = INK) {
  ink.strokeStyle = `rgb(${color})`;
  ink.lineWidth = width;
  ink.beginPath();
  points.forEach((p, i) => i ? ink.lineTo(...p) : ink.moveTo(...p));
  ink.stroke();
}
function annotations(start) {
  const dpr = Math.min(devicePixelRatio || 1, 2);
  if (canvas.width !== Math.round(1440 * dpr)) {
    canvas.width = overlay.width = Math.round(1440 * dpr);
    canvas.height = overlay.height = Math.round(900 * dpr);
  }
  ink.setTransform(dpr, 0, 0, dpr, 0, 0);
  ink.clearRect(0, 0, 1440, 900);
  text('弹性网的振动', 90, 93, 32);
  path([[90, 113], [1350, 113]]);
  text('I   弹簧—质点系', 120, 155, 18);
  text('II   选中质点的位移', 900, 245, 18);
  text('u / m', 860, 304);
  text('t / s', 1305, 573);
  text('+1', 850, 338, 13, GRAY);
  text('0', 865, 448, 13, GRAY);
  text('−1', 850, 558, 13, GRAY);
  text('上边界固定', 360, 183, 13, GRAY);
  path([[120, 200], [720, 200]], 2);
  for (let i = 0; i < 31; i++) path([[120 + i * 20, 200], [129 + i * 20, 189]], 0.8, GRAY);
  path([[900, 320], [900, 555], [1320, 555]]);
  path([[900, 445], [1320, 445]], 0.8, GRAY);
  for (let i = 0; i < 3; i++) {
    const x = 900 + i * 210;
    path([[x, 555], [x, 561]]);
    text((start + i * 5).toFixed(0), x - (i ? 5 : 0), 583, 13, GRAY);
  }
  text('拖动任一质点，松手观察振动', 120, 741);
  text('空间内的运动  →  时间上的记录', 900, 680, 14, GRAY);
  text('R 重置     空格 暂停 / 继续     ↑↓ 刚度     ←→ 阻尼', 120, 827, 14, GRAY);
  text(`${n} × ${n}     m = 1     k = ${physics.k.toFixed(0)}     c = ${physics.damping.toFixed(2)}`, 120, 785);
  const u = physics.p[2 * physics.selected + 1] - physics.rest[2 * physics.selected + 1];
  text(`t = ${physics.time.toFixed(2)} s     u = ${u >= 0 ? '+' : ''}${u.toFixed(3)} m`, 900, 630, 14);
  text(playing ? '暂停' : '继续', 1140, 90, 17);
  text('重置', 1270, 90, 17);
}
function mousePosition(event) {
  const r = main.getBoundingClientRect();
  return [(event.clientX - r.left) / r.width * 1440, (event.clientY - r.top) / r.height * 900];
}
overlay.addEventListener('pointerdown', event => {
  if (event.button !== 0) return;
  mouse = mousePosition(event);
  overlay.setPointerCapture(event.pointerId);
  if (Math.abs(mouse[1] - 85) < 25 && mouse[0] > 1120) {
    if (mouse[0] > 1260) { physics.reset(); accumulator = 0; }
    else playing = !playing;
    return;
  }
  let nearest = -1, distance = 18;
  for (let i = n; i < n * n; i++) {
    const q = screen(i), d = Math.hypot(mouse[0] - q[0], mouse[1] - q[1]);
    if (d < distance) { distance = d; nearest = i; }
  }
  if (nearest >= 0) {
    if (nearest !== physics.selected) physics.history = [];
    physics.selected = nearest;
    dragging = true;
  }
});
overlay.addEventListener('pointermove', event => { mouse = mousePosition(event); });
overlay.addEventListener('pointerup', () => { dragging = false; });
overlay.addEventListener('pointercancel', () => { dragging = false; });
window.addEventListener('blur', () => { keys.clear(); dragging = false; previous = null; });
document.addEventListener('visibilitychange', () => { previous = null; accumulator = 0; });
window.addEventListener('keydown', event => {
  if (['Space', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight'].includes(event.code)) event.preventDefault();
  if (!keys.has(event.code)) {
    if (event.code === 'Space') playing = !playing;
    if (event.code === 'KeyR') { physics.reset(); accumulator = 0; }
    if (event.code === 'ArrowUp') physics.k = Math.min(240, physics.k * 1.25);
    if (event.code === 'ArrowDown') physics.k = Math.max(30, physics.k / 1.25);
  }
  keys.add(event.code);
});
window.addEventListener('keyup', event => keys.delete(event.code));
function frame(now) {
  const dt = previous === null ? 0 : Math.min((now - previous) / 1000, 0.05);
  previous = now;
  if (keys.has('ArrowRight')) physics.damping = Math.min(2, physics.damping + dt * 0.3);
  if (keys.has('ArrowLeft')) physics.damping = Math.max(0, physics.damping - dt * 0.3);
  const drag = dragging && mouse ? [Math.max(-0.5, Math.min(8.5, (mouse[0] - 120) / 75)), Math.max(0.1, Math.min(6.8, (mouse[1] - 200) / 75))] : null;
  const begin = performance.now();
  if (playing) {
    accumulator += dt;
    while (accumulator >= STEP) { physics.step(drag); accumulator -= STEP; }
  } else if (drag) {
    physics.p.set(drag, 2 * physics.selected);
    physics.v[2 * physics.selected] = physics.v[2 * physics.selected + 1] = 0;
  }
  solveMs = performance.now() - begin;
  const drawing = performance.now();
  render();
  drawSubmitMs = performance.now() - drawing;
  frames++;
  requestAnimationFrame(frame);
}
// Observable diagnostics for this demo; CPU submission is not GPU completion.
window.experiment = {physics, render, pause: () => { playing = false; },
  stats: () => ({solveMs, drawSubmitMs, frames, buffers: gpu.buffers.size})};
annotations(0);
requestAnimationFrame(frame);
