//! Every fixed number this experiment uses.
//!
//! Nothing in this file adapts to the machine. A run that shortens the frame
//! count, drops a scene or raises the atlas budget because the device struggled
//! would measure a different experiment, so the values are `const` and the
//! manifest records them verbatim.

/// Target size. Same as the product benchmark so the images are comparable.
pub const WIDTH: u32 = 1600;
pub const HEIGHT: u32 = 1000;

/// Fixed MSAA state. The product benchmark runs with antialiasing off, and a
/// candidate compared against it must use the same sample count.
pub const SAMPLE_COUNT: u32 = 1;

/// Frames drawn before sampling starts, in every arm of every experiment.
pub const WARMUP_FRAMES: u32 = 120;
/// Sampled frames per arm per pair.
pub const SAMPLE_FRAMES: u32 = 300;
/// Paired runs, in AB / BA / AB order.
pub const PAIRS: usize = 3;
/// Samples a single arm contributes to one scene: three pairs, alternate order.
pub const SAMPLES_PER_ARM: usize = PAIRS * SAMPLE_FRAMES as usize;

/// Labels in the 5000-label scenes.
pub const LABELS: usize = 5000;

/// Per-label instance slots the product resident route reserves.
pub const INSTANCES_PER_LABEL: usize = 8;

/// (moved percent, glyph rows per label) points of the B movement table.
///
/// The row count is measured from the same label population D uses: two rows
/// per label for two-digit text.
pub const B_MOVE_ROWS: &[(u32, u64)] = &[(0, 2), (1, 2), (10, 2), (50, 2), (100, 2)];
/// Declared glyphs per label in the product benchmark header. Only used to
/// label records; the measured glyph count comes from the shaped text.
pub const DECLARED_GLYPHS_PER_LABEL: usize = 8;

/// Font size and DPI the B0-N5 scenes are generated with. Taken from
/// `gx_product_benchmark.rs`, not chosen here.
pub const SCENE_FONT_SIZE_PT: f64 = 9.0;
pub const SCENE_DPI: f64 = 96.0;

/// Seed for the generated oracle inputs.
pub const SEED: u64 = 0x4758_5434;
/// Generated finite oracle inputs, per the task's A3 clause.
pub const ORACLE_RANDOM_INPUTS: usize = 100_000;
/// Largest dispatch this experiment issues, in oracle rows.
pub const ORACLE_BATCH_ROWS: usize = 65_536;
/// Coordinate limit for the generated oracle inputs.
pub const ORACLE_COORD_LIMIT: f32 = 1_048_576.0;
/// Scale range for the generated oracle inputs.
pub const ORACLE_SCALE_MIN: f32 = 0.5;
pub const ORACLE_SCALE_MAX: f32 = 2.0;

/// Atlas budget: 16 MiB of R8 pixels, as the task fixes it.
pub const ATLAS_BUDGET_BYTES: u64 = 16 * 1024 * 1024;
/// Atlas starts at 1024x1024 and never grows past 4096x4096.
pub const ATLAS_INITIAL_EDGE: u32 = 1024;
pub const ATLAS_MAX_EDGE: u32 = 4096;

/// Glyph counts the capacity curves step through.
///
/// Chosen to cross the product's 64-operation upload ceiling (at 16 phases that
/// is 4 glyphs) and to reach the 16 MiB budget at ordinary bitmap sizes.
pub const CAPACITY_GLYPH_STEPS: &[u32] = &[16, 64, 256, 1024, 4096];

/// Lifecycle experiment atlas: 32 start, 256 cap, so a modest glyph set
/// provably triggers growth inside the fixed cap.
pub const LIFECYCLE_ATLAS_INITIAL: u32 = 32;
pub const LIFECYCLE_ATLAS_MAX: u32 = 256;

/// Update-cost curve change percentages, fixed before the run.
pub const UPDATE_PERCENTAGES: [u32; 7] = [0, 1, 5, 10, 25, 50, 100];

/// Capacity-pressure scenes: 5000 labels each.
pub const CAPACITY_LABELS: usize = 5000;
/// Capacity phase counts: one, four X phases, sixteen XY phases.
pub const CAPACITY_PHASES: [(&str, u32); 3] = [("1-phase", 1), ("4-phase", 4), ("16-phase", 16)];
/// Alternation rounds for the C4 working-set experiment.
pub const CAPACITY_ALTERNATION_FRAMES: u32 = 600;
pub const CAPACITY_ALTERNATION_ROUNDS: u32 = 3;

/// Streaming mode: at most this many submissions in flight.
pub const STREAMING_MAX_IN_FLIGHT: usize = 3;

/// Frames kept in flight by the lifecycle in-flight test.
pub const LIFECYCLE_IN_FLIGHT_FRAMES: usize = 3;

/// Point size ladder for the image matrix.
pub const IMAGE_FONT_SIZES_PT: [f64; 3] = [9.0, 12.0, 18.0];
/// DPI ladder for the image matrix.
pub const IMAGE_DPIS: [f64; 2] = [96.0, 120.0];

/// The scene list, in the order the product benchmark runs them.
pub const SCENES: [&str; 7] = ["b0", "b1", "b2", "b3", "b4", "b5", "n5"];

/// Frame index at which B5 takes new text: every eighth frame, as the product
/// benchmark does.
pub const B5_RELABEL_PERIOD: u32 = 8;
/// Fraction of labels B5 relabels, expressed as `index % 10 == 0`.
pub const B5_RELABEL_MODULUS: usize = 10;
