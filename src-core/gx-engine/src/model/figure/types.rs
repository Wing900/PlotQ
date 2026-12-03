//! Identity and invalidation vocabulary shared by input models and planners.

/// Stable identity scoped to a Figure session. Reusing a slot increments generation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ViewId {
    /// Nonzero Figure-session identity allocated by the session owner.
    pub owner: u64,
    /// Registry slot, independent of painter order.
    pub slot: u32,
    /// Nonzero generation; exhaustion permanently prevents slot reuse.
    pub generation: u64,
}

/// Shared semantic owner, independent of any one view's lifetime.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SharedOwnerId(pub ViewId);

/// Explicit domain of a shared solver input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SharedKind {
    /// Shared range intent and data bounds.
    Range,
    /// Shared tick formatter declaration.
    Formatter,
    /// Cross-view axis alignment constraints.
    Alignment,
}

/// Kind is immutable for one registry generation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputKind {
    /// View input; visibility is a solver demand decision.
    View,
    /// Independently owned shared input.
    Shared(SharedKind),
}

/// Solver dependency domains; each has an independent input and consumed stamp.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Domain {
    /// Raw artist data.
    Data,
    /// Visual style.
    Style,
    /// Range intent or changed autoscale bounds.
    Range,
    /// Three-dimensional camera.
    Camera,
    /// Layout and text content.
    Layout,
    /// Font selection and metrics authority.
    Font,
    /// Object membership and ordering.
    Structure,
    /// Target size, DPI or generation.
    Target,
}

/// Explicit changed/consumed domains; no implicit data-to-range propagation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Domains(u8);

impl Domains {
    /// Every domain, used for new objects and deliberate full solving.
    pub const ALL: Self = Self(u8::MAX);
    /// No changed domains.
    pub const NONE: Self = Self(0);
    /// One dependency domain.
    pub const fn one(domain: Domain) -> Self {
        Self(1 << domain as usize)
    }
    /// Union of two domain sets.
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
    /// Whether this domain belongs to the set.
    pub const fn contains(self, domain: Domain) -> bool {
        self.0 & (1 << domain as usize) != 0
    }
    pub(super) fn has_index(self, index: usize) -> bool {
        self.0 & (1 << index) != 0
    }
    pub(super) fn insert_index(&mut self, index: usize) {
        self.0 |= 1 << index;
    }
}

/// Immutable per-domain stamp vector, scoped to the owning Figure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InputRevisions(pub(super) [u64; 8]);

impl InputRevisions {
    /// Input stamp for one domain.
    pub const fn get(self, domain: Domain) -> u64 {
        self.0[domain as usize]
    }
    pub(super) fn dirty(self, consumed: Self) -> Domains {
        let mut result = Domains::NONE;
        for index in 0..8 {
            if self.0[index] != consumed.0[index] {
                result.insert_index(index);
            }
        }
        result
    }
}

/// Invalid input transaction; errors leave the model unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FigureInputError {
    /// Session identities must be nonzero and budgets fit the slot representation.
    Configuration,
    /// Session was closed.
    Closed,
    /// Foreign owner, absent slot or obsolete generation.
    Identity(ViewId),
    /// Expected input revision does not match current input.
    Conflict,
    /// Explicit resident-object capacity reached.
    Capacity,
    /// Revision or slot generation cannot advance safely.
    Exhausted,
    /// Input allocation could not be reserved.
    Allocation,
    /// A replacement payload must declare at least one changed domain.
    EmptyChange,
    /// Snapshot is foreign or older than a frame already accepted.
    Snapshot,
    /// One owner appears more than once in the consumed set.
    DuplicateConsumption,
    /// One owner appears more than once in an atomic input batch.
    DuplicateUpdate,
    /// Scene primitive batch cannot produce complete owned input.
    SceneGeometry(super::scene_geometry::SceneGeometryError),
}

impl std::fmt::Display for FigureInputError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Figure input transaction: {self:?}")
    }
}
impl std::error::Error for FigureInputError {}
