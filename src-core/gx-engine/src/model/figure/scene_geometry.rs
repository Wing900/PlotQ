//! Device-independent owned scene primitives and atomic partial data receipt.
use super::{Domain, Domains};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

/// End-cap declaration shared by scene input and render adapters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneLineCap {
    /// End at the endpoint.
    Butt,
    /// Circular endpoint.
    Round,
    /// Extend by half the stroke width.
    Square,
}

/// Join declaration shared by scene input and render adapters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneLineJoin {
    /// Intersect adjacent edges.
    Miter,
    /// Circular corner.
    Round,
    /// Cut the corner.
    Bevel,
}

/// Immutable visual intent for a scene line, in physical pixels.
#[derive(Clone, Copy, Debug)]
pub struct SceneLineStyle {
    /// Physical line width.
    pub width: f32,
    /// Opaque RGBA channels.
    pub color: [f32; 4],
    /// Endpoint shape.
    pub cap: SceneLineCap,
    /// Corner shape.
    pub join: SceneLineJoin,
}

fn color_eq(a: [f32; 4], b: [f32; 4]) -> bool {
    a.into_iter()
        .zip(b)
        .all(|(a, b)| a.to_bits() == b.to_bits())
}

impl SceneLineStyle {
    fn same_input(self, other: Self) -> bool {
        self.width.to_bits() == other.width.to_bits()
            && color_eq(self.color, other.color)
            && self.cap == other.cap
            && self.join == other.join
    }
}

/// Complete native primitive input. Clones share all coordinate/index storage.
#[derive(Clone, Debug)]
pub enum ScenePrimitive {
    /// Owned polyline, with nonfinite separators interpreted by the renderer.
    Line {
        /// Source coordinates.
        xyz: Arc<[[f64; 3]]>,
        /// Visual intent.
        style: SceneLineStyle,
    },
    /// Uniform opaque circles.
    Scatter {
        /// Source coordinates.
        xyz: Arc<[[f64; 3]]>,
        /// Opaque RGBA channels.
        color: [f32; 4],
        /// Physical circle diameter.
        diameter: f32,
    },
    /// Uniform opaque indexed triangles.
    Mesh {
        /// Source coordinates.
        xyz: Arc<[[f64; 3]]>,
        /// Triangle-list indices.
        indices: Arc<[u32]>,
        /// Opaque RGBA channels.
        color: [f32; 4],
    },
}

impl ScenePrimitive {
    fn changes_from(&self, old: &Self) -> Domains {
        let (data, style) = match (self, old) {
            (Self::Line { xyz: a, style: s }, Self::Line { xyz: b, style: t }) => {
                (!Arc::ptr_eq(a, b), !s.same_input(*t))
            }
            (
                Self::Scatter {
                    xyz: a,
                    color: s,
                    diameter: d,
                },
                Self::Scatter {
                    xyz: b,
                    color: t,
                    diameter: e,
                },
            ) => (
                !Arc::ptr_eq(a, b),
                !color_eq(*s, *t) || d.to_bits() != e.to_bits(),
            ),
            (
                Self::Mesh {
                    xyz: a,
                    indices: i,
                    color: s,
                },
                Self::Mesh {
                    xyz: b,
                    indices: j,
                    color: t,
                },
            ) => (!Arc::ptr_eq(a, b) || !Arc::ptr_eq(i, j), !color_eq(*s, *t)),
            _ => (true, true),
        };
        let mut changed = Domains::NONE;
        if data {
            changed = changed.union(Domains::one(Domain::Data));
        }
        if style {
            changed = changed.union(Domains::one(Domain::Style));
        }
        changed
    }
}

/// Input update for one scene-local identity; coordinate omission is line-only.
pub enum ScenePrimitiveUpdate {
    /// Complete native replacement.
    Replace(Arc<ScenePrimitive>),
    /// Keep the line's received coordinates while replacing visual intent.
    LineStyle(SceneLineStyle),
}

/// Complete active order plus explicitly changed primitives.
pub struct SceneGeometryUpdate {
    /// Active painter order; absent objects release their input storage.
    pub active: Vec<u64>,
    /// Each changed identity occurs exactly once and belongs to the active set.
    pub changes: Vec<(u64, ScenePrimitiveUpdate)>,
}

/// Invalid receipt leaves all Figure inputs unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneGeometryError {
    /// Allocation of metadata failed.
    Allocation,
    /// Identity occurs more than once in one active/change list.
    Duplicate(u64),
    /// A changed identity is absent from the active list.
    Inactive(u64),
    /// Active identity has no previous input or replacement.
    Missing(u64),
    /// A style-only update refers to a non-line or absent object.
    MissingLine(u64),
}

/// Persistent scene input; empty updates do not copy coordinates or advance stamps.
#[derive(Clone, Debug)]
pub struct SceneGeometryInput {
    active: Arc<[u64]>,
    objects: HashMap<u64, Arc<ScenePrimitive>>,
}

impl SceneGeometryInput {
    /// Active painter order, excluding generated native axes.
    pub fn active(&self) -> &[u64] {
        &self.active
    }

    /// Read one owned primitive by scene-local identity.
    pub fn primitive(&self, id: u64) -> Option<&Arc<ScenePrimitive>> {
        self.objects.get(&id)
    }

    /// Build an immutable replacement. Publication belongs to FigureInputs.
    pub fn receive(
        previous: Option<&Arc<Self>>,
        update: SceneGeometryUpdate,
    ) -> Result<(Arc<Self>, Domains), SceneGeometryError> {
        let same_order = previous.is_some_and(|p| p.active.as_ref() == update.active);
        if same_order
            && update.changes.is_empty()
            && let Some(previous) = previous
        {
            return Ok((previous.clone(), Domains::NONE));
        }
        let mut active = HashSet::new();
        active
            .try_reserve(update.active.len())
            .map_err(|_| SceneGeometryError::Allocation)?;
        for &id in &update.active {
            if !active.insert(id) {
                return Err(SceneGeometryError::Duplicate(id));
            }
        }
        let mut seen = HashSet::new();
        seen.try_reserve(update.changes.len())
            .map_err(|_| SceneGeometryError::Allocation)?;
        let mut objects = HashMap::new();
        objects
            .try_reserve(update.active.len())
            .map_err(|_| SceneGeometryError::Allocation)?;
        let mut changed = if same_order {
            Domains::NONE
        } else {
            Domains::one(Domain::Structure)
        };
        if previous.is_none() {
            changed = changed
                .union(Domains::one(Domain::Data))
                .union(Domains::one(Domain::Style));
        }
        for (id, change) in update.changes {
            if !active.contains(&id) {
                return Err(SceneGeometryError::Inactive(id));
            }
            if !seen.insert(id) {
                return Err(SceneGeometryError::Duplicate(id));
            }
            let old = previous.and_then(|p| p.objects.get(&id));
            let input = match change {
                ScenePrimitiveUpdate::Replace(input) => input,
                ScenePrimitiveUpdate::LineStyle(style) => {
                    let Some(ScenePrimitive::Line { xyz, .. }) = old.map(Arc::as_ref) else {
                        return Err(SceneGeometryError::MissingLine(id));
                    };
                    Arc::new(ScenePrimitive::Line {
                        xyz: xyz.clone(),
                        style,
                    })
                }
            };
            let domains = old.map_or(
                Domains::one(Domain::Data).union(Domains::one(Domain::Style)),
                |old| input.changes_from(old),
            );
            changed = changed.union(domains);
            objects.insert(
                id,
                if domains == Domains::NONE {
                    old.cloned().unwrap_or(input)
                } else {
                    input
                },
            );
        }
        for &id in &update.active {
            if let std::collections::hash_map::Entry::Vacant(entry) = objects.entry(id) {
                let old = previous
                    .and_then(|p| p.objects.get(&id))
                    .ok_or(SceneGeometryError::Missing(id))?;
                entry.insert(old.clone());
            }
        }
        if changed == Domains::NONE
            && let Some(previous) = previous
        {
            return Ok((previous.clone(), changed));
        }
        Ok((
            Arc::new(Self {
                active: Arc::from(update.active),
                objects,
            }),
            changed,
        ))
    }
}
