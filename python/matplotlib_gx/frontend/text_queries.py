"""CPU text query view over the Figure-owned native service.

DPI belongs to this query view, so independent render targets cannot overwrite
each other's measurement parameters. No text or font resource is cached here.
"""


class TextQueries:
    def __init__(self, session, dpi):
        self.session = session
        self.dpi = dpi

    def measure_text(self, text, size):
        return self.session.measure_text(text, size, self.dpi)

    def font_height_metrics(self, size):
        return self.session.font_height_metrics(size, self.dpi)

    def measure_scientific(self, text, size, family, candidates, fonts=None):
        return self.session.measure_scientific(text, size, self.dpi, family, candidates, fonts)

    def layout_text(self, description):
        return self.session.layout_text(description, self.dpi)
