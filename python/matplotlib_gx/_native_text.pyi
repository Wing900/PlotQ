"""Shared text ABI shapes for the Figure owner and renderer facade."""
from typing import Literal, TypeAlias, TypedDict

MetricFont: TypeAlias = tuple[str, str, str, int, int]
TextMetrics: TypeAlias = tuple[float, float, float]
ScientificGlyph: TypeAlias = tuple[int, int, float, float, float, int]
ScientificOutput: TypeAlias = tuple[float, float, float, list[ScientificGlyph], list[list[float]], int]
LinePlacement: TypeAlias = tuple[float, float, float, float, float]
CompositionOutput: TypeAlias = tuple[list[float], list[LinePlacement], list[float], list[float]]
TextLayoutOutput: TypeAlias = tuple[list[float], list[LinePlacement], list[float], list[float], list[ScientificOutput | None]]

class WrapDistance(TypedDict):
    operation: Literal['distance']
    angle: float
    position: tuple[float, float]
    bounds: tuple[float, float, float, float]

class WrapOpposite(TypedDict):
    operation: Literal['opposite']
    angle: float

class WrapCeil(TypedDict):
    operation: Literal['ceil']
    width: float

class WrapWidth(TypedDict):
    operation: Literal['width']
    left: float
    right: float
    alignment: Literal['left', 'right', 'center']

WrapGeometry: TypeAlias = WrapDistance | WrapOpposite | WrapCeil | WrapWidth
