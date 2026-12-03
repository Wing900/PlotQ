//! Device-independent classification of Matplotlib path command streams.

/// Classification shared by rendering dispatch and simple-path validation.
pub struct Classification {
    /// Interior commands require the coded-path renderer.
    pub requires_coded: bool,
    /// Simple path closure; None reports an invalid simple-path stream.
    pub linear_closed: Option<bool>,
}

/// Scan commands without allocating. The first command does not affect routing;
/// simple-path validation independently requires MOVETO and terminal CLOSEPOLY.
pub fn classify(codes: impl IntoIterator<Item = u8>) -> Classification {
    let mut codes = codes.into_iter();
    let Some(first) = codes.next() else {
        return Classification {
            requires_coded: false,
            linear_closed: Some(false),
        };
    };
    let mut valid = first == 1;
    let mut previous = first;
    let mut requires_coded = false;
    for code in codes {
        requires_coded |= code != 2 && code != 79;
        valid &= previous != 79;
        previous = code;
    }
    Classification {
        requires_coded,
        linear_closed: (valid && !requires_coded).then_some(previous == 79),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn requires_coded(codes: &[u8]) -> bool {
        classify(codes.iter().copied()).requires_coded
    }
    fn linear_closed(codes: &[u8]) -> Option<bool> {
        classify(codes.iter().copied()).linear_closed
    }

    #[test]
    fn routing_and_validation_are_distinct() {
        assert!(!requires_coded(&[0, 2]));
        assert_eq!(linear_closed(&[0, 2]), None);
        assert!(!requires_coded(&[1, 79, 2]));
        assert_eq!(linear_closed(&[1, 79, 2]), None);
        assert!(requires_coded(&[1, 3, 3]));
        assert_eq!(linear_closed(&[1, 3, 3]), None);
        assert_eq!(linear_closed(&[]), Some(false));
        assert_eq!(linear_closed(&[1]), Some(false));
        assert_eq!(linear_closed(&[1, 2, 79]), Some(true));
    }
}
