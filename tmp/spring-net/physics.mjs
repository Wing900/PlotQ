// Unit point masses, central Hooke springs, no gravity, fixed top boundary.
export const STEP = 1 / 240;
export class Physics {
  constructor(n) {
    this.n = n;
    this.rest = new Float64Array(n * n * 2);
    this.p = new Float64Array(n * n * 2);
    this.v = new Float64Array(n * n * 2);
    this.force = new Float64Array(n * n * 2);
    this.springs = [];
    for (let y = 0; y < n; y++) {
      for (let x = 0; x < n; x++) {
        const a = y * n + x;
        this.rest[2 * a] = (8 * x) / (n - 1);
        this.rest[2 * a + 1] = (6 * y) / (n - 1);
      }
    }
    for (let y = 0; y < n; y++) {
      for (let x = 0; x < n; x++) {
        const a = y * n + x;
        for (const [dx, dy, weight] of [[1, 0, 1], [0, 1, 1], [1, 1, 0.5], [-1, 1, 0.5]]) {
          const bx = x + dx;
          if (bx >= 0 && bx < n && y + dy < n) {
            const b = (y + dy) * n + bx;
            this.springs.push([a, b, Math.hypot(this.rest[2 * b] - this.rest[2 * a], this.rest[2 * b + 1] - this.rest[2 * a + 1]), weight]);
          }
        }
      }
    }
    this.selected = Math.floor(n / 2) * n + Math.floor(n / 2);
    this.k = 120;
    this.damping = 0.45;
    this.reset();
  }
  reset() {
    this.p.set(this.rest);
    this.v.fill(0);
    for (let i = this.n; i < this.n * this.n; i++) {
      const d = (this.rest[2 * i] - 4) ** 2 + (this.rest[2 * i + 1] - 3) ** 2;
      this.p[2 * i + 1] += 0.65 * Math.exp(-d / 1.8);
    }
    this.time = 0;
    this.history = [];
    this.sample();
  }
  sample() {
    this.history.push([this.time, this.p[2 * this.selected + 1] - this.rest[2 * this.selected + 1]]);
    while (this.history.length && this.history[0][0] < this.time - 10) this.history.shift();
  }
  step(drag = null) {
    if (drag) {
      this.p.set(drag, 2 * this.selected);
      this.v[2 * this.selected] = this.v[2 * this.selected + 1] = 0;
    }
    this.force.fill(0);
    const stiffness = this.k * ((this.n - 1) / 19) ** 2;
    for (const [a, b, rest, weight] of this.springs) {
      const dx = this.p[2 * b] - this.p[2 * a];
      const dy = this.p[2 * b + 1] - this.p[2 * a + 1];
      const length = Math.max(Math.hypot(dx, dy), 1e-12);
      const f = stiffness * weight * (length - rest) / length;
      this.force[2 * a] += f * dx;
      this.force[2 * a + 1] += f * dy;
      this.force[2 * b] -= f * dx;
      this.force[2 * b + 1] -= f * dy;
    }
    for (let i = this.n; i < this.n * this.n; i++) {
      if (i === this.selected && drag) continue;
      for (let axis = 0; axis < 2; axis++) {
        const j = 2 * i + axis;
        this.v[j] += (this.force[j] - this.damping * this.v[j]) * STEP;
        this.p[j] += this.v[j] * STEP;
      }
    }
    this.time += STEP;
    if (Math.round(this.time / STEP) % 4 === 0) this.sample();
  }
}
