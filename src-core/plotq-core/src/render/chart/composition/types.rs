//! Borrowed snapshot and validated linear pass-plan contracts.

/// Stable identity, scoped to a Figure session. Slot reuse increments generation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ViewId {
    /// Nonzero Figure-session identity, allocated by the caller.
    pub owner: u64,
    /// Registry slot; unrelated to painter position.
    pub slot: u32,
    /// Nonzero slot generation; the registry must reject generation exhaustion.
    pub generation: u64,
}

/// Supported adapter category; new categories require an explicit adapter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewKind {
    /// Rectilinear view.
    Cartesian2d,
    /// Standard three-dimensional view with an independent camera/depth epoch.
    Scene3d,
}

/// Registry authority including hidden, animated and clipped live views.
#[derive(Clone, Copy, Debug)]
pub struct LiveView {
    /// Current identity for this registry slot.
    pub id: ViewId,
    /// Adapter type bound to the identity.
    pub kind: ViewKind,
}

/// Unclipped top-left physical-pixel viewport. Clipping never changes projection.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhysicalRect {
    /// Horizontal position.
    pub x: f64,
    /// Vertical position.
    pub y: f64,
    /// Nonnegative extent.
    pub width: f64,
    /// Nonnegative extent.
    pub height: f64,
}

/// Native payload references; owned by adapters, never copied by the planner.
#[derive(Debug)]
pub enum ViewContent<'a, C2, C3> {
    /// Two-dimensional transforms and ordered draw items.
    Cartesian2d(&'a C2),
    /// Camera, depth policy and ordered native scene items.
    Scene3d(&'a C3),
}

impl<C2, C3> ViewContent<'_, C2, C3> {
    /// Adapter category for registry validation.
    pub fn kind(&self) -> ViewKind {
        match self {
            Self::Cartesian2d(_) => ViewKind::Cartesian2d,
            Self::Scene3d(_) => ViewKind::Scene3d,
        }
    }
}

/// One active view; hidden views remain solely in the live registry.
#[derive(Debug)]
pub struct ViewSnapshot<'a, C2, C3> {
    /// Stable registry identity.
    pub id: ViewId,
    /// Unclipped physical viewport.
    pub viewport: PhysicalRect,
    /// Independent content clip; decorations may use a different clip.
    pub clip: PhysicalRect,
    /// Borrowed typed adapter output.
    pub content: ViewContent<'a, C2, C3>,
}

/// Figure painter order, already resolved by the frontend with stable zorder.
#[derive(Clone, Copy, Debug)]
pub enum FigureNode {
    /// Exactly one occurrence for each active view.
    View(ViewId),
    /// Index into the Figure-owned decoration payloads; may repeat.
    Decoration(usize),
}

/// Explicit resource limits, supplied from the session/device policy.
#[derive(Clone, Copy, Debug)]
pub struct PlanBudget {
    /// Maximum live registry entries, including hidden views.
    pub live_views: usize,
    /// Maximum ordered nodes.
    pub nodes: usize,
    /// Maximum physical dimension supported by the consumer.
    pub target_dimension: u32,
    /// Maximum target pixels allowed by memory policy.
    pub target_pixels: u64,
}

/// Initial composition contract: Figure's existing sRGB attachment path.
/// Backends must verify format, blend and presentation compatibility explicitly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompositionColor {
    /// Rgba8UnormSrgb with the existing Figure blending convention.
    FigureSrgb,
}

/// Immutable target identity; resize invalidates the previous generation.
#[derive(Clone, Copy, Debug)]
pub struct CompositionTarget {
    /// Nonzero target generation.
    pub generation: u64,
    /// Physical width and height, both positive.
    pub size: [u32; 2],
    /// Explicit attachment contract.
    pub color: CompositionColor,
    /// Supported sample counts are one and four.
    pub samples: u32,
}

/// Complete borrowed input; compilation cannot mutate any resident resources.
pub struct FigureComposition<'a, C2, C3, D> {
    /// Protocol version, currently one.
    pub schema_version: u32,
    /// Nonzero Figure-session owner.
    pub owner: u64,
    /// Revision to publish only after a backend accepts the entire frame.
    pub revision: u64,
    /// Normalized opaque Figure clear color, matching the current Figure route.
    pub background: [f64; 4],
    /// Target generation and physical/color contract.
    pub target: CompositionTarget,
    /// Authoritative registry, independent of active drawing.
    pub live: &'a [LiveView],
    /// Active view snapshots.
    pub views: &'a [ViewSnapshot<'a, C2, C3>],
    /// Figure-level decoration payloads.
    pub decorations: &'a [D],
    /// Stable painter order across all adapter categories.
    pub order: &'a [FigureNode],
}

/// Validated operation. Color is loaded for every view after the Figure clear.
#[derive(Debug)]
pub enum PlanStep<'a, C2, C3, D> {
    /// Every active view retains its painter position, including empty content
    /// clips: decorations can have their own clips outside the content viewport.
    View {
        /// Validated source; viewport remains unclipped.
        snapshot: &'a ViewSnapshot<'a, C2, C3>,
        /// Target-clipped content scissor; None skips content encoding while
        /// allowing independently clipped decorations to retain painter order.
        scissor: Option<[u32; 4]>,
        /// Some starts a new independent depth epoch for this 3D view.
        depth_epoch: Option<usize>,
    },
    /// Preserve exact Figure decoration ordering and payload identity.
    Decoration(&'a D),
}

/// Validated metadata, consumed by one backend-owned frame transaction.
/// This is a plan, not proof of GPU preparation, submission or publication.
#[derive(Debug)]
pub struct FramePlan<'a, C2, C3, D> {
    /// Figure-session owner validated with every referenced view.
    pub(super) owner: u64,
    /// Target contract validated against the supplied budget.
    pub(super) target: CompositionTarget,
    /// Candidate scene revision; compilation does not publish it.
    pub(super) revision: u64,
    pub(super) background: [f64; 4],
    /// Linear painter sequence; never grouped by primitive/category.
    pub(super) steps: Vec<PlanStep<'a, C2, C3, D>>,
    /// Number of independent 3D depth epochs actually encoded.
    pub(super) depth_epochs: usize,
}

impl<'a, C2, C3, D> FramePlan<'a, C2, C3, D> {
    /// Figure-session identity; consumers must match their resident owner.
    pub fn owner(&self) -> u64 {
        self.owner
    }
    /// Validated target contract; consumers must match the actual target.
    pub fn target(&self) -> CompositionTarget {
        self.target
    }
    /// Candidate revision to publish only after successful submission.
    pub fn revision(&self) -> u64 {
        self.revision
    }
    /// Figure clear color; exactly one color clear precedes all steps.
    pub fn background(&self) -> [f64; 4] {
        self.background
    }
    /// Ordered operations. Consumers must Load color between views and perform
    /// final resolve, single submit and optional present after the last step.
    pub fn steps(&self) -> &[PlanStep<'a, C2, C3, D>] {
        &self.steps
    }
    /// Number of independent scene depth epochs in the ordered sequence.
    pub fn depth_epochs(&self) -> usize {
        self.depth_epochs
    }
}

/// Failure before backend staging; includes the relevant source identity/index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompositionError {
    /// Unsupported protocol version.
    Schema(u32),
    /// Invalid owner, target generation, size, sample count or target budget.
    Target,
    /// Non-finite, unnormalized or nonopaque initial Figure clear color.
    Background,
    /// A supplied collection exceeds an explicit capacity policy.
    Budget,
    /// Cannot reserve metadata memory; no partially valid plan is returned.
    Allocation,
    /// Foreign owner or reserved zero generation.
    Identity(ViewId),
    /// Multiple registry entries occupy one slot.
    DuplicateSlot(u32),
    /// Active view absent from the live registry, or stale generation.
    Stale(ViewId),
    /// Adapter category differs from the registry entry.
    Kind(ViewId),
    /// Active snapshot identity repeated.
    DuplicateView(ViewId),
    /// Invalid viewport or clip (non-finite, negative or overflowed extent).
    Rect(ViewId),
    /// Painter node references an inactive view.
    Reference(ViewId),
    /// A view occurs repeatedly in painter order.
    DuplicateNode(ViewId),
    /// Active view has no painter node.
    MissingNode(ViewId),
    /// Decoration payload index is out of range.
    Decoration(usize),
}

impl std::fmt::Display for CompositionError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Figure composition: {self:?}")
    }
}

impl std::error::Error for CompositionError {}
