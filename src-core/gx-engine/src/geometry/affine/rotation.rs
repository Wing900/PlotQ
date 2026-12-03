//! Source-ordered affine rotation without implicit fused operations.
use matplotlib_gx_numeric_runtime::{self as runtime, RuntimeError, scoped_kernel};

/// Real and complex builtin scalar values after host extraction.
#[derive(Clone, Copy)]
pub enum Scalar {
    /// Ordinary binary64 arithmetic.
    Real(f64),
    /// Python 3.12 complex arithmetic, including explicit zero products.
    Complex([f64; 2]),
}

impl Scalar {
    fn pair(self) -> [f64; 2] {
        match self {
            Self::Real(real) => [real, 0.],
            Self::Complex(pair) => pair,
        }
    }
}

/// Evaluate one system trigonometric operation; the caller owns domain errors.
pub fn coefficient(theta: f64, cosine: bool) -> Result<f64, RuntimeError> {
    let mut output = [0.];
    runtime::evaluate_f64(
        if cosine {
            runtime::Operation::Cos
        } else {
            runtime::Operation::Sin
        },
        &[theta],
        None,
        &mut output,
    )?;
    Ok(output[0])
}

/// Multiply a coefficient and one captured matrix element.
pub fn product(factor: f64, value: Scalar) -> Result<Scalar, RuntimeError> {
    match value {
        Scalar::Real(value) => Ok(Scalar::Real(
            binary(runtime::Operation::Multiply, [factor], [value])?[0],
        )),
        Scalar::Complex([real, imag]) => {
            let parts = binary(
                runtime::Operation::Multiply,
                [factor, 0., factor, 0.],
                [real, imag, imag, real],
            )?;
            Ok(Scalar::Complex([
                binary(runtime::Operation::Subtract, [parts[0]], [parts[1]])?[0],
                binary(runtime::Operation::Add, [parts[2]], [parts[3]])?[0],
            ]))
        }
    }
}

fn binary<const N: usize>(
    operation: runtime::Operation,
    left: [f64; N],
    right: [f64; N],
) -> Result<[f64; N], RuntimeError> {
    let mut output = [0.; N];
    runtime::evaluate_f64(operation, &left, Some(&right), &mut output)?;
    Ok(output)
}

/// Combine the two products at the same source expression boundary.
pub fn combine(left: Scalar, right: Scalar, subtract: bool) -> Result<Scalar, RuntimeError> {
    let operation = if subtract {
        runtime::Operation::Subtract
    } else {
        runtime::Operation::Add
    };
    match (left, right) {
        (Scalar::Real(a), Scalar::Real(b)) => Ok(Scalar::Real(binary(operation, [a], [b])?[0])),
        (a, b) => Ok(Scalar::Complex(binary(operation, a.pair(), b.pair())?)),
    }
}

/// Fast builtin-real path, with all input elements already captured by value.
pub fn rows(a: f64, b: f64, input: [[f64; 3]; 2]) -> Result<[[f64; 3]; 2], RuntimeError> {
    scoped_kernel::run(|| {
        let [x, y] = input;
        [
            std::array::from_fn(|i| a * x[i] - b * y[i]),
            std::array::from_fn(|i| b * x[i] + a * y[i]),
        ]
    })
    .map(|(result, _)| result)
}
