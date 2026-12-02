//! One typed ndarray declaration, one native loop, one ordered status response.
use super::{integer_precision, name, precision};
use crate::protocol::{required, value};
use matplotlib_gx_core::numeric::{Float16, Precision, diagnostics::OperationEvent};
use matplotlib_gx_core::solve::range::{
    margin_integer::integer_margin_difference_status, stages::scaled_margin_difference,
};
use numpy::{PyReadonlyArrayDyn, PyUntypedArray, PyUntypedArrayMethods};
use pyo3::{
    prelude::*,
    types::{PyBytes, PyBytesMethods, PyDict},
};

enum Scalar {
    Float(f64),
    Integer(i128),
}
impl Scalar {
    fn float(self) -> f64 {
        match self {
            Self::Float(v) => v,
            Self::Integer(v) => v as f64,
        }
    }
    fn integer(self) -> PyResult<i128> {
        match self {
            Self::Integer(v) => Ok(v),
            Self::Float(_) => Err(value("floating margin cannot use integer arithmetic")),
        }
    }
}
/// Read borrowed typed storage directly; no element crosses back through Python.
fn visit(
    data: &Bound<'_, PyAny>,
    mut apply: impl FnMut(Scalar) -> PyResult<()>,
) -> PyResult<(usize, usize)> {
    macro_rules! typed {
        ($ty:ty,$convert:expr) => {
            if let Ok(array) = data.extract::<PyReadonlyArrayDyn<'_, $ty>>() {
                let shape = (array.len(), array.ndim());
                for &entry in array.as_array().iter() {
                    apply(($convert)(entry))?;
                }
                return Ok(shape);
            }
        };
    }
    typed!(Float16, |v: Float16| Scalar::Float(v.to_f64()));
    typed!(f32, |v: f32| Scalar::Float(f64::from(v)));
    typed!(f64, Scalar::Float);
    typed!(i8, |v: i8| Scalar::Integer(i128::from(v)));
    typed!(u8, |v: u8| Scalar::Integer(i128::from(v)));
    typed!(i16, |v: i16| Scalar::Integer(i128::from(v)));
    typed!(u16, |v: u16| Scalar::Integer(i128::from(v)));
    typed!(i32, |v: i32| Scalar::Integer(i128::from(v)));
    typed!(u32, |v: u32| Scalar::Integer(i128::from(v)));
    typed!(i64, |v: i64| Scalar::Integer(i128::from(v)));
    typed!(u64, |v: u64| Scalar::Integer(i128::from(v)));
    typed!(bool, |v: bool| Scalar::Integer(i128::from(v)));
    visit_endian(data, apply)
}
fn visit_endian(
    data: &Bound<'_, PyAny>,
    mut apply: impl FnMut(Scalar) -> PyResult<()>,
) -> PyResult<(usize, usize)> {
    let array = data.cast::<PyUntypedArray>()?;
    let dtype = array.dtype();
    let order: String = dtype.getattr("byteorder")?.extract()?;
    let kind: String = dtype.getattr("kind")?.extract()?;
    let width: usize = dtype.getattr("itemsize")?.extract()?;
    if !matches!(order.as_str(), ">" | "<")
        || !matches!(width, 1 | 2 | 4 | 8)
        || !matches!(kind.as_str(), "f" | "i" | "u")
        || (kind == "f" && width == 1)
    {
        return Err(value("unsupported margin ndarray dtype"));
    }
    // Endian conversion is transport only. Ask the builtin ndarray serializer
    // for logical C-order storage, then decode bytes natively; no ufunc runs.
    let bytes = data
        .py()
        .import("numpy")?
        .getattr("ndarray")?
        .getattr("tobytes")?
        .call1((data,))?;
    let storage = bytes.cast::<PyBytes>()?.as_bytes();
    if storage.len() / width != array.len() || storage.len() % width != 0 {
        return Err(value("invalid margin ndarray byte length"));
    }
    for chunk in storage.chunks_exact(width) {
        let mut raw = [0_u8; 8];
        let bits = if order == ">" {
            raw[8 - width..].copy_from_slice(chunk);
            u64::from_be_bytes(raw)
        } else {
            raw[..width].copy_from_slice(chunk);
            u64::from_le_bytes(raw)
        };
        let scalar = match kind.as_str() {
            "i" => {
                let shift = 64 - width * 8;
                Scalar::Integer(i128::from(((bits as i64) << shift) >> shift))
            }
            "u" => Scalar::Integer(i128::from(bits)),
            _ => Scalar::Float(match width {
                2 => Float16::from_bits(bits as u16).to_f64(),
                4 => f64::from(f32::from_bits(bits as u32)),
                _ => f64::from_bits(bits),
            }),
        };
        apply(scalar)?;
    }
    Ok((array.len(), array.ndim()))
}
fn aggregate(total: &mut Vec<OperationEvent>, events: &[OperationEvent]) {
    if total.is_empty() {
        total.extend_from_slice(events);
    } else {
        for (acc, event) in total.iter_mut().zip(events) {
            acc.flags = acc.flags.union(event.flags);
        }
    }
}
pub(super) fn query<'py>(py: Python<'py>, d: &Bound<'py, PyDict>) -> PyResult<Bound<'py, PyDict>> {
    let input: String = required(d, "input_precision")?.extract()?;
    let arithmetic: String = required(d, "arithmetic_precision")?.extract()?;
    let integer_input = integer_precision(&input);
    let integer_arithmetic = integer_precision(&arithmetic);
    let pair_float: [f64; 2] = required(d, "limits")?.extract()?;
    let pair_integer = if integer_input.is_some() {
        Some(required(d, "limits")?.extract::<[i128; 2]>()?)
    } else {
        None
    };
    let difference_float: f64 = required(d, "difference")?.extract()?;
    let difference_integer = if integer_input.is_some() {
        Some(required(d, "difference")?.extract::<i128>()?)
    } else {
        None
    };
    let input_precision = if integer_input.is_some() {
        Precision::F64
    } else {
        precision(&input)?
    };
    let arithmetic_precision = if integer_arithmetic.is_some() {
        None
    } else {
        Some(precision(&arithmetic)?)
    };
    let zero_nonfinite: bool = required(d, "zero_nonfinite")?.extract()?;
    let mut events = Vec::new();
    let mut first_float = None;
    let mut first_integer = None;
    let mut first_precision = arithmetic.clone();
    let mut first_finite = true;
    let mut count = 0;
    let data = required(d, "margin")?;
    let (size, ndim) = visit(&data, |scalar| {
        if let (Some(pair), Some(difference), Some(arithmetic)) =
            (pair_integer, difference_integer, integer_arithmetic)
        {
            let result =
                integer_margin_difference_status(pair, scalar.integer()?, difference, arithmetic);
            aggregate(&mut events, &result.diagnostics);
            if count == 0 {
                first_integer = Some(result.limits);
            }
        } else {
            let arithmetic =
                arithmetic_precision.ok_or_else(|| value("invalid integer margin input"))?;
            let result = scaled_margin_difference(
                pair_float,
                difference_float,
                scalar.float(),
                input_precision,
                arithmetic,
                zero_nonfinite,
            );
            aggregate(&mut events, &result.diagnostics);
            if count == 0 {
                first_finite = result.finite_delta;
                if zero_nonfinite && !first_finite && pair_integer.is_some() {
                    first_integer = pair_integer;
                    first_precision = input.clone();
                } else {
                    first_float = Some(result.limits);
                    first_precision = name(result.precision).into();
                }
            }
        }
        count += 1;
        Ok(())
    })?;
    let delta_array = ndim > 0 && (!zero_nonfinite || first_finite);
    let mut published = Vec::new();
    for event in events {
        let multiply = event.operation == "scalar multiply";
        let endpoint = matches!(event.operation, "scalar subtract" | "scalar add");
        let operation = if multiply {
            "multiply"
        } else if delta_array && endpoint {
            event
                .operation
                .strip_prefix("scalar ")
                .unwrap_or(event.operation)
        } else {
            event.operation
        };
        let flags = if integer_arithmetic.is_some() && (multiply || (delta_array && endpoint)) {
            event.flags.bits() & !2
        } else {
            event.flags.bits()
        };
        if flags != 0 {
            published.push((operation, flags, event.ignored_flags.bits()));
        }
        if size != 1 && multiply {
            break;
        }
    }
    let output = PyDict::new(py);
    output.set_item("diagnostics", published)?;
    output.set_item("finite_delta", first_finite)?;
    output.set_item("delta_array", delta_array)?;
    output.set_item("precision", first_precision)?;
    if let Some(pair) = first_integer {
        output.set_item("limits", pair)?;
    } else {
        output.set_item("limits", first_float)?;
    }
    Ok(output)
}
