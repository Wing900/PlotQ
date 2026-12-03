"""Native solve, color and resource ABI with optional render/window features.

Owned line coordinates: native-endian float64 (N,2), copied in logical row order while
holding the GIL. No input pointer is retained. Snapshot arrays are independent
copies. Width uses points; RGBA is authored, straight sRGB. Callers must not
mutate an input concurrently from external native threads.

Owned line errors: shape/style/budget/conflict: ValueError; dtype/rank: TypeError; unknown IDs:
KeyError; closed: RuntimeError; out-of-range integers: OverflowError; allocation:
MemoryError. Import without NumPy raises ImportError. close/stats remain valid
after close, other operations reject it. IDs are scoped to one session.
Other resources document their own lifetime: coordinate staging can retain an
input owner, color restyling shares resident sources, and Figure text methods
share a single font authority. Internal factory-result protocols live in the
domain stub modules; they do not add importable names to the native extension.
"""
from collections.abc import Callable
from typing import Literal, NotRequired, TypedDict
import numpy as np
from numpy.typing import NDArray
from ._native_color import ColorTable as ColorTable, ScalarMapping as ScalarMapping
from ._native_geometry import RenderQuiver
from ._native_text import (
    CompositionOutput, MetricFont, ScientificOutput, TextLayoutOutput, TextMetrics,
    WrapGeometry,
)

class DateMonthWeekdayRule(TypedDict):
    kind: Literal['month_weekday']
    month: int
    week: int
    weekday: int
    at_seconds: int

class DateOrdinalRule(TypedDict):
    kind: Literal['day']
    number: int
    julian: bool
    at_seconds: int

class DateFixedTail(TypedDict):
    kind: Literal['fixed']
    offset: int

class DateAnnualTail(TypedDict):
    kind: Literal['annual']
    standard: int
    daylight: int
    start: DateMonthWeekdayRule | DateOrdinalRule
    end: DateMonthWeekdayRule | DateOrdinalRule

class DateZoneDeclaration(TypedDict):
    offsets: list[tuple[int, int, str]]
    before: int
    first_local: int
    transitions: list[tuple[int, int]]
    tail: DateFixedTail | DateAnnualTail

class DateLocaleNames(TypedDict):
    abbreviated_weekdays: list[str]
    weekdays: list[str]
    abbreviated_months: list[str]
    months: list[str]
    periods: list[str]

class DateLocaleDeclaration(DateLocaleNames):
    date: str
    time: str
    date_time: str
    long_date: str
    long_date_time: str

class DateLocaleMetadata(DateLocaleNames):
    probe_parts: list[list[int]]
    probe_outputs: list[list[str]]

class NativeDateLocale:
    """Immutable locale bytes, charset snapshot and compiled calendar templates."""
    def __init__(self, metadata: DateLocaleMetadata, ctype: str, time_code_page: int) -> None: ...
    def format(self, fields: list[int], pattern: str, utc_offset: int | None = None, zone_name: str | None = None, process_offset: str | None = None, process_name: str | None = None, usetex: bool = False) -> str: ...

class NativeDateInputs:
    """Immutable calendar input resource; caller owns revision and lifetime.

    Queries perform no host datetime/strftime call and retain no result cache.
    Locale resources preserve captured Windows byte encodings and Unicode.
    Public DateFormatter source activation and typed ordinal ingress remain pending.
    """
    def __init__(self, zone_declaration: DateZoneDeclaration, locale_declaration: DateLocaleDeclaration | NativeDateLocale, process_zones: list[tuple[str, str]], unknown_dst: bool = False) -> None: ...
    def format(self, ordinal: float, epoch: str, pattern: str, usetex: bool = False) -> str: ...
    def format_many(self, ordinals: list[float], epoch: str, pattern: str, usetex: bool = False) -> list[str]: ...

class RenderGridInfo(TypedDict):
    id: int
    revision: int
    rows: int
    columns: int
    cells: int
    rebuilds: int
    snap: bool
    closed: bool

class RenderGrid:
    """Private bulk grid; one native Fill handle per cell, no one-draw claim.

    Coordinates are native f64(H,W,2), colors native f64(0/1/cells,4).
    Snap affine (sx,sy,tx,ty) maps into top-left display pixels; rounding uses
    official floor(v+0.5). Source admission counts 16HW only; colors excluded.
    Transform changes rebuild from owned Rust coordinates, never Python arrays.
    """
    def __init__(self, fills: FillSession, coordinates: NDArray[np.float64], facecolors: NDArray[np.float64], snap_transform: tuple[float, float, float, float] | None = None) -> None: ...
    def sync(self, fills: FillSession, coordinates: NDArray[np.float64] | None = None, facecolors: NDArray[np.float64] | None = None, snap_transform: tuple[float, float, float, float] | None = None) -> None: ...
    def info(self) -> RenderGridInfo: ...
    def close(self, fills: FillSession) -> None: ...

class RenderPathInfo(TypedDict):
    id: int
    revision: int
    line_id: int | None
    fill_visible: bool
    rebuilds: int
    closed: bool

class RenderPath:
    """Private retained official codes; fill source admission counts 16N + code bytes.

    Scale is physical pixels per source unit. Curve error <= 0.1px, in addition
    to existing primitive encoding budgets. A larger absolute scale rebuilds
    geometry from Rust source. LineSession counts generated outline admission;
    those bytes are distinct from source coordinates accepted by FillSession.
    close requires the original authorities and remains idempotent.
    """
    def __init__(self, fills: FillSession, lines: LineSession, vertices: NDArray[np.float64], codes: NDArray[np.uint8] | None, scale: tuple[float, float], face: tuple[int, int, int, int], edge: tuple[float, float, float, float], width_points: float) -> None: ...
    def sync(self, fills: FillSession, lines: LineSession, scale: tuple[float, float], face: tuple[int, int, int, int], edge: tuple[float, float, float, float], width_points: float, vertices: NDArray[np.float64] | None = None, codes: NDArray[np.uint8] | None = None) -> None: ...
    def info(self) -> RenderPathInfo: ...
    def close(self, fills: FillSession, lines: LineSession) -> None: ...

class LineInfo(TypedDict):
    id: int
    revision: int
    data_revision: int
    style_revision: int
    point_count: int
    color: tuple[float, float, float, float]
    width_points: float
    visible: bool

class SessionStats(TypedDict):
    closed: bool
    live_lines: int
    live_points: int
    accepted_data_bytes: int

class LineSession:
    def __init__(self, max_lines: int | None = None, max_points: int | None = None) -> None: ...
    def create_line(self, xy: NDArray[np.float64], color: tuple[float, float, float, float] = (0., 0., 0., 1.), width_points: float = 1., visible: bool = True) -> int: ...
    def update_line(self, line_id: int, expected_revision: int, xy: NDArray[np.float64] | None = None, color: tuple[float, float, float, float] | None = None, width_points: float | None = None, visible: bool | None = None) -> LineInfo: ...
    def info(self, line_id: int) -> LineInfo: ...
    def snapshot(self, line_id: int) -> NDArray[np.float64]: ...
    def remove_line(self, line_id: int) -> bool: ...
    def close(self) -> None: ...
    def stats(self) -> SessionStats: ...

# Available in render wheels; scatter remains a compatibility feature alias.
# Private transport for uniform or vector-styled native marker collections.
# Colors are native straight sRGB8/alpha8 integer channels, size is points^2.
class CollectionInfo(TypedDict):
    id: int
    revision: int
    data_revision: int
    style_revision: int
    shape_revision: int
    point_count: int
    shape: Literal["o", "s", "^", "_", "|"]
    size: float
    dpi: float
    face: tuple[int, int, int, int]
    edge: tuple[int, int, int, int]
    linewidth: float

class CollectionStats(TypedDict):
    closed: bool
    live_collections: int
    live_points: int
    accepted_data_bytes: int

class CollectionSession:
    def select_markers(self, points: NDArray[np.float64], mode: str, parameters: object, affine: tuple[float, float, float, float, float, float], axes_size: tuple[float, float]) -> NDArray[np.float64]: ...
    def __init__(self, max_collections: int | None = None, max_points: int | None = None) -> None: ...
    def create_collection(self, xy: NDArray[np.float64], geometry: tuple[Literal["o", "s", "^", "_", "|"], float, float] = ("o", 36., 72.), face: tuple[int, int, int, int] = (0, 0, 0, 255), edge: tuple[int, int, int, int] | None = None, linewidth: float = 0., point_styles: tuple[NDArray[np.float64], NDArray[np.float64], NDArray[np.float64], NDArray[np.float64]] | None = None) -> int: ...
    def set_point_styles(self, collection_id: int, expected_revision: int, point_styles: tuple[NDArray[np.float64], NDArray[np.float64], NDArray[np.float64], NDArray[np.float64]], xy: NDArray[np.float64] | None = None) -> CollectionInfo: ...
    def set_offsets(self, collection_id: int, expected_revision: int, xy: NDArray[np.float64]) -> CollectionInfo: ...
    def set_style(self, collection_id: int, expected_revision: int, face: tuple[int, int, int, int], edge: tuple[int, int, int, int] | None = None, linewidth: float = 0.) -> CollectionInfo: ...
    def set_geometry(self, collection_id: int, expected_revision: int, shape: Literal["o", "s", "^", "_", "|"], size: float, dpi: float) -> CollectionInfo: ...
    def info(self, collection_id: int) -> CollectionInfo: ...
    def snapshot(self, collection_id: int) -> NDArray[np.float64]: ...
    def remove_collection(self, collection_id: int) -> bool: ...
    def close(self) -> None: ...
    def stats(self) -> CollectionStats: ...

# Private descriptors use bottom-left display-pixel EXTENTS (x0,y0,x1,y1),
# straight sRGB RGBA, typographic point widths/sizes and no retained Python refs.
class RectDescriptor(TypedDict):
    kind: Literal["rect"]
    bounds: tuple[float, float, float, float]
    color: tuple[float, float, float, float]
    clip: NotRequired[tuple[float, float, float, float] | None]

class LineDescriptor(TypedDict):
    kind: Literal["line"]
    id: int
    ranges: tuple[float, float, float, float]
    cap: Literal["butt", "round", "projecting"]
    join: Literal["miter", "round", "bevel"]
    dash: NotRequired[tuple[float, tuple[float, ...]]]
    clip: NotRequired[tuple[float, float, float, float] | None]

class StrokeDescriptor(TypedDict):
    kind: Literal["stroke"]
    xy: list[list[float]]
    color: tuple[float, float, float, float]
    width: float
    clip: NotRequired[tuple[float, float, float, float] | None]

class TextDescriptor(TypedDict):
    kind: Literal["text"]
    text: str
    position: tuple[float, float]
    size: float
    color: tuple[float, float, float, float]
    ha: Literal["left", "center", "right"]
    va: Literal["baseline", "bottom", "top", "center", "center_baseline"]
    angle: float
    clip: NotRequired[tuple[float, float, float, float] | None]

# Render includes native markers; session authority must be bound before marker frames.
class MarkerDescriptor(TypedDict):
    kind: Literal["marker"]
    id: int
    ranges: tuple[float, float, float, float]
    clip: NotRequired[tuple[float, float, float, float] | None]

class ImageConfig(TypedDict):
    origin: Literal['upper', 'lower']
    norm: tuple[float, float, bool]
    lut: NDArray[np.uint8]  # Straight RGBA, (N+3,4); native stores premultiplied.

class ImageInfo(TypedDict):
    id: int
    revision: int
    dims: tuple[int, int]
    data_revision: int
    storage_bytes: int

class ImageStats(TypedDict):
    closed: bool
    live_images: int
    live_bytes: int
    accepted_data_bytes: int

class ImageSession:
    def __init__(self, max_images: int | None = None, max_bytes: int | None = None) -> None: ...
    def create_image(self, data: NDArray, config: ImageConfig) -> int: ...
    def set_data(self, image_id: int, expected_revision: int, data: NDArray) -> ImageInfo: ...
    def set_style(self, image_id: int, expected_revision: int, config: ImageConfig) -> ImageInfo: ...
    def info(self, image_id: int) -> ImageInfo: ...
    def snapshot(self, image_id: int) -> NDArray: ...
    def remove_image(self, image_id: int) -> bool: ...
    def close(self) -> None: ...
    def stats(self) -> ImageStats: ...

class ImageDescriptor(TypedDict):
    kind: Literal['image']
    id: int
    ranges: tuple[float, float, float, float]
    extent: tuple[float, float, float, float]
    alpha: float
    clip: NotRequired[tuple[float, float, float, float] | None]

class FillInfo(TypedDict):
    id: int
    revision: int
    path_count: int

class FillSessionStats(TypedDict):
    closed: bool
    live_collections: int
    live_paths: int
    accepted_data_bytes: int

class FillSession:
    def create_quiver(self, lines: LineSession, source: dict, params: dict, appearance: dict) -> RenderQuiver: ...
    def __init__(self) -> None: ...
    def create_collection(self, paths: list[NDArray[np.float64]], color: tuple[int,int,int,int], *, allow_collapsed: bool = False) -> int: ...
    def set_paths(self, id: int, expected_revision: int, paths: list[NDArray[np.float64]], *, allow_collapsed: bool = False) -> FillInfo: ...
    def set_color(self, id: int, expected_revision: int, color: tuple[int,int,int,int]) -> FillInfo: ...
    def info(self, id: int) -> FillInfo: ...
    def remove_collection(self, id: int) -> bool: ...
    def close(self) -> None: ...
    def stats(self) -> FillSessionStats: ...

class FillDescriptor(TypedDict):
    kind: Literal['fill']
    id: int
    ranges: tuple[float,float,float,float]
    clip: NotRequired[tuple[float,float,float,float] | None]

class FrameDescription(TypedDict):
    items: list[RectDescriptor | LineDescriptor | StrokeDescriptor | TextDescriptor | MarkerDescriptor | ImageDescriptor | FillDescriptor]
    fills: NotRequired[FillSession]
    images: NotRequired[ImageSession]
    collections: NotRequired[CollectionSession]

class FrameReceipt(TypedDict):
    submitted: Literal[True]
    accepted_revision: int
    accepted_input_revision: int
    accepted_font_generation: int
    live_view_count: int
    active_view_count: int
    frame_count: int
    submissions: int
    command_buffers: int
    render_passes: int
    stroke_point_bytes: int
    stroke_points_scanned: int
    fill_geometry_bytes: NotRequired[int]
    fill_parameter_bytes: NotRequired[int]
    fill_draw_calls: NotRequired[int]
    image_matrix_bytes: NotRequired[int]
    image_lut_bytes: NotRequired[int]
    image_params_bytes: NotRequired[int]
    image_upload_bytes: NotRequired[int]
    image_draw_calls: NotRequired[int]
    marker_point_bytes: NotRequired[int]
    marker_points_scanned: NotRequired[int]
    marker_upload_bytes: NotRequired[int]
    marker_draw_calls: NotRequired[int]

class SkippedFrameReceipt(TypedDict):
    submitted: Literal[False]
    submissions: Literal[0]

class RendererStats(TypedDict):
    closed: bool
    frame_count: int
    readback_count: int
    has_valid_frame: bool
    width: int
    height: int
    sample_count: int | None
    antialiasing: str | None
    adapter: str | None
    backend: str | None
    resident_line_count: int
    resident_label_capacity: int
    resident_instance_capacity: int

# Available in CPU-only and render-enabled wheels.
class FigureSessionIdentity(TypedDict):
    owner: int
    input_revision: int
    accepted_input_revision: int | None

class FigureInputStatus(TypedDict):
    revisions: dict[str, int]
    pending: list[str]

class CameraQuery(TypedDict):
    matrix: list[list[float]]
    inverse_matrix: list[list[float]]
    view_basis: list[list[float]]

class AxisQuery(TypedDict):
    locations: list[float]
    labels: list[str]
    offset: str

class NativeFigureSession:
    """CPU Figure authority, confined to its creating Python thread.

    Renderers share this registry. Renderer close leaves a supplied session live;
    explicit session close invalidates its queries and all attached renderers.
    """
    def __init__(self) -> None: ...
    def update_camera_inputs(self, expected_revision: int, declarations: list[dict]) -> int: ...
    def identity(self) -> FigureSessionIdentity: ...
    def input_status(self, id: tuple[int, int, int]) -> FigureInputStatus: ...
    def transition_views(self, removed: list[tuple[int, int, int]], kinds: list[str]) -> list[tuple[int, int, int]]: ...
    def allocate_views(self, kinds: list[str]) -> list[tuple[int, int, int]]: ...
    def release_views(self, ids: list[tuple[int, int, int]]) -> None: ...
    def create_range_input(self, expected_revision: int, declaration: dict) -> tuple[int, int, int]: ...
    def update_range_input(self, expected_revision: int, id: tuple[int, int, int], declaration: dict) -> int: ...
    def update_range_data(self, expected_revision: int, declarations: list[dict]) -> int: ...
    def query_range_input(self, id: tuple[int, int, int]) -> dict: ...
    def query_camera(self, declaration: dict) -> CameraQuery: ...
    def query_standard_camera(self, declaration: dict) -> CameraQuery: ...
    def normalize_box_aspect(self, aspect: tuple[float, float, float] | None = None, zoom: float = 1.0, vertical_axis: int = 2) -> list[float]: ...
    def box_aspect_declaration(self, aspect: tuple[float, float, float] | None = None, zoom: float = 1.0, vertical_axis: int = 2) -> tuple[list[float], list[float]]: ...
    def query_navigation(self, declaration: dict) -> dict: ...
    def query_autoscale(self, declaration: dict) -> dict: ...
    def query_limits(self, declaration: dict) -> dict: ...
    def query_aspect(self, declaration: dict) -> dict: ...
    def query_axis(self, declaration: dict) -> AxisQuery: ...
    def query_tick_selection(self, declaration: dict) -> dict: ...
    # Available with the `text` feature; the session owns font resource lifetime.
    def query_axis_layout(self, declaration: dict) -> dict: ...
    def wrap_text(self, text: str, width: float, measure: Callable[[str], float]) -> str: ...
    def compose_text(self, description: dict) -> CompositionOutput: ...
    def configure_fonts(self, font_file: str, font_sha256: str) -> None: ...
    def configure_scientific_fonts(self, fonts: list[MetricFont]) -> None: ...
    def measure_text(self, text: str, size_points: float, dpi: float) -> TextMetrics: ...
    def declared_font_height(self, font: MetricFont, size_points: float, dpi: float) -> TextMetrics | None: ...
    def font_height_metrics(self, size_points: float, dpi: float) -> TextMetrics: ...
    def measure_scientific(self, text: str, size_points: float, dpi: float, family: str, quad_candidates: list[tuple[int, int]], fonts: dict | None = None) -> ScientificOutput: ...
    def layout_text(self, description: dict, dpi: float) -> TextLayoutOutput: ...
    def text_stats(self) -> dict: ...
    def close(self) -> None: ...

# Available only in wheels built with the Rust `render` feature.
class FigureRenderer:
    def draw_scene3d(self, description: dict) -> dict: ...
    def __init__(self, lines: LineSession, figure: NativeFigureSession | None = None) -> None: ...
    def bind_images(self, images: ImageSession) -> None: ...
    def bind_fills(self, fills: FillSession) -> None: ...
    # Available with the `render` feature; binding cannot be swapped.
    def bind_collections(self, collections: CollectionSession) -> None: ...
    def configure_target(self, width_px: int, height_px: int, dpi: float,
                         background: tuple[int, int, int, int],
                         font_file: str, font_sha256: str) -> None: ...
    def configure_scientific_fonts(self, fonts: list[MetricFont]) -> None: ...
    def measure_scientific(self, text: str, size_points: float, family: str,
                           quad_candidates: list[tuple[int, int]], fonts: dict | None = None) -> ScientificOutput: ...
    def font_height_metrics(self, size_points: float) -> TextMetrics: ...
    def layout_text(self, description: dict) -> TextLayoutOutput: ...
    def measure_text(self, text: str, size_points: float) -> TextMetrics: ...
    def draw_frame(self, lines: LineSession, description: FrameDescription) -> FrameReceipt | SkippedFrameReceipt: ...
    def draw_composition(self, lines: LineSession, description: dict) -> FrameReceipt | SkippedFrameReceipt: ...
    def transition_views(self, removed: list[tuple[int, int, int]], kinds: list[str]) -> list[tuple[int, int, int]]: ...
    def allocate_views(self, kinds: list[str]) -> list[tuple[int, int, int]]: ...
    def release_views(self, ids: list[tuple[int, int, int]]) -> None: ...
    def create_range_input(self, expected_revision: int, declaration: dict) -> tuple[int, int, int]: ...
    def update_range_input(self, expected_revision: int, id: tuple[int, int, int], declaration: dict) -> int: ...
    def update_range_data(self, expected_revision: int, declarations: list[dict]) -> int: ...
    def query_range_input(self, id: tuple[int, int, int]) -> dict: ...
    def composition_identity(self) -> dict: ...
    def readback_rgba(self) -> NDArray[np.uint8]: ...
    def stats(self) -> RendererStats: ...
    def close(self) -> None: ...
    # Window feature only. Target configuration must precede attachment.
    def attach_window(self, window: NativeWindow) -> None: ...

class NativeWindow:
    def id(self) -> int: ...
    def size(self) -> tuple[int, int, float]: ...
    def request_redraw(self) -> None: ...
    def set_visible(self, visible: bool) -> None: ...
    def set_title(self, title: str) -> None: ...
    def resize(self, width: int, height: int) -> None: ...

class WindowHost:
    def __init__(self) -> None: ...
    def create_window(self, title: str, width: int, height: int, callback: object) -> NativeWindow: ...
    def pump(self, callback: object, timeout_ms: int) -> None: ...

# Available with the `render` feature, matching the registered Rust exception.
class ImageProfileError(ValueError): ...


def ticker_query(declaration: dict) -> dict: ...

# Fresh float64 point output; matrix bottom row is ignored by affine semantics.
def affine_transform(points: NDArray[np.float64], trans: NDArray[np.float64] | None = None) -> NDArray[np.float64]: ...
def affine_rotation_coefficient(theta: object, cosine: bool) -> float: ...
def numeric_builtin_binary(left: object, right: object, name: Literal['add', 'multiply']) -> object: ...
def numeric_scalar_binary(left: NDArray, right: NDArray, operation: Literal['add', 'subtract', 'multiply'], *, integer_mode: Literal['absolute_guard', 'checked'] = 'absolute_guard', loop_mode: Literal['scalar', 'ufunc', 'python_complex'] = 'scalar', complex_mode: Literal['vector', 'baseline'] = 'vector') -> tuple[object, tuple[str, int, int]]: ...
def affine_rotate_matrix(matrix: object, a: float, b: float, x: tuple[object, object, object], y: tuple[object, object, object]) -> None: ...

# Available with the `text` feature. This function consumes geometry metadata.
def text_wrap_geometry(d: WrapGeometry) -> float: ...


def numeric_unary(data: NDArray, operation: Literal['exp2', 'sinh', 'arcsinh', 'log2', 'log10', 'log'], *, source_mode: Literal['system', 'numpy_fma32'] = 'system') -> tuple[NDArray, tuple[str, int, int]]: ...
def numeric_binary(left: NDArray, right: NDArray, dtype: Literal['float16', 'float32', 'float64'], operation: Literal['divide', 'multiply', 'add']) -> tuple[NDArray, tuple[str, int, int]]: ...
def numeric_weak_operand(value: float, dtype: Literal['float16', 'float32', 'float64']) -> tuple[float, tuple[str, int, int]]: ...

def numeric_cast(data: NDArray, dtype: Literal['float16', 'float32', 'float64'], scalar: bool = False) -> tuple[NDArray, tuple[str, int, int]]: ...

def numeric_mask(inputs: list[NDArray], domain: bool) -> tuple[NDArray, bool]: ...
def numeric_all_positive_finite(data: NDArray) -> bool: ...
def numeric_all_predicate(data: NDArray, predicate: Literal['finite', 'positive', 'nonnegative', 'not_negative', 'unit', 'zero', 'truth'], excluded: NDArray[np.bool_] | None = None) -> tuple[bool, tuple[str, int, int]]: ...
def numeric_masked_integer(data: NDArray, mask: NDArray) -> NDArray: ...
def numeric_copy(target: NDArray, source: NDArray, mask: NDArray) -> tuple[NDArray, tuple[str, int, int]]: ...

def numeric_log_masks(data: NDArray, mask: NDArray, masked: bool, clip: bool, hard: bool) -> list[NDArray]: ...

def numeric_assign_integer(target: NDArray, index: NDArray, value: int, exclude: NDArray | None = None, restore: NDArray | None = None) -> tuple[str, int, int]: ...


class SceneCoordinateColumn:
    """Validated source handle; finish copies final XYZ and retains no memory borrow."""

def path_requires_coded(source: NDArray[np.uint8] | None) -> bool: ...
def path_linear_closed(source: NDArray[np.uint8] | None) -> bool | None: ...

def scene_coordinate_column(source: NDArray[np.float64]) -> SceneCoordinateColumn: ...
def scene_mask_clear(source: NDArray[np.bool_]) -> bool: ...
def scene_coordinates(columns: list[SceneCoordinateColumn], previous: NDArray[np.float64] | None = None) -> NDArray[np.float64]: ...
def scene_surface_geometry(faces: NDArray[np.float64], invalid: NDArray[np.bool_], previous_xyz: NDArray[np.float64] | None = None, previous_indices: NDArray[np.uint32] | None = None) -> tuple[NDArray[np.float64], NDArray[np.uint32]]: ...


def path_edge_changes(source: NDArray[np.float64]) -> tuple[NDArray[np.bool_], tuple[str, int, int]]: ...
def path_outline_ring(source: NDArray[np.float64], selected: NDArray[np.bool_]) -> NDArray[np.float64]: ...
def path_midpoint_step(left: tuple[float, float], right: tuple[float, float], add: bool) -> tuple[NDArray[np.float64], tuple[str, int, int]]: ...
def path_outline_seam(ring: NDArray[np.float64], midpoint: tuple[float, float]) -> NDArray[np.float64]: ...
