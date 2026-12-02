"""GX backend: standard Artists, offscreen drawing and lazy native windows."""
import hashlib
import time
from pathlib import Path
from matplotlib import font_manager
from matplotlib.backend_bases import CloseEvent, DrawEvent, FigureCanvasBase, FigureManagerBase, _Backend
from matplotlib_gx import _native
from .metrics import MetricsRenderer
from .errors import UnsupportedProfileError
from .composition import Composition
from .events import WindowEvents
from .windowing import TimerGX, host


class FigureCanvasGX(WindowEvents, FigureCanvasBase):
    required_interactive_framework = None
    supports_blit = False
    _timer_cls = TimerGX

    def __init__(self, figure=None):
        super().__init__(figure)
        self._gx_session = _native.LineSession()
        if not hasattr(self.figure, '_gx_figure_session'):
            self.figure._gx_figure_session = _native.NativeFigureSession()
        self._gx_renderer = _native.FigureRenderer(
            self._gx_session, self.figure._gx_figure_session)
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
        self._gx_idle_pending = False
        self._gx_suspended = False
        self._gx_pointer = (None, None)
        self._gx_buttons = set()
        self._gx_modifiers = set()
        self._gx_retry_timer = None
        self._gx_metrics = None
        self._gx_receipt = None
        self._gx_composition = Composition(self._gx_renderer)
        self.mpl_connect('scroll_event', self._gx_scroll3d)
        self._gx_font = font_manager.findfont(font_manager.FontProperties(family="DejaVu Sans"))
        self._gx_font_hash = hashlib.sha256(Path(self._gx_font).read_bytes()).hexdigest()
        from .figure_authority import authority
        self._gx_metric_font_identities = authority(self.figure).font_identities
        self._gx_metric_signature = None

    def _configure(self):
        if self._gx_closed:
            raise RuntimeError("GX canvas is closed")
        width, height = self.get_width_height(physical=True)
        background = tuple(round(c * 255) for c in self.figure.patch.get_facecolor())
        if background[3] != 255:
            raise UnsupportedProfileError("GX initial Figure background requires opaque alpha")
        self._gx_renderer.configure_target(width, height, self.figure.dpi, background,
                                           self._gx_font, self._gx_font_hash)
        from .scientific_fonts import extended_declarations
        metric_fonts, quad_chains, scientific_fonts = extended_declarations(self._gx_metric_font_identities)
        self._gx_renderer.configure_scientific_fonts(metric_fonts)
        metric_signature = (tuple(metric_fonts),
                            tuple((family, tuple(chain)) for family, chain in quad_chains.items()),
                            tuple(sorted(scientific_fonts["faces"].items())),scientific_fonts["default"],scientific_fonts["fallback"])
        if metric_signature != self._gx_metric_signature:
            # Matplotlib's metrics memo keys on renderer identity. Rotate that
            # identity with the native resource policy, retaining it otherwise.
            self._gx_metrics = None
            self._gx_metric_signature = metric_signature
        metrics = self._gx_metrics
        if metrics is None or (metrics.width, metrics.height, metrics.dpi, metrics.font_file) != (width, height, self.figure.dpi, self._gx_font):
            from .text_queries import TextQueries
            queries = TextQueries(self.figure._gx_figure_session, self.figure.dpi)
            self._gx_metrics = MetricsRenderer(queries, width, height, self.figure.dpi, self._gx_font)
            self._gx_metrics.canvas = self
        self._gx_metrics.scientific_quad_chains = quad_chains
        self._gx_metrics.scientific_fonts = scientific_fonts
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
            started = time.perf_counter_ns()
            self._gx_composition.validate(self.figure)
            renderer = self._configure()
            renderer.begin_frame()
            description, pending = self._gx_composition.prepare(
                self.figure, renderer, self._gx_adapters, self._gx_session, self._gx_renderer)
            prepared = time.perf_counter_ns()
            self._gx_receipt = self._gx_renderer.draw_composition(self._gx_session, description)
            native_done = time.perf_counter_ns()
            acknowledged = []
            if self._gx_receipt.get('submitted'):
                acknowledged = self._gx_composition.commit(pending, self._gx_receipt)
            self._gx_receipt['frontend_prepare_ns'] = prepared - started
            self._gx_receipt['native_draw_ns'] = native_done - prepared
            self._gx_receipt['frontend_commit_ns'] = time.perf_counter_ns() - native_done
            active_paths = [a for a in self._gx_path_adapters.values()
                            if a.artist.get_visible() and not a.artist.get_animated()]
            self._gx_receipt['quiver_solve_ns'] = sum(getattr(a, 'solve_ns', 0) for a in active_paths)
            self._gx_receipt['quiver_geometry_ns'] = sum(getattr(a, 'geometry_ns', 0) for a in active_paths)
            if not self._gx_receipt.get("submitted", True):
                # Occluded / temporarily unavailable surfaces should not spin
                # through RedrawRequested. Retry through the host timer queue.
                if self._gx_retry_timer is None:
                    self._gx_retry_timer = self.new_timer(interval=100)
                    self._gx_retry_timer.single_shot = True
                    self._gx_retry_timer.add_callback(self.draw_idle)
                self._gx_retry_timer.start()
                return
            if self._gx_retry_timer is not None:
                self._gx_retry_timer.stop()
            # Publish official stale state only after successful native submit.
            # ScalarMappable uses it to avoid regenerating unchanged N colors.
            for ax in acknowledged:
                for artist in ax.get_children():
                    if artist.get_visible() and not artist.get_animated():
                        artist.stale = False
            self.figure.stale = False
            DrawEvent("draw_event", self, renderer)._process()
        finally:
            self._gx_drawing = False

    def draw_idle(self):
        if self._gx_closed:
            return
        window = getattr(self.manager, "_window", None)
        if window is None:
            return super().draw_idle()
        if not self._gx_idle_pending:
            self._gx_idle_pending = True
            window.request_redraw()

    def _gx_scroll3d(self, event):
        if self._gx_closed or event.inaxes is None or event.inaxes.name != '3d':
            return
        from matplotlib_gx.facade_navigation import wheel
        wheel(event.inaxes, event.step)

    def flush_events(self):
        host().flush()

    def start_event_loop(self, timeout=0):
        deadline = time.monotonic() + timeout if timeout > 0 else float("inf")
        self._looping = True
        while self._looping and not self._gx_closed and time.monotonic() < deadline:
            host().flush(min(50, max(0, int((deadline-time.monotonic())*1000))) if timeout > 0 else 50)

    def stop_event_loop(self):
        self._looping = False

    def buffer_rgba(self):
        """Explicit detached uint8(H,W,4) readback; never invoked by draw."""
        return self._gx_renderer.readback_rgba()

    def close(self):
        if self._gx_closed:
            return
        self._gx_closed = True
        if self._gx_retry_timer is not None:
            self._gx_retry_timer.stop()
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
                self._gx_composition.close()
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
    def __init__(self, canvas, num):
        self._window = None
        self._title = f"Figure {num}"
        super().__init__(canvas, num)

    def destroy(self):
        try:
            self.canvas.close()
        finally:
            if self._window is not None:
                self._window.set_visible(False)
                host().managers.pop(self._window.id(), None)
                self._window = None

    def show(self):
        host().show(self)

    def get_window_title(self):
        return self._title

    def set_window_title(self, title):
        self._title = str(title)
        if self._window is not None:
            self._window.set_title(self._title)

    def resize(self, width, height):
        if self._window is not None:
            self._window.resize(int(width), int(height))

    @classmethod
    def start_main_loop(cls):
        loop = host()
        while loop.managers or loop.pending:
            loop.flush(50)


FigureCanvasGX.manager_class = FigureManagerGX


@_Backend.export
class _BackendGX(_Backend):
    FigureCanvas = FigureCanvasGX
    FigureManager = FigureManagerGX
    mainloop = FigureManagerGX.start_main_loop
