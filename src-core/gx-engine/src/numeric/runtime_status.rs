//! One conversion from the checked native runtime status ABI.
use super::diagnostics::ErrorFlags;

pub(super) fn flags(status: matplotlib_gx_numeric_runtime::Status) -> ErrorFlags {
    [
        ErrorFlags::DIVIDE,
        ErrorFlags::OVERFLOW,
        ErrorFlags::UNDERFLOW,
        ErrorFlags::INVALID,
    ]
    .into_iter()
    .filter(|flag| status.bits() & flag.bits() != 0)
    .fold(ErrorFlags::NONE, ErrorFlags::union)
}
