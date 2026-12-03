//! Text transport for independent plain-array extension-leaf comparisons.
use matplotlib_gx_core::numeric::{
    Precision,
    extension_ops::{self, Operation},
    float_storage, half_storage,
    typed::{Buffer, Scalar, Storage},
};
use std::io::{self, BufRead};

fn storage(name: &str) -> Storage {
    match name {
        "bool" => Storage::Bool,
        "float16" => Storage::Float(Precision::F16),
        "float32" => Storage::Float(Precision::F32),
        "float64" => Storage::Float(Precision::F64),
        name if name.starts_with("uint") => {
            Storage::Unsigned(name[4..].parse().unwrap_or_else(|_| panic!("width")))
        }
        name if name.starts_with("int") => {
            Storage::Signed(name[3..].parse().unwrap_or_else(|_| panic!("width")))
        }
        _ => panic!("dtype"),
    }
}
fn buffer(kind: Storage, text: &str) -> Buffer {
    let raw = match kind {
        Storage::Float(p) => {
            let bits = u64::from_str_radix(text, 16).unwrap_or_else(|_| panic!("bits"));
            Scalar::Float(f64::from_bits(match p {
                Precision::F16 => float_storage::widen_half(bits as u16),
                Precision::F32 => float_storage::widen_single(bits as u32),
                Precision::F64 => bits,
            }))
        }
        _ => Scalar::Integer(text.parse().unwrap_or_else(|_| panic!("integer"))),
    };
    Buffer {
        storage: kind,
        shape: vec![1],
        values: vec![raw],
    }
}
fn main() {
    for line in io::stdin().lock().lines() {
        let line = line.unwrap_or_else(|_| panic!("input"));
        let fields: Vec<_> = line.split_whitespace().collect();
        let operation = match fields[0] {
            "isfinite" => Operation::Finite,
            "absolute" => Operation::Absolute,
            "rint" => Operation::Round,
            "log" => Operation::Log,
            "add" => Operation::Add,
            "subtract" => Operation::Subtract,
            "multiply" => Operation::Multiply,
            "divide" => Operation::Divide,
            "equal" => Operation::Equal,
            "less_equal" => Operation::LessEqual,
            "bitwise_and" => Operation::And,
            "bitwise_or" => Operation::Or,
            _ => panic!("operation"),
        };
        let left = buffer(storage(fields[1]), fields[3]);
        let result = if fields[4] == "-" {
            extension_ops::unary(operation, &left, fields[5] == "fma")
        } else {
            let right = buffer(storage(fields[1]), fields[4]);
            extension_ops::binary(operation, &left, &right, storage(fields[2]))
        }
        .unwrap_or_else(|error| panic!("{error:?}"));
        let value = match result.output.storage {
            Storage::Float(Precision::F16) => format!(
                "{:04x}",
                half_storage::pack_double(result.output.values[0].float().to_bits()).0
            ),
            Storage::Float(Precision::F32) => format!(
                "{:08x}",
                float_storage::narrow_single_storage(result.output.values[0].float()).to_bits()
            ),
            Storage::Float(Precision::F64) => {
                format!("{:016x}", result.output.values[0].float().to_bits())
            }
            _ => result.output.values[0].integer().to_string(),
        };
        println!(
            "{} {} {}",
            result.output.storage.name(),
            value,
            result.flags.bits()
        );
    }
}
