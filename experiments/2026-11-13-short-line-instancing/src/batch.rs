//! Support classification and painter-order command planning.
//!
//! Three classes, in the order the product must decide them:
//!
//! - `Instanced`: a two-point, finite, distinct, Butt-capped solid line with a
//!   positive width and straight alpha in `[0, 1]`. The instanced route draws it.
//! - `Legacy`: outside the instanced slice but inside the ordered MSAA depth
//!   route. The depth route accepts any polyline, any cap and any join, so a
//!   longer polyline, a square/round cap or a zero-length line lands here. The
//!   frame stays admitted; the artist is rendered at its painter position by the
//!   control path.
//! - `FrameReject`: outside the depth route entirely. Dash is the only
//!   per-artist case: the depth route has no dash pipeline, so the whole frame
//!   must fall back to the composite route or fail. A rejected artist is never
//!   dropped from a frame that still reports success.
//!
//! The command stream is the point of this module. `plan_commands` walks the
//! full painter order and emits `Batch` and `Legacy` commands in that order, so
//! an unsupported artist truncates the current batch, renders in place, and the
//! next batch starts after it. Instance indices stay dense across both classes.

use matplotlib_gx_core::draw::clip::ClipRect;
use matplotlib_gx_core::model::Line2D;
use matplotlib_gx_core::render::primitives::stroke::LineCap;

use crate::workload::Artist;

/// Highest painter rank the depth route admits.
pub const RANK_LIMIT: usize = 65_536;

/// Whether one artist can use the instanced route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Support {
    /// Inside the first instanced slice.
    Instanced,
    /// Outside the instanced slice, inside the ordered MSAA depth route. The
    /// string is the stable reason.
    Legacy(&'static str),
    /// Outside the depth route; the whole frame must fall back or fail.
    FrameReject(&'static str),
}

impl Support {
    /// Stable label for result rows.
    pub fn label(self) -> &'static str {
        match self {
            Self::Instanced => "instanced",
            Self::Legacy(_) => "legacy",
            Self::FrameReject(_) => "frame-reject",
        }
    }

    /// Stable reason string, or `None` for an instanced artist.
    pub fn reason(self) -> Option<&'static str> {
        match self {
            Self::Instanced => None,
            Self::Legacy(reason) | Self::FrameReject(reason) => Some(reason),
        }
    }
}

/// One contiguous instance range sharing a scissor state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Batch {
    /// First instance index, inclusive.
    pub start: u32,
    /// Last instance index, exclusive.
    pub end: u32,
    /// Clip rectangle applied to the whole batch.
    pub clip: Option<ClipRect>,
}

/// One artist rendered outside the instanced slice at its painter position.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Legacy {
    /// First instance index, inclusive.
    pub start: u32,
    /// Last instance index, exclusive.
    pub end: u32,
    /// Clip rectangle applied to the whole command.
    pub clip: Option<ClipRect>,
    /// Painter rank of the source artist.
    pub rank: u32,
    /// Why the artist left the instanced slice.
    pub reason: &'static str,
}

/// One ordered painter command.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Command {
    /// A contiguous instanced range.
    Batch(Batch),
    /// One artist outside the instanced slice, rendered in place.
    Legacy(Legacy),
}

impl Command {
    /// Instance range of this command.
    pub fn range(&self) -> (u32, u32) {
        match self {
            Self::Batch(batch) => (batch.start, batch.end),
            Self::Legacy(legacy) => (legacy.start, legacy.end),
        }
    }

    /// Clip rectangle of this command.
    pub fn clip(&self) -> Option<ClipRect> {
        match self {
            Self::Batch(batch) => batch.clip,
            Self::Legacy(legacy) => legacy.clip,
        }
    }
}

/// One artist in painter order, already classified and assigned its instance
/// range.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Slot {
    /// Which route renders the artist.
    pub class: SlotClass,
    /// First instance index, inclusive.
    pub start: u32,
    /// Last instance index, exclusive.
    pub end: u32,
    /// Clip rectangle.
    pub clip: Option<ClipRect>,
    /// Painter rank across the whole frame.
    pub rank: u32,
}

/// Route chosen for one painter slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotClass {
    /// The instanced route.
    Instanced,
    /// The control path, outside the instanced slice.
    Legacy(&'static str),
}

/// Classify one artist against the instanced slice and the depth route.
///
/// The order is fixed so the reason string is stable across runs. Dash is the
/// only per-artist frame rejection: the depth route refuses the whole frame when
/// any request carries a dash pattern.
pub fn support_of(line: &Line2D, artist: &Artist) -> Support {
    if artist.dash.is_some() {
        return Support::FrameReject("dash");
    }
    let points = line.data().points();
    if points.len() != 2 {
        return Support::Legacy("point_count");
    }
    if !points
        .iter()
        .all(|point| point[0].is_finite() && point[1].is_finite())
    {
        return Support::Legacy("non_finite");
    }
    if points[0] == points[1] {
        return Support::Legacy("zero_length");
    }
    if artist.cap != LineCap::Butt {
        return Support::Legacy("cap");
    }
    let style = line.style();
    if !(0.0..=1.0).contains(&style.color[3]) {
        return Support::Legacy("alpha");
    }
    if !(style.width_points > 0.0) {
        return Support::Legacy("width");
    }
    Support::Instanced
}

/// Walk the painter order and emit `Batch` and `Legacy` commands in that order.
///
/// `slots` is the full painter order. A `Legacy` slot flushes the open batch and
/// occupies its own command, so no batch ever spans an unsupported artist. When
/// `merge` is false every instanced slot becomes its own batch, which is the
/// `e1` arm; when true, adjacent instanced slots sharing a clip merge, which is
/// the `e2` arm.
pub fn plan_commands(slots: &[Slot], merge: bool) -> Vec<Command> {
    let mut commands: Vec<Command> = Vec::new();
    let mut open: Option<Batch> = None;
    for slot in slots {
        match slot.class {
            SlotClass::Instanced => {
                if merge {
                    if let Some(batch) = open.as_mut() {
                        if batch.clip == slot.clip && batch.end == slot.start {
                            batch.end = slot.end;
                            continue;
                        }
                    }
                }
                if let Some(batch) = open.take() {
                    commands.push(Command::Batch(batch));
                }
                open = Some(Batch {
                    start: slot.start,
                    end: slot.end,
                    clip: slot.clip,
                });
            }
            SlotClass::Legacy(reason) => {
                if let Some(batch) = open.take() {
                    commands.push(Command::Batch(batch));
                }
                commands.push(Command::Legacy(Legacy {
                    start: slot.start,
                    end: slot.end,
                    clip: slot.clip,
                    rank: slot.rank,
                    reason,
                }));
            }
        }
    }
    if let Some(batch) = open {
        commands.push(Command::Batch(batch));
    }
    commands
}

#[cfg(test)]
mod tests {
    use super::{Batch, Command, Legacy, Slot, SlotClass, plan_commands};
    use matplotlib_gx_core::draw::clip::ClipRect;

    fn instanced(start: u32, clip: Option<ClipRect>) -> Slot {
        Slot {
            class: SlotClass::Instanced,
            start,
            end: start + 1,
            clip,
            rank: start,
        }
    }

    fn legacy(start: u32, end: u32, clip: Option<ClipRect>) -> Slot {
        Slot {
            class: SlotClass::Legacy("point_count"),
            start,
            end,
            clip,
            rank: start,
        }
    }

    #[test]
    fn no_clip_merges_into_one_batch() {
        let slots: Vec<Slot> = (0..5).map(|index| instanced(index, None)).collect();
        assert_eq!(
            plan_commands(&slots, true),
            vec![Command::Batch(Batch {
                start: 0,
                end: 5,
                clip: None
            })]
        );
    }

    #[test]
    fn a_clip_change_splits_the_batch() {
        let left = ClipRect::from_display_pixels(0.0, 0.0, 320.0, 480.0).expect("valid clip");
        let right = ClipRect::from_display_pixels(320.0, 0.0, 640.0, 480.0).expect("valid clip");
        let slots = vec![
            instanced(0, Some(left)),
            instanced(1, Some(left)),
            instanced(2, Some(right)),
            instanced(3, Some(right)),
        ];
        assert_eq!(
            plan_commands(&slots, true),
            vec![
                Command::Batch(Batch {
                    start: 0,
                    end: 2,
                    clip: Some(left)
                }),
                Command::Batch(Batch {
                    start: 2,
                    end: 4,
                    clip: Some(right)
                }),
            ]
        );
    }

    #[test]
    fn an_empty_slot_list_plans_no_commands() {
        assert!(plan_commands(&[], true).is_empty());
    }

    #[test]
    fn a_legacy_slot_truncates_the_batch_and_keeps_its_position() {
        let slots = vec![
            instanced(0, None),
            instanced(1, None),
            legacy(2, 4, None),
            instanced(4, None),
            instanced(5, None),
        ];
        assert_eq!(
            plan_commands(&slots, true),
            vec![
                Command::Batch(Batch {
                    start: 0,
                    end: 2,
                    clip: None
                }),
                Command::Legacy(Legacy {
                    start: 2,
                    end: 4,
                    clip: None,
                    rank: 2,
                    reason: "point_count",
                }),
                Command::Batch(Batch {
                    start: 4,
                    end: 6,
                    clip: None
                }),
            ]
        );
    }

    #[test]
    fn merge_off_keeps_one_batch_per_instanced_slot() {
        let slots = vec![instanced(0, None), instanced(1, None), instanced(2, None)];
        let commands = plan_commands(&slots, false);
        assert_eq!(commands.len(), 3);
        for (index, command) in commands.iter().enumerate() {
            let (start, end) = command.range();
            assert_eq!((start, end), (index as u32, index as u32 + 1));
        }
    }

    #[test]
    fn a_legacy_slot_alone_emits_no_batch() {
        let slots = vec![legacy(0, 2, None)];
        assert_eq!(
            plan_commands(&slots, true),
            vec![Command::Legacy(Legacy {
                start: 0,
                end: 2,
                clip: None,
                rank: 0,
                reason: "point_count",
            })]
        );
    }
}
