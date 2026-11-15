//! The arms this experiment compares.
//!
//! Every arm runs the same product entry and the same input. An arm differs
//! only in the mechanism it selects, so a difference in `prepare_ns` is the
//! mechanism's own cost and nothing else.
//!
//! | arm | product switches | mechanism |
//! |-----|------------------|-----------|
//! | `c0` | merge points on, skip legacy on | frozen U3 control |
//! | `e0` | same as `c0` | control with the prepare split recorded |
//! | `e1` | same as `c0` | slot and generation index (not landed yet) |
//!
//! `c0` and `e0` run the identical product path. `e0` exists so the split can
//! be read without comparing it against a different frame. `e1` refuses to run
//! until the index exists, so the experiment cannot report a mechanism it did
//! not execute.

/// One measured route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arm {
    /// Frozen U3 control: merged points, legacy writes dropped for batches.
    C0,
    /// The control with the observation-only prepare split.
    E0,
    /// Slot and generation index replacing the per-line hash lookup.
    E1,
    /// The same switches as c0 with the fused batch loop turned off.
    E2,
}

impl Arm {
    /// Parse one CLI value.
    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "c0" => Ok(Self::C0),
            "e0" => Ok(Self::E0),
            "e1" => Ok(Self::E1),
            "e2" => Ok(Self::E2),
            other => Err(format!("unknown arm `{other}`; expected c0, e0 or e1")),
        }
    }

    /// Stable label for reports and file names.
    pub fn label(self) -> &'static str {
        match self {
            Self::C0 => "c0",
            Self::E0 => "e0",
            Self::E1 => "e1",
            Self::E2 => "e2",
        }
    }

    /// Every arm, in report order.
    pub fn all() -> [Self; 4] {
        [Self::C0, Self::E0, Self::E1, Self::E2]
    }

    /// Whether this arm asks the arena to merge point writes.
    pub fn merge_points(self) -> bool {
        true
    }

    /// Whether this arm drops per-artist writes a batch replaces.
    pub fn skip_legacy(self) -> bool {
        true
    }
    /// Whether the fused batch loop owns the short-line support range.
    pub fn fuse_batch(self) -> bool {
        !matches!(self, Self::E2)
    }

    /// What this arm changes, for the report.
    pub fn description(self) -> &'static str {
        match self {
            Self::C0 => "control: frozen U3, merged points and legacy skip",
            Self::E0 => "control plus the observation-only prepare split",
            Self::E1 => "slot and generation index",
            Self::E2 => "per-line prepare with the same arena and instancing switches",
        }
    }

    /// Whether the product path can run this arm today.
    pub fn is_implemented(self) -> bool {
        matches!(self, Self::C0 | Self::E0 | Self::E2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_arm_label_round_trips() {
        for arm in Arm::all() {
            assert_eq!(Arm::parse(arm.label()), Ok(arm));
        }
    }

    #[test]
    fn the_control_and_the_probe_share_the_product_switches() {
        assert_eq!(Arm::C0.merge_points(), Arm::E0.merge_points());
        assert_eq!(Arm::C0.skip_legacy(), Arm::E0.skip_legacy());
    }

    #[test]
    fn an_unlanded_mechanism_is_not_implemented() {
        assert!(Arm::C0.is_implemented());
        assert!(Arm::E0.is_implemented());
        assert!(!Arm::E1.is_implemented());
    }
}
