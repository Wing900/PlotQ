"""Materialize standard Path lists only at the public query boundary."""


def get_paths(artist):
    snapshot = getattr(artist, '_gx_quiver_paths', None)
    if snapshot is not None:
        if artist._paths is snapshot:
            artist._paths = list(snapshot)
        del artist._gx_quiver_paths
    return artist._paths
