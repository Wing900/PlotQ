"""Private mplot3d extraction boundary; independent of GPU and window ownership.

Canvas dispatches here only for a standard single-Axes3D Figure.
"""

from .lines import LineSnapshot, prepare_line

__all__ = ["LineSnapshot", "prepare_line"]
