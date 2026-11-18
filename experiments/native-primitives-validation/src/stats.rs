//! Percentiles and aggregate summaries over raw per-frame samples.

use std::collections::BTreeMap;

use crate::json::Value;

/// One named sample series with its summary.
#[derive(Debug, Clone, Default)]
pub struct Series {
    /// Raw samples in collection order.
    pub samples: Vec<u64>,
}

impl Series {
    /// Push one sample.
    pub fn push(&mut self, value: u64) {
        self.samples.push(value);
    }

    /// p50 of the series.
    pub fn p50(&self) -> u64 {
        percentile(&self.samples, 0.5)
    }

    /// p95 of the series.
    pub fn p95(&self) -> u64 {
        percentile(&self.samples, 0.95)
    }

    /// Smallest sample.
    pub fn min(&self) -> u64 {
        self.samples.iter().copied().min().unwrap_or(0)
    }

    /// Largest sample.
    pub fn max(&self) -> u64 {
        self.samples.iter().copied().max().unwrap_or(0)
    }

    /// Summary as a JSON object with the raw samples included.
    pub fn to_value(&self) -> Value {
        Value::object([
            ("samples", self.samples.len().into()),
            ("p50", self.p50().into()),
            ("p95", self.p95().into()),
            ("min", self.min().into()),
            ("max", self.max().into()),
            (
                "raw",
                Value::Array(self.samples.iter().map(|v| Value::from(*v)).collect()),
            ),
        ])
    }
}

/// Nearest-rank percentile over an unsorted slice.
pub fn percentile(values: &[u64], p: f64) -> u64 {
    if values.is_empty() {
        return 0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    let index = (((sorted.len() - 1) as f64) * p).round() as usize;
    sorted[index.min(sorted.len() - 1)]
}

/// Group a flat list of `(key, value)` pairs into named series.
pub fn group(pairs: impl IntoIterator<Item = (String, u64)>) -> BTreeMap<String, Series> {
    let mut out: BTreeMap<String, Series> = BTreeMap::new();
    for (key, value) in pairs {
        out.entry(key).or_default().push(value);
    }
    out
}
