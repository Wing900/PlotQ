"""Figure-owned Axes identities; live membership and accepted state stay distinct."""
from dataclasses import dataclass
from mpl_toolkits.mplot3d import Axes3D
from .errors import UnsupportedProfileError
from .scene3d.scene import Scene


@dataclass
class ViewRecord:
    identity: tuple
    kind: str
    scene: object = None


class AxesRegistry:
    def __init__(self, native, owner, max_views, max_slots):
        self.native = native
        self.owner = owner
        self.max_views = max_views
        self.max_slots = max_slots
        self.records = {}
        self.accepted = set()
        self.revision = 0

    def capture(self, axes):
        live = tuple(axes)
        wanted = set(live)
        if len(live) > self.max_views or len(wanted) != len(live):
            raise UnsupportedProfileError('GX Figure live-view budget exceeded or repeated Axes')
        if self.revision == 2**64-1:
            raise OverflowError('GX Figure revision exhausted')
        added = []
        for ax in live:
            kind = 'scene3d' if type(ax) is Axes3D else 'cartesian2d'
            if kind == 'cartesian2d' and ax.name != 'rectilinear':
                raise UnsupportedProfileError(f'GX unsupported view type {ax.name}')
            if ax in self.records:
                if self.records[ax].kind != kind:
                    raise UnsupportedProfileError('GX Axes type changed without replacement')
            else:
                added.append((ax, kind, Scene() if kind == 'scene3d' else None))
        removed = set(self.records) - wanted
        # Input membership commits atomically here. Accepted GPU scenes and the
        # previous framebuffer remain owned by native composition until submit.
        identities = self.native.transition_views(
            [self.records[ax].identity for ax in removed],
            [kind for _, kind, _ in added])
        for ax in removed:
            record = self.records.pop(ax)
            if record.scene is not None:
                record.scene.close()
        for (ax, kind, scene), identity in zip(added, identities):
            self.records[ax] = ViewRecord(tuple(identity), kind, scene)
        self.revision += 1
        return live, self.revision

    def commit(self, live):
        self.accepted = set(live)

    def close(self):
        for record in self.records.values():
            if record.scene is not None:
                record.scene.close()
        self.records.clear()
        self.accepted.clear()
