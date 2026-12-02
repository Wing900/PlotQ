"""One Figure lifetime authority shared by CPU facade queries and render targets."""
from matplotlib_gx import _native


class FigureAuthority:
    def __init__(self, session):
        self.session = session
        self.views = {}
        self.font_identities = {}

    def view(self, artist, kind):
        if artist not in self.views:
            identity, = self.session.allocate_views([kind])
            self.views[artist] = (tuple(identity), kind)
        identity, actual = self.views[artist]
        if actual != kind:
            raise ValueError('Figure view kind changed')
        return identity

    def capture(self, artists):
        wanted = dict(artists)
        removed = [artist for artist in self.views if artist not in wanted]
        added = [(artist, kind) for artist, kind in artists if artist not in self.views]
        for artist, kind in artists:
            if artist in self.views and self.views[artist][1] != kind:
                raise ValueError('Figure view kind changed')
        identities = self.session.transition_views(
            [self.views[artist][0] for artist in removed],
            [kind for artist, kind in added])
        for artist in removed:
            del self.views[artist]
        for (artist, kind), identity in zip(added, identities):
            self.views[artist] = (tuple(identity), kind)
        return {artist: self.views[artist][0] for artist, _ in artists}


def authority(figure):
    if not hasattr(figure, '_gx_figure_authority'):
        if not hasattr(figure, '_gx_figure_session'):
            figure._gx_figure_session = _native.NativeFigureSession()
        figure._gx_figure_authority = FigureAuthority(figure._gx_figure_session)
    return figure._gx_figure_authority
