use super::*;
#[path = "reference_cases.rs"]
mod reference;

#[test]
fn independent_numpy_binary_status_and_results() {
    for (index, &(p, op, a, b, expected, flags)) in reference::CASES.iter().enumerate() {
        let precision = [Precision::F16, Precision::F32, Precision::F64][usize::from(p)];
        let operation = [
            BinaryOperation::Add,
            BinaryOperation::Subtract,
            BinaryOperation::Multiply,
            BinaryOperation::Divide,
        ][usize::from(op)];
        let actual = binary(operation, precision, f64::from_bits(a), f64::from_bits(b));
        assert_eq!(
            actual.flags.bits(),
            flags,
            "status case {index}: {precision:?} {operation:?} {:?} {:?}",
            f64::from_bits(a),
            f64::from_bits(b)
        );
        let expected = f64::from_bits(expected);
        if expected.is_nan() {
            assert!(actual.value.is_nan(), "case {index}");
        } else {
            assert_eq!(
                actual.value.to_bits(),
                expected.to_bits(),
                "value case {index}"
            );
        }
    }
}

#[test]
fn signaling_nan_and_local_suppression_are_explicit() {
    let nan = f64::from_bits(0x7ff0000000000001);
    assert_eq!(
        binary(BinaryOperation::Multiply, Precision::F64, nan, 1.).flags,
        ErrorFlags::INVALID
    );
    let event = OperationEvent {
        operation: "divide",
        flags: ErrorFlags::DIVIDE.union(ErrorFlags::INVALID),
        ignored_flags: ErrorFlags::DIVIDE,
    };
    assert_eq!(event.flags.bits(), 9);
    assert_eq!(event.ignored_flags.bits(), 1);
}

#[test]
fn independent_numpy_float_cast_status_and_results() {
    for (index, &(p, input, expected, flags)) in reference::CASTS.iter().enumerate() {
        let precision = [Precision::F16, Precision::F32, Precision::F64][usize::from(p)];
        let actual = cast_float(f64::from_bits(input), precision);
        assert_eq!(
            actual.flags.bits(),
            flags,
            "cast status case {index} {precision:?} {:?}",
            f64::from_bits(input)
        );
        let expected = f64::from_bits(expected);
        if expected.is_nan() {
            assert!(actual.value.is_nan());
        } else {
            assert_eq!(
                actual.value.to_bits(),
                expected.to_bits(),
                "cast value case {index}"
            );
        }
    }
}

#[test]
fn independent_numpy_integer_conversion_status() {
    for (index, &(domain, input, flags)) in reference::INTEGER_CASTS.iter().enumerate() {
        let domain = [
            IntegerCast::Signed32,
            IntegerCast::Signed64,
            IntegerCast::Unsigned64,
        ][usize::from(domain)];
        assert_eq!(
            cast_integer(f64::from_bits(input), domain).bits(),
            flags,
            "integer cast {index}: {domain:?} {:?}",
            f64::from_bits(input)
        );
    }
}
