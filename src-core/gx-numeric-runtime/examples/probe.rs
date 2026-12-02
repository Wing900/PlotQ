//! Compare the native scalar libm batch against independently frozen NumPy loops.
use matplotlib_gx_numeric_runtime::{Operation, evaluate_f32, evaluate_f64};
use std::{collections::BTreeMap, fmt::Write};
#[path = "../tests/reference_cases.rs"]
#[allow(clippy::type_complexity)]
mod reference;
#[derive(Default)]
struct Counts {
    cases: usize,
    flag_mismatches: usize,
    value_mismatches: usize,
    nan_payload_mismatches: usize,
    max_ulp: u64,
}
fn operation(code: u8) -> Operation {
    match code {
        1 => Operation::Ln,
        2 => Operation::Log2,
        3 => Operation::Log10,
        4 => Operation::Sqrt,
        5 => Operation::Exp,
        6 => Operation::Exp2,
        7 => Operation::Sinh,
        8 => Operation::Asinh,
        9 => Operation::Expm1,
        10 => Operation::Log1p,
        11 => Operation::Power,
        _ => panic!("invalid fixture operation"),
    }
}
fn nan(bits: u64, precision: u8) -> bool {
    let (exponent, fraction) = if precision == 32 {
        (0x7f800000, 0x007fffff)
    } else {
        (0x7ff0000000000000, 0x000fffffffffffff)
    };
    bits & exponent == exponent && bits & fraction != 0
}
fn ordered(bits: u64, precision: u8) -> u64 {
    let sign = 1_u64 << (precision - 1);
    if bits & sign == 0 {
        bits | sign
    } else {
        !bits
            & if precision == 32 {
                u64::from(u32::MAX)
            } else {
                u64::MAX
            }
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut groups = BTreeMap::<String, Counts>::new();
    let mut examples = Vec::new();
    for &(precision, code, input, exponent, count, layout, runs, expected_flags) in reference::CASES
    {
        let op = operation(code);
        let (bits, flags) = if precision == 32 {
            let left = vec![f32::from_bits(input as u32); count];
            let right = vec![f32::from_bits(exponent as u32); count];
            let mut output = vec![0_f32; count];
            let status = evaluate_f32(
                op,
                &left,
                (code == 11).then_some(right.as_slice()),
                &mut output,
            )
            .unwrap_or_else(|error| panic!("runtime error {error:?}"));
            (
                output
                    .iter()
                    .map(|v| u64::from(v.to_bits()))
                    .collect::<Vec<_>>(),
                status.bits(),
            )
        } else {
            let left = vec![f64::from_bits(input); count];
            let right = vec![f64::from_bits(exponent); count];
            let mut output = vec![0_f64; count];
            let status = evaluate_f64(
                op,
                &left,
                (code == 11).then_some(right.as_slice()),
                &mut output,
            )
            .unwrap_or_else(|error| panic!("runtime error {error:?}"));
            (
                output.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                status.bits(),
            )
        };
        let key = format!("f{precision}/{op:?}/{layout}");
        let group = groups.entry(key.clone()).or_default();
        group.cases += 1;
        let mut index = 0;
        let mut value_mismatch = false;
        let mut nan_mismatch = false;
        let mut max_ulp = 0;
        for &(length, expected) in runs {
            for _ in 0..length {
                let actual = bits[index];
                index += 1;
                if actual != expected {
                    if nan(actual, precision) && nan(expected, precision) {
                        nan_mismatch = true;
                    } else {
                        value_mismatch = true;
                        max_ulp = max_ulp
                            .max(ordered(actual, precision).abs_diff(ordered(expected, precision)));
                    }
                }
            }
        }
        assert_eq!(index, count);
        group.flag_mismatches += usize::from(flags != expected_flags);
        group.value_mismatches += usize::from(value_mismatch);
        group.nan_payload_mismatches += usize::from(nan_mismatch);
        group.max_ulp = group.max_ulp.max(max_ulp);
        if (flags != expected_flags || value_mismatch) && examples.len() < 30 {
            examples.push(format!("{{\"group\":\"{key}\",\"input_bits\":\"{input:x}\",\"exponent_bits\":\"{exponent:x}\",\"length\":{count},\"actual_flags\":{flags},\"expected_flags\":{expected_flags},\"max_ulp\":{max_ulp}}}"));
        }
    }
    let mut text = String::from("{\n  \"groups\": {\n");
    for (index, (key, g)) in groups.iter().enumerate() {
        if index != 0 {
            text.push_str(",\n");
        }
        write!(
            text,
            "    \"{key}\": {{\"cases\":{},\"flag_mismatches\":{},\"value_mismatches\":{},\"nan_payload_mismatches\":{},\"max_ulp\":{}}}",
            g.cases, g.flag_mismatches, g.value_mismatches, g.nan_payload_mismatches, g.max_ulp
        )?;
    }
    write!(
        text,
        "\n  }},\n  \"first_mismatches\": [{}]\n}}\n",
        examples.join(",")
    )?;
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "reports/native-numeric-runtime-probe.json".into());
    std::fs::write(&path, text)?;
    println!(
        "{} cases; {} flag mismatches; {} value mismatches; report {}",
        reference::CASES.len(),
        groups.values().map(|g| g.flag_mismatches).sum::<usize>(),
        groups.values().map(|g| g.value_mismatches).sum::<usize>(),
        path
    );
    Ok(())
}
