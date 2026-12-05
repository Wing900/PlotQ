import {Physics} from './physics.mjs';
const n = Number(process.argv[2] || 20);
const net = new Physics(n);
const begin = performance.now();
for (let i = 0; i < 240; i++) net.step();
let sum = 0;
for (let i = 0; i < n * n; i++) sum += net.p[2 * i + 1];
console.log(JSON.stringify({n, steps: 240, milliseconds: performance.now() - begin,
  selected_y: net.p[2 * net.selected + 1], sum_y: sum}));
