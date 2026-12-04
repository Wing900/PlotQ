"""Explicit support-profile refusal, distinct from native/device failure."""
class UnsupportedProfileError(NotImplementedError, ValueError):
    def __init__(self, message):
        super().__init__(f"Figure/PlotQ: {message}")
