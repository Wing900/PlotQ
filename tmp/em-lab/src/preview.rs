mod physics;
use physics::{Simulation, Status};

fn main() {
    let mut simulation = Simulation::new();
    simulation.toggle();
    while simulation.status == Status::Flying {
        simulation.step();
    }
    eprintln!(
        "flight: {:.6} us, speed {:.6} km/s, energy {:.6} eV, target y {:.6} m, hit {}",
        simulation.time * 1e6,
        simulation.speed() / 1e3,
        simulation.energy(),
        simulation.p[1],
        simulation.status == Status::Hit
    );
    println!("x,y,time,speed,energy");
    for (point, sample) in simulation.trail.iter().zip(&simulation.samples) {
        println!(
            "{},{},{},{},{}",
            point[0], point[1], sample[0], sample[1], sample[2]
        );
    }
}
