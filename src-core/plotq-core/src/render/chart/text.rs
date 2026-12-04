//! Persistent `ChartLayout` to text-primitive adapter.
//!
//! Stable chart identities keep their shaped handles and label slots. A
//! placement-only frame clones `Arc<ShapedText>` handles; content and style
//! changes refresh only the affected label generation.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::Arc;

use crate::render::primitives::text::{
    AxisTextPlacement, ClipRect, NamedLabelPlacement, RegistryError, TextBatchRequest, TextLabelId,
    TextLabelRegistry, TickHorizontalAlign, TickLabelPlacement, TickVerticalAlign,
};
use crate::solve::axes::{
    AxisName, ChartAxisLayout, ChartLayout, HorizontalAlign, TickKey, VerticalAlign,
};
use crate::text::{ShapedText, TextError, TextService, TextStyle};

/// Text style plus authored sRGB colour for one chart-label family.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChartTextStyle {
    /// Shape and font configuration.
    pub text: TextStyle,
    /// Authored straight sRGB bytes.
    pub color: [u8; 4],
}

/// Styles consumed by [`ChartTextAdapter`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChartTextStyles {
    /// Major tick labels and formatter offset text.
    pub tick: ChartTextStyle,
    /// X/Y axis names.
    pub axis_name: ChartTextStyle,
    /// Chart title.
    pub title: ChartTextStyle,
}

/// Failure while adapting a solved chart to a text batch.
#[derive(Debug, Clone, PartialEq)]
pub enum ChartTextError {
    /// CPU shaping or font lookup failed.
    Text(TextError),
    /// Stable label identity bookkeeping failed.
    Registry(RegistryError),
}

impl fmt::Display for ChartTextError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Text(error) => write!(f, "chart text shaping failed: {error}"),
            Self::Registry(error) => write!(f, "chart text identity failed: {error}"),
        }
    }
}

impl std::error::Error for ChartTextError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Text(error) => Some(error),
            Self::Registry(error) => Some(error),
        }
    }
}

impl From<TextError> for ChartTextError {
    fn from(error: TextError) -> Self {
        Self::Text(error)
    }
}

impl From<RegistryError> for ChartTextError {
    fn from(error: RegistryError) -> Self {
        Self::Registry(error)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum ChartLabelKey {
    Tick(TickKey),
    AxisName(AxisName),
    OffsetText(AxisName),
    Title,
}

#[derive(Debug, Clone)]
struct ResidentLabel {
    id: TextLabelId,
    content: String,
    style: TextStyle,
    shaped: Arc<ShapedText>,
}

/// Persistent adapter between C05 chart products and C06 text requests.
#[derive(Debug, Default)]
pub struct ChartTextAdapter {
    registry: TextLabelRegistry,
    labels: HashMap<ChartLabelKey, ResidentLabel>,
}

impl ChartTextAdapter {
    /// Create an empty adapter.
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of live label identities.
    pub fn resident_labels(&self) -> usize {
        self.labels.len()
    }

    /// Live label identities in slot order, for frame-to-frame comparison.
    ///
    /// A placement-only frame returns the same ids in the same order; a
    /// content or style change replaces exactly the affected ids.
    pub fn resident_ids(&self) -> Vec<TextLabelId> {
        let mut ids: Vec<TextLabelId> = self.labels.values().map(|label| label.id).collect();
        ids.sort_unstable_by_key(|id| (id.slot, id.generation));
        ids
    }

    /// Convert one solved chart into an ordered text batch.
    ///
    /// Every furniture piece with content — tick labels, both axis names,
    /// the title and both formatter offset slots — resolves through the same
    /// identity pipeline, so content and style changes refresh only the
    /// affected label generation.
    pub fn prepare(
        &mut self,
        layout: &ChartLayout,
        service: &mut TextService,
        styles: ChartTextStyles,
        target_width_px: u32,
        target_height_px: u32,
    ) -> Result<TextBatchRequest, ChartTextError> {
        let mut active = HashSet::new();
        let mut placement = AxisTextPlacement::default();
        let mut painter_rank = 0_u32;
        self.append_axis(
            layout.x_axis(),
            service,
            styles,
            &mut active,
            &mut placement,
            &mut painter_rank,
        )?;
        self.append_axis(
            layout.y_axis(),
            service,
            styles,
            &mut active,
            &mut placement,
            &mut painter_rank,
        )?;

        let title = layout.title_slot();
        if !title.is_empty() {
            let key = ChartLabelKey::Title;
            let (id, shaped) = self.resolve(key, title.text(), styles.title.text, service)?;
            active.insert(key);
            placement.title = Some(NamedLabelPlacement {
                id,
                anchor_x_px: title.anchor_x_px(),
                anchor_y_px: title.anchor_y_px(),
                horizontal_align: TickHorizontalAlign::Center,
                vertical_align: TickVerticalAlign::Bottom,
                rotation_degrees: 0.0,
                shaped,
                color: styles.title.color,
                visible: true,
                clip: None,
                painter_rank,
            });
        }

        self.retire_absent(&active)?;
        Ok(placement.into_batch_request(target_width_px, target_height_px))
    }

    #[allow(clippy::too_many_arguments)]
    fn append_axis(
        &mut self,
        axis: &ChartAxisLayout,
        service: &mut TextService,
        styles: ChartTextStyles,
        active: &mut HashSet<ChartLabelKey>,
        placement: &mut AxisTextPlacement,
        painter_rank: &mut u32,
    ) -> Result<(), ChartTextError> {
        for tick in axis.drawable_ticks() {
            let key = ChartLabelKey::Tick(tick.identity());
            let (id, shaped) = self.resolve(key, tick.label(), styles.tick.text, service)?;
            active.insert(key);
            let anchor = tick.label_anchor();
            placement.tick_labels.push(TickLabelPlacement {
                id,
                anchor_x_px: anchor.x_px(),
                anchor_y_px: anchor.y_px(),
                horizontal_align: map_horizontal(tick.horizontal_align()),
                vertical_align: map_vertical(tick.vertical_align()),
                rotation_degrees: tick.rotation_degrees(),
                shaped,
                color: styles.tick.color,
                visible: true,
                clip: tick.clip().map(map_clip),
                painter_rank: *painter_rank,
            });
            *painter_rank = painter_rank.saturating_add(1);
        }

        let slot = axis.axis_name_slot();
        if !slot.is_empty() {
            let key = ChartLabelKey::AxisName(axis.axis());
            let (id, shaped) = self.resolve(key, slot.text(), styles.axis_name.text, service)?;
            active.insert(key);
            let named = NamedLabelPlacement {
                id,
                anchor_x_px: slot.anchor_x_px(),
                anchor_y_px: slot.anchor_y_px(),
                horizontal_align: TickHorizontalAlign::Center,
                vertical_align: TickVerticalAlign::Center,
                rotation_degrees: slot.rotation_degrees(),
                shaped,
                color: styles.axis_name.color,
                visible: true,
                clip: None,
                painter_rank: *painter_rank,
            };
            placement.axis_names.push(named);
            *painter_rank = painter_rank.saturating_add(1);
        }

        if let Some(offset) = axis.offset_text_slot() {
            let key = ChartLabelKey::OffsetText(axis.axis());
            let (id, shaped) = self.resolve(key, offset.text(), styles.tick.text, service)?;
            active.insert(key);
            let named = NamedLabelPlacement {
                id,
                anchor_x_px: offset.anchor_x_px(),
                anchor_y_px: offset.anchor_y_px(),
                horizontal_align: map_horizontal(offset.horizontal_align()),
                vertical_align: map_vertical(offset.vertical_align()),
                rotation_degrees: offset.rotation_degrees(),
                shaped,
                color: styles.tick.color,
                visible: offset.visible(),
                clip: None,
                painter_rank: *painter_rank,
            };
            placement.offset_texts.push(named);
            *painter_rank = painter_rank.saturating_add(1);
        }
        Ok(())
    }

    fn resolve(
        &mut self,
        key: ChartLabelKey,
        content: &str,
        style: TextStyle,
        service: &mut TextService,
    ) -> Result<(TextLabelId, Arc<ShapedText>), ChartTextError> {
        if let Some(resident) = self.labels.get(&key)
            && resident.content == content
            && resident.style == style
        {
            return Ok((resident.id, Arc::clone(&resident.shaped)));
        }

        let (shaped, _) = service.measure_handle(content, style)?;
        let id = match self.labels.get(&key) {
            Some(resident) => self.registry.refresh(resident.id)?,
            None => self.registry.allocate()?,
        };
        self.labels.insert(
            key,
            ResidentLabel {
                id,
                content: content.to_owned(),
                style,
                shaped: Arc::clone(&shaped),
            },
        );
        Ok((id, shaped))
    }

    fn retire_absent(&mut self, active: &HashSet<ChartLabelKey>) -> Result<(), ChartTextError> {
        let retired: Vec<_> = self
            .labels
            .keys()
            .filter(|key| !active.contains(key))
            .copied()
            .collect();
        for key in retired {
            if let Some(label) = self.labels.remove(&key) {
                self.registry.retire(label.id)?;
            }
        }
        Ok(())
    }
}

fn map_horizontal(value: HorizontalAlign) -> TickHorizontalAlign {
    match value {
        HorizontalAlign::Left => TickHorizontalAlign::Left,
        HorizontalAlign::Center => TickHorizontalAlign::Center,
        HorizontalAlign::Right => TickHorizontalAlign::Right,
    }
}

fn map_vertical(value: VerticalAlign) -> TickVerticalAlign {
    match value {
        VerticalAlign::Top => TickVerticalAlign::Top,
        VerticalAlign::Center => TickVerticalAlign::Center,
        VerticalAlign::CenterBaseline => TickVerticalAlign::CenterBaseline,
        VerticalAlign::Baseline => TickVerticalAlign::Baseline,
        VerticalAlign::Bottom => TickVerticalAlign::Bottom,
    }
}

fn map_clip(rect: crate::solve::axes::AxesRect) -> ClipRect {
    ClipRect {
        left_px: rect.left_px(),
        top_px: rect.top_px(),
        width_px: rect.width_px(),
        height_px: rect.height_px(),
    }
}
