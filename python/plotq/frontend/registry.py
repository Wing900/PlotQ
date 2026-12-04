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
    def __init__(self, owner, max_views, max_slots):
        self.owner = owner
        self.max_views = max_views
        self.max_slots = max_slots
        self.records = {}
        self.accepted = set()
        self.generations = []
        self.free = []
        self.revision = 0

    def _release(self, ax):
        record = self.records.pop(ax)
        if record.scene is not None:
            record.scene.close()
        self.free.append(record.identity[1])

    def capture(self, axes):
        live = tuple(axes)
        wanted = set(live)
        if len(live) > self.max_views or len(wanted) != len(live):
            raise UnsupportedProfileError('PlotQ Figure live-view budget exceeded or repeated Axes')
        # Unaccepted objects can be retired before submit; accepted objects stay
        # recoverable until the next complete Figure is accepted.
        for removed in set(self.records) - wanted - self.accepted:
            self._release(removed)
        for ax in live:
            kind = 'scene3d' if type(ax) is Axes3D else 'cartesian2d'
            if kind == 'cartesian2d' and ax.name != 'rectilinear':
                raise UnsupportedProfileError(f'PlotQ unsupported view type {ax.name}')
            if ax in self.records:
                if self.records[ax].kind != kind:
                    raise UnsupportedProfileError('PlotQ Axes type changed without replacement')
                continue
            if self.free:
                slot = self.free.pop()
                if self.generations[slot] == 2**64-1:
                    raise OverflowError('PlotQ ViewId generation exhausted')
                self.generations[slot] += 1
            else:
                slot = len(self.generations)
                if slot >= self.max_slots:
                    raise UnsupportedProfileError('PlotQ Figure registry slot budget exceeded')
                self.generations.append(1)
            self.records[ax] = ViewRecord((self.owner, slot, self.generations[slot]), kind,
                                          Scene() if kind == 'scene3d' else None)
        if self.revision == 2**64-1:
            raise OverflowError('PlotQ Figure revision exhausted')
        self.revision += 1
        return live, self.revision

    def commit(self, live):
        wanted = set(live)
        for removed in set(self.records) - wanted:
            self._release(removed)
        self.accepted = wanted

    def close(self):
        for ax in tuple(self.records):
            self._release(ax)
        self.accepted.clear()
        self.generations.clear()
        self.free.clear()
