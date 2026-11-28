"""Private owned line ABI and optional render-feature offscreen Figure ABI.

Coordinates: native-endian float64 (N,2), copied in logical row order while
holding the GIL. No input pointer is retained. Snapshot arrays are independent
copies. Width uses points; RGBA is authored, straight sRGB. Callers must not
mutate an input concurrently from external native threads.

Shape/style/budget/conflict: ValueError; dtype/rank: TypeError; unknown IDs:
KeyError; closed: RuntimeError; out-of-range integers: OverflowError; allocation:
MemoryError. Import without NumPy raises ImportError. close/stats remain valid
after close, other operations reject it. IDs are scoped to one session.
"""
from typing import Literal, NotRequired, TypedDict
import numpy as np
from numpy.typing import NDArray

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

class FrameDescription(TypedDict):
    items: list[RectDescriptor | LineDescriptor | StrokeDescriptor | TextDescriptor]

class FrameReceipt(TypedDict):
    frame_count: int
    submissions: int
    command_buffers: int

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

# Available only in wheels built with the Rust `render` feature.
class FigureRenderer:
    def __init__(self, lines: LineSession) -> None: ...
    def configure_target(self, width_px: int, height_px: int, dpi: float,
                         background: tuple[int, int, int, int],
                         font_file: str, font_sha256: str) -> None: ...
    def measure_text(self, text: str, size_points: float) -> tuple[float, float, float]: ...
    def draw_frame(self, lines: LineSession, description: FrameDescription) -> FrameReceipt: ...
    def readback_rgba(self) -> NDArray[np.uint8]: ...
    def stats(self) -> RendererStats: ...
    def close(self) -> None: ...
