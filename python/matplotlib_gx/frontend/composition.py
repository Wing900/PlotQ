"""Official Figure layout -> ordered typed views -> one native transaction."""
from matplotlib.text import Text
from .registry import AxesRegistry
from .figure_authority import authority
from .semantics import (_drawn, _text, validate_support, describe_axes,
                        retire_adapters, authorities, validate_background)
from .scene3d.scene import validate_axes as validate_axes3d


class Composition:
    def __init__(self, native):
        identity = native.composition_identity()
        self.registry = AxesRegistry(native, identity['owner'], identity['max_views'], identity['max_slots'])

    def validate(self, figure):
        validate_support(figure, axes=[ax for ax in figure.axes if ax.name != '3d'])
        for ax in figure.axes:
            if ax.name == '3d' and _drawn(ax):
                validate_background(ax.patch)
                validate_axes3d(ax)

    def prepare(self, figure, renderer, adapters, session, native):
        live, revision = self.registry.capture(figure.axes, authority(figure))
        # Official Figure method applies locators/aspect across shared siblings.
        artists = figure._get_draw_artists(renderer)
        views, order, decorations, pending, acknowledged = [], [], [], [], []
        for artist in artists:
            if not _drawn(artist):
                continue
            if isinstance(artist, Text):
                order.append(dict(decoration=len(decorations)))
                decorations.append(_text(artist, renderer))
                continue
            record = self.registry.records[artist]
            artist._unstale_viewLim()
            x0, y0, x1, y1 = map(float, artist.bbox.extents)
            empty = x1 <= x0 or y1 <= y0
            if empty:
                items = []
            elif record.kind == 'scene3d':
                scene, staged = record.scene.prepare_axes(artist, renderer)
                items = []
                if artist.patch.get_visible() and artist.patch.get_fill():
                    items.append(dict(kind='rect', bounds=tuple(map(float, artist.bbox.extents)),
                                      color=tuple(artist.patch.get_facecolor()), clip=None))
                items.append(dict(kind='scene3d', view_id=record.identity, scene=scene))
                pending.append((record.identity, record.scene, staged))
            else:
                items = describe_axes(artist, renderer, adapters, session)
            if not empty:
                acknowledged.append(artist)
            x0, y0, x1, y1 = map(float, artist.bbox.extents)
            viewport = (x0, renderer.height-y1, x1-x0, y1-y0)
            views.append(dict(id=record.identity, kind=record.kind, viewport=viewport,
                              clip=viewport, items=items))
            order.append(dict(view=record.identity))
        retire_adapters(figure, renderer, adapters)
        identity = native.composition_identity()
        description = authorities(renderer)
        description['composition'] = dict(schema_version=1, owner=self.registry.owner,
            target_generation=identity['target_generation'], revision=revision,
            background=tuple(round(channel*255) for channel in figure.patch.get_facecolor()), dpi=figure.dpi,
            live=[dict(id=self.registry.records[ax].identity, kind=self.registry.records[ax].kind) for ax in live],
            views=views, order=order, decorations=decorations)
        return description, (live, pending, acknowledged)

    def commit(self, pending, receipt):
        live, scenes, acknowledged = pending
        queries = {tuple(row['view_id']): row for row in receipt['scenes3d']}
        for identity, scene, snapshot in scenes:
            scene.commit(snapshot, queries[identity])
        self.registry.commit(live)
        return acknowledged

    def close(self):
        self.registry.close()
