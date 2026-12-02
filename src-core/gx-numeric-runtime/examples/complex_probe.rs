//! Text-only independent numerical oracle adapter; hexadecimal storage is exact.
use std::io::{self, BufRead};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let implementation = if std::env::args().nth(1).as_deref() == Some("source") {
        matplotlib_gx_numeric_runtime::complex::Implementation::Source
    } else {
        matplotlib_gx_numeric_runtime::complex::Implementation::System
    };
    for line in io::stdin().lock().lines() {
        let line = line?;
        let parts: Vec<_> = line.split_whitespace().collect();
        if parts.len() != 3 {
            return Err("expected precision and two hex components".into());
        }
        if parts[0] == "32" {
            let input = [[
                f32::from_bits(u32::from_str_radix(parts[1], 16)?),
                f32::from_bits(u32::from_str_radix(parts[2], 16)?),
            ]];
            let mut output = [[0_f32; 2]];
            let flags = matplotlib_gx_numeric_runtime::complex::log_f32(
                implementation,
                &input,
                &mut output,
            )?;
            println!(
                "{:08x} {:08x} {}",
                output[0][0].to_bits(),
                output[0][1].to_bits(),
                flags.bits()
            );
        } else {
            let input = [[
                f64::from_bits(u64::from_str_radix(parts[1], 16)?),
                f64::from_bits(u64::from_str_radix(parts[2], 16)?),
            ]];
            let mut output = [[0_f64; 2]];
            let flags = matplotlib_gx_numeric_runtime::complex::log_f64(
                implementation,
                &input,
                &mut output,
            )?;
            println!(
                "{:016x} {:016x} {}",
                output[0][0].to_bits(),
                output[0][1].to_bits(),
                flags.bits()
            );
        }
    }
    Ok(())
}
