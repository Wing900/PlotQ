//! Categorical tick rounding and last-key-wins label lookup.

/// Category mapping keys retain exact Python integer identity.
#[derive(Clone, Debug)]
pub enum CategoryKey {
    /// Canonical decimal integer representation, without a size ceiling.
    Integer(String),
    /// A floating mapping value uses Python numeric equality.
    Float(f64),
    /// Non-numeric hashable mapping values cannot equal a rounded tick.
    Other,
}

/// Python's integer conversion distinguishes NaN from infinity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CategoryError {
    /// NaN cannot be rounded to an integer.
    Nan,
    /// Infinite values cannot be rounded to an integer.
    Infinite,
}

/// Format a tick without narrowing integer mapping values to floating point.
pub fn category_label(
    value: f64,
    mapping: &[(CategoryKey, String)],
) -> Result<String, CategoryError> {
    let integer = category_round_integer(value)?;
    Ok(category_integer_label(&integer, mapping))
}

/// Round a binary floating tick to an exact decimal integer identity.
pub fn category_round_integer(value: f64) -> Result<String, CategoryError> {
    if value.is_nan() {
        return Err(CategoryError::Nan);
    }
    if value.is_infinite() {
        return Err(CategoryError::Infinite);
    }
    let rounded = value.round_ties_even();
    let integer = if rounded == 0.0 {
        String::from("0")
    } else {
        format!("{rounded:.0}")
    };
    Ok(integer)
}

/// Temporary lookup product for one declaration query; no persistent cache.
#[derive(Clone, Debug)]
pub struct CategoryLookup {
    labels: std::collections::HashMap<String, String>,
}
impl CategoryLookup {
    /// Normalize mapping keys once. Later equivalent keys replace prior labels.
    pub fn new(mapping: &[(CategoryKey, String)]) -> Self {
        let mut labels = std::collections::HashMap::with_capacity(mapping.len());
        for (key, label) in mapping {
            let integer = match key {
                CategoryKey::Integer(key) => Some(key.clone()),
                CategoryKey::Float(key) if key.is_finite() && key.fract() == 0.0 => {
                    Some(if *key == 0.0 {
                        String::from("0")
                    } else {
                        format!("{key:.0}")
                    })
                }
                CategoryKey::Float(_) | CategoryKey::Other => None,
            };
            if let Some(integer) = integer {
                labels.insert(integer, label.clone());
            }
        }
        Self { labels }
    }
    /// Look up an integral tick in expected constant time.
    pub fn integer_label(&self, integer: &str) -> String {
        self.labels.get(integer).cloned().unwrap_or_default()
    }
}

/// Single-value convenience API using the same declaration lookup product.
pub fn category_integer_label(integer: &str, mapping: &[(CategoryKey, String)]) -> String {
    CategoryLookup::new(mapping).integer_label(integer)
}
