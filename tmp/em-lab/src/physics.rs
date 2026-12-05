//! SI units throughout. Experiment physics only; no engine or GPU dependencies.
pub const MASS: f64 = 1.67262192369e-27;
pub const CHARGE: f64 = 1.602176634e-19;
pub const DT: f64 = 2e-9;

#[derive(Clone)]
pub struct Settings {
    pub speed: f64,
    pub angle: f64,
    pub voltage: f64,
    pub magnetic: f64,
    pub sign: f64,
    pub electric_x: f64,
    pub magnetic_x: f64,
    pub target_y: f64,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            speed: 200_000.,
            angle: 0.,
            voltage: 180.,
            magnetic: 0.004,
            sign: 1.,
            electric_x: 0.36,
            magnetic_x: 0.785,
            target_y: 0.263,
        }
    }
}
impl Settings {
    pub fn fields(&self, p: [f64; 2]) -> ([f64; 2], f64) {
        let electric = if (p[0] - self.electric_x).abs() <= 0.08 && (p[1] - 0.3).abs() < 0.1 {
            [0., self.voltage / 0.2]
        } else {
            [0.; 2]
        };
        let magnetic = if (p[0] - self.magnetic_x).abs() <= 0.215 && p[1] >= 0.05 && p[1] <= 0.52 {
            self.magnetic
        } else {
            0.
        };
        (electric, magnetic)
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Status {
    Ready,
    Flying,
    Paused,
    Hit,
    Plate,
    Miss,
}
pub struct Simulation {
    pub settings: Settings,
    pub p: [f64; 2],
    pub v: [f64; 2],
    pub time: f64,
    pub status: Status,
    pub trail: Vec<[f64; 2]>,
    pub samples: Vec<[f64; 3]>,
    ticks: u64,
}
impl Simulation {
    pub fn new() -> Self {
        let mut simulation = Self {
            settings: Settings::default(),
            p: [0.; 2],
            v: [0.; 2],
            time: 0.,
            status: Status::Ready,
            trail: Vec::new(),
            samples: Vec::new(),
            ticks: 0,
        };
        simulation.reset();
        simulation
    }
    pub fn reset(&mut self) {
        self.p = [0.08, 0.30];
        self.v = [
            self.settings.speed * self.settings.angle.cos(),
            self.settings.speed * self.settings.angle.sin(),
        ];
        self.time = 0.;
        self.ticks = 0;
        self.status = Status::Ready;
        self.trail.clear();
        self.samples.clear();
        self.record();
    }
    pub fn toggle(&mut self) {
        self.status = match self.status {
            Status::Ready | Status::Paused => Status::Flying,
            Status::Flying => Status::Paused,
            _ => {
                self.reset();
                Status::Flying
            }
        };
    }
    pub fn speed(&self) -> f64 {
        self.v[0].hypot(self.v[1])
    }
    pub fn energy(&self) -> f64 {
        0.5 * MASS * self.speed().powi(2) / CHARGE
    }
    fn record(&mut self) {
        self.trail.push(self.p);
        self.samples.push([self.time, self.speed(), self.energy()]);
    }
    pub fn force_direction(&self) -> [f64; 2] {
        let (e, b) = self.settings.fields(self.p);
        [
            self.settings.sign * (e[0] + self.v[1] * b),
            self.settings.sign * (e[1] - self.v[0] * b),
        ]
    }
    pub fn step(&mut self) {
        if self.status != Status::Flying {
            return;
        }
        let old = self.p;
        let midpoint = [old[0] + self.v[0] * DT * 0.5, old[1] + self.v[1] * DT * 0.5];
        let (electric, b) = self.settings.fields(midpoint);
        let qm = self.settings.sign * CHARGE / MASS;
        let minus = [
            self.v[0] + electric[0] * qm * DT * 0.5,
            self.v[1] + electric[1] * qm * DT * 0.5,
        ];
        let t = qm * b * DT * 0.5;
        let s = 2. * t / (1. + t * t);
        let prime = [minus[0] + minus[1] * t, minus[1] - minus[0] * t];
        let next = [
            minus[0] + prime[1] * s + electric[0] * qm * DT * 0.5,
            minus[1] - prime[0] * s + electric[1] * qm * DT * 0.5,
        ];
        self.p = [
            old[0] + (self.v[0] + next[0]) * DT * 0.5,
            old[1] + (self.v[1] + next[1]) * DT * 0.5,
        ];
        self.v = next;
        self.time += DT;
        self.ticks += 1;
        // Segment intersections catch a plate even when a step crosses its thin surface.
        let mut collision: Option<(f64, Status)> = None;
        for y in [0.2, 0.4] {
            if self.p[1] != old[1] {
                let u = (y - old[1]) / (self.p[1] - old[1]);
                let x = old[0] + u * (self.p[0] - old[0]);
                if (0. ..=1.).contains(&u) && (x - self.settings.electric_x).abs() <= 0.08 {
                    if collision.is_none_or(|(earlier, _)| u < earlier) {
                        collision = Some((u, Status::Plate));
                    }
                }
            }
        }
        if self.p[0] != old[0] {
            let u = (1.16 - old[0]) / (self.p[0] - old[0]);
            if (0. ..=1.).contains(&u) {
                let y = old[1] + u * (self.p[1] - old[1]);
                let status = if (y - self.settings.target_y).abs() <= 0.026 {
                    Status::Hit
                } else {
                    Status::Miss
                };
                if collision.is_none_or(|(earlier, _)| u < earlier) {
                    collision = Some((u, status));
                }
            }
        }
        if let Some((u, status)) = collision {
            self.p = [
                old[0] + u * (self.p[0] - old[0]),
                old[1] + u * (self.p[1] - old[1]),
            ];
            self.time -= (1. - u) * DT;
            self.status = status;
        } else if self.p[0] < 0.
            || self.p[0] > 1.3
            || self.p[1] < 0.01
            || self.p[1] > 0.54
            || self.time > 14e-6
        {
            self.status = Status::Miss;
        }
        if self.ticks % 4 == 0 || self.status != Status::Flying {
            self.record();
        }
    }
}
