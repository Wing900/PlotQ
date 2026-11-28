"""Private CPU snapshot ABI; no plotting/backend support implied.

Coordinates: native-endian float64 (N,2), copied in logical row order while
holding the GIL. No input pointer is retained. Snapshot arrays are independent
copies. Width uses points; RGBA is authored, straight sRGB. Callers must not
mutate an input concurrently from external native threads.

Shape/style/budget/conflict: ValueError; dtype/rank: TypeError; unknown IDs:
KeyError; closed: RuntimeError; out-of-range integers: OverflowError; allocation:
MemoryError. Import without NumPy raises ImportError. close/stats remain valid
after close, other operations reject it. IDs are scoped to one session.
"""
from typing import TypedDict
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
