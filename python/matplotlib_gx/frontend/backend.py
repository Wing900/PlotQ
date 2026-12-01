"""Noninteractive GX backend: standard Matplotlib objects, native GPU drawing.

Use matplotlib.use('module://matplotlib_gx.frontend.backend'). No GUI is opened.
show/pause and export formats are explicitly outside this initial backend profile.
"""
import hashlib
from pathlib import Path
from matplotlib import font_manager
from matplotlib.backend_bases import CloseEvent, DrawEvent, FigureCanvasBase, FigureManagerBase, _Backend
from matplotlib_gx import _native
from .metrics import MetricsRenderer
from .errors import UnsupportedProfileError
from .semantics import describe, validate_support


class FigureCanvasGX(FigureCanvasBase):
    required_interactive_framework = None
    supports_blit = False

    def __init__(self, figure=None):
        super().__init__(figure)
        self._gx_session = _native.LineSession()
        self._gx_renderer = _native.FigureRenderer(self._gx_session)
        self._gx_adapters = {}
        self._gx_collection_adapters = {}
        self._gx_line_marker_adapters = {}
        self._gx_path_adapters = {}
        self._gx_image_adapters = {}
        self._gx_fill_adapters = {}
        self._gx_fills = None
        if hasattr(_native, 'FillSession'):
            self._gx_fills = _native.FillSession()
            self._gx_renderer.bind_fills(self._gx_fills)
        self._gx_images = None
        if hasattr(_native, 'ImageSession'):
            self._gx_images = _native.ImageSession()
            self._gx_renderer.bind_images(self._gx_images)
        self._gx_collections = None
        if hasattr(_native, 'CollectionSession'):
            self._gx_collections = _native.CollectionSession()
            self._gx_renderer.bind_collections(self._gx_collections)
        self._gx_closed = False
        self._gx_drawing = False
        self._gx_metrics = None
        self._gx_receipt = None
        self._gx_font = font_manager.findfont(font_manager.FontProperties(family="DejaVu Sans"))
        self._gx_font_hash = hashlib.sha256(Path(self._gx_font).read_bytes()).hexdigest()

    def _configure(self):
        if self._gx_closed:
            raise RuntimeError("GX canvas is closed")
        width, height = self.get_width_height(physical=True)
        background = tuple(round(c * 255) for c in self.figure.patch.get_facecolor())
        if background[3] != 255:
            raise UnsupportedProfileError("GX initial Figure background requires opaque alpha")
        self._gx_renderer.configure_target(width, height, self.figure.dpi, background,
                                           self._gx_font, self._gx_font_hash)
        self._gx_metrics = MetricsRenderer(self._gx_renderer, width, height, self.figure.dpi, self._gx_font)
        self._gx_metrics.canvas = self
        return self._gx_metrics

    def get_renderer(self):
        return self._configure()

    def draw(self):
        if self._gx_closed:
            raise RuntimeError("GX canvas is closed")
        if self._gx_drawing or not self.figure.get_visible():
            return  # Hidden Figures and recursive callbacks must not submit.
        self._gx_drawing = True
        try:
            validate_support(self.figure)
            renderer = self._configure()
            description = describe(self.figure, renderer, self._gx_adapters, self._gx_session)
            self._gx_receipt = self._gx_renderer.draw_frame(self._gx_session, description)
            # Publish official stale state only after successful native submit.
            # ScalarMappable uses it to avoid regenerating unchanged N colors.
            for ax in self.figure.axes:
                for artist in ax.get_children():
                    if artist.get_visible() and not artist.get_animated():
                        artist.stale = False
            self.figure.stale = False
            DrawEvent("draw_event", self, renderer)._process()
        finally:
            self._gx_drawing = False

    def buffer_rgba(self):
        """Explicit detached uint8(H,W,4) readback; never invoked by draw."""
        return self._gx_renderer.readback_rgba()

    def close(self):
        if self._gx_closed:
            return
        self._gx_closed = True
        try:
            CloseEvent("close_event", self)._process()
        finally:
            try:
                for adapter in [*self._gx_adapters.values(), *self._gx_collection_adapters.values(), *self._gx_line_marker_adapters.values(), *self._gx_path_adapters.values(), *self._gx_image_adapters.values(), *self._gx_fill_adapters.values()]:
                    adapter.close()
            finally:
                self._gx_adapters.clear()
                self._gx_collection_adapters.clear()
                self._gx_line_marker_adapters.clear()
                self._gx_path_adapters.clear()
                self._gx_image_adapters.clear()
                self._gx_fill_adapters.clear()
                self._gx_renderer.close()
                self._gx_session.close()
                if self._gx_collections is not None:
                    self._gx_collections.close()
                if self._gx_images is not None:
                    self._gx_images.close()
                if self._gx_fills is not None:
                    self._gx_fills.close()
                self._gx_metrics = None

    def print_figure(self, *args, **kwargs):
        raise NotImplementedError("GX initial backend exposes RGBA readback; savefig is not implemented")


class FigureManagerGX(FigureManagerBase):
    def destroy(self):
        self.canvas.close()

    def show(self):
        raise NotImplementedError("GX initial backend is offscreen; GUI show is not implemented")


FigureCanvasGX.manager_class = FigureManagerGX


@_Backend.export
class _BackendGX(_Backend):
    FigureCanvas = FigureCanvasGX
    FigureManager = FigureManagerGX
