"""File identity declarations; all font bytes and metrics stay in TextService."""
import hashlib
from pathlib import Path
from matplotlib import font_manager


def identity(path, records):
    stat = Path(path).stat()
    stamp = (stat.st_size, stat.st_mtime_ns)
    cached = records.get(path)
    if cached is None or cached[0] != stamp:
        prop = font_manager.FontProperties(fname=path)
        cached = (stamp, (prop.get_name(), path,
                         hashlib.sha256(Path(path).read_bytes()).hexdigest(), 0, 400))
        records[path] = cached
    return cached[1]


def configure_primary(owner):
    path = font_manager.findfont('DejaVu Sans')
    record = identity(path, owner.font_identities)
    owner.session.configure_fonts(record[1], record[2])
