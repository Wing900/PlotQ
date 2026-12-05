"""Read-only cache age summary. Creation/modified dates are filesystem metadata."""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from datetime import datetime
import json
import os
import stat

root = Path(__file__).resolve().parent
user = Path.home()
local = user / 'AppData/Local'
targets = [local/'npm-cache', local/'uv/cache',
    local/'BraveSoftware/Brave-Browser/User Data/Profile 1/Service Worker/CacheStorage',
    local/'JianyingPro/User Data/Cache', Path('C:/$Recycle.Bin'), user/'.cargo/registry',
    user/'go/pkg/mod', user/'.codex/packages']
cutoff = datetime(2026, 12, 1).timestamp()

def scan(path):
    total = new = modified = files = errors = 0
    stack = [str(path)]
    oldest = newest = None
    while stack:
        folder = stack.pop()
        try:
            with os.scandir(folder) as entries:
                for entry in entries:
                    try:
                        meta = entry.stat(follow_symlinks=False)
                        if getattr(meta, 'st_file_attributes', 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT:
                            continue
                        if entry.is_dir(follow_symlinks=False):
                            stack.append(entry.path)
                        else:
                            born = getattr(meta, 'st_birthtime', meta.st_ctime)
                            total += meta.st_size
                            files += 1
                            if born >= cutoff:
                                new += meta.st_size
                            if meta.st_mtime >= cutoff:
                                modified += meta.st_size
                            oldest = born if oldest is None else min(oldest, born)
                            newest = born if newest is None else max(newest, born)
                    except OSError:
                        errors += 1
        except OSError:
            errors += 1
    return {'path': str(path), 'bytes': total, 'files': files, 'created_since_dec1': new,
            'modified_since_dec1': modified, 'oldest_creation': datetime.fromtimestamp(oldest).isoformat() if oldest else None,
            'newest_creation': datetime.fromtimestamp(newest).isoformat() if newest else None, 'errors': errors}

with ThreadPoolExecutor(max_workers=5) as pool:
    rows = list(pool.map(scan, targets))
(root/'cache-age-audit.json').write_text(json.dumps(rows, indent=2, ensure_ascii=False), encoding='utf-8')
for row in rows:
    print(f"{row['bytes']/2**30:.3f} GiB; created since Dec 1: {row['created_since_dec1']/2**30:.3f} GiB; {row['path']}")
