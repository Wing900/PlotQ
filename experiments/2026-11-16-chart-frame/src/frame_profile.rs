//! Optional raw CPU phase receipts. File I/O is outside the frame endpoint.
use std::io::{BufWriter, Write};

pub const PHASES: [&str; 9] = [
    "layout",
    "data",
    "text",
    "acquire",
    "stroke_prepare",
    "encode",
    "submit",
    "present",
    "total",
];

pub struct Profile {
    writer: Option<BufWriter<std::fs::File>>,
    sums: [f64; 9],
    frames: u64,
    sequence: u64,
}

impl Profile {
    pub fn new() -> std::io::Result<Self> {
        let writer = std::env::var_os("GX_FRAME_PROFILE")
            .map(|path| {
                std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(path)
            })
            .transpose()?
            .map(BufWriter::new);
        Ok(Self {
            writer,
            sums: [0.0; 9],
            frames: 0,
            sequence: 0,
        })
    }

    pub fn record(
        &mut self,
        milliseconds: [f64; 9],
        workload: serde_json::Value,
    ) -> std::io::Result<()> {
        self.frames += 1;
        self.sequence += 1;
        for (sum, value) in self.sums.iter_mut().zip(milliseconds) {
            *sum += value;
        }
        if let Some(writer) = self.writer.as_mut() {
            let phases = PHASES
                .into_iter()
                .zip(milliseconds)
                .map(|(name, value)| (name.to_owned(), serde_json::json!(value)))
                .collect::<serde_json::Map<_, _>>();
            serde_json::to_writer(
                &mut *writer,
                &serde_json::json!({
                    "sequence": self.sequence,
                    "cpu_ms": phases,
                    "workload": workload,
                    "gpu_execution_ns": null,
                }),
            )?;
            writeln!(writer)?;
        }
        Ok(())
    }

    pub fn finish_interval(&mut self) -> std::io::Result<[f64; 9]> {
        if let Some(writer) = self.writer.as_mut() {
            writer.flush()?;
        }
        let means = self.sums.map(|sum| sum / self.frames.max(1) as f64);
        self.sums = [0.0; 9];
        self.frames = 0;
        Ok(means)
    }
}
