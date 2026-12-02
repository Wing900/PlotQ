//! Selection keys and source-compatible index sorting, independent of labels.
//! The source adapter is withheld until logarithm loops have independent acceptance.
//! No state or cache is retained here.
#[path = "logit_selection/sort.rs"]
mod sort;

/// Two spacing criteria in their source comparison order.
#[derive(Clone, Copy, Debug)]
pub struct Key {
    /// Worst spacing on either side, with NaN propagation.
    pub minimum: f64,
    /// Sum of adjacent spacings after concatenate's f64 promotion.
    pub total: f64,
}

impl Key {
    fn less(self, other: Self) -> bool {
        if self.minimum == other.minimum {
            self.total < other.total
        } else {
            self.minimum < other.minimum
        }
    }
}

/// Build keys from already computed diff values; NumPy minimum propagates NaN.
pub fn keys(differences: &[f64]) -> Vec<Key> {
    (0..=differences.len())
        .map(|index| {
            let left = index.checked_sub(1).map(|i| differences[i]);
            let right = differences.get(index).copied();
            let a = left.unwrap_or(f64::INFINITY);
            let b = right.unwrap_or(f64::INFINITY);
            let minimum = if a.is_nan() || b.is_nan() {
                f64::NAN
            } else {
                a.min(b)
            };
            Key {
                minimum,
                total: left.unwrap_or(0.0) + right.unwrap_or(0.0),
            }
        })
        .collect()
}

/// Pending numerical-order boundary; never silently substitute a total order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionError {
    /// A callback changed the source location count beyond the prepared key array.
    Index,
}

/// Return selection indices; the host publishes the original source scalar objects.
/// The run schedule and comparison sequence retain the source NaN partial order.
/// Source `[-0:]` selects every index.
pub fn select(
    keys: &[Key],
    current_count: usize,
    number: usize,
) -> Result<Vec<usize>, SelectionError> {
    if current_count > keys.len() {
        return Err(SelectionError::Index);
    }
    let mut indices = sort::sort(&keys[..current_count]);
    let start = if number == 0 {
        0
    } else {
        current_count.saturating_sub(number)
    };
    Ok(indices.split_off(start))
}

/// Sort declaration indices using the same partial-order comparison schedule.
/// The host owns explicit user comparator callbacks and their error publication.
pub fn sort_by(count: usize, less: impl Fn(usize, usize) -> bool) -> Vec<usize> {
    sort::sort_by(count, less)
}
