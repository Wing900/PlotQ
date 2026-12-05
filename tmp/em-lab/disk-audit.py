"""Read-only size inventory. Never follows Windows reparse points; no file contents read."""
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
import heapq
import json
import os
import stat
import time

root = Path(__file__).resolve().parent
user = Path.home()
targets = [Path(r'C:\Windows\Temp'), user/'AppData/Local/Temp', user/'.cargo', user/'.rustup', user/'.codex']

def size_tree(path):
    stack = [str(path)]
    total = count = errors = 0
    largest = []
    while stack:
        directory = stack.pop()
        try:
            with os.scandir(directory) as entries:
                for entry in entries:
                    try:
                        meta = entry.stat(follow_symlinks=False)
                        if getattr(meta, 'st_file_attributes', 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT:
                            continue
                        if entry.is_dir(follow_symlinks=False):
                            stack.append(entry.path)
                        else:
                            total += meta.st_size
                            count += 1
                            item = (meta.st_size, entry.path, meta.st_mtime)
                            if len(largest) < 12:
                                heapq.heappush(largest, item)
                            elif item[0] > largest[0][0]:
                                heapq.heapreplace(largest, item)
                    except OSError:
                        errors += 1
        except OSError:
            errors += 1
    return {'path': str(path), 'bytes': total, 'files': count, 'errors': errors,
            'largest': sorted(largest, reverse=True)}

jobs = []
for target in targets:
    try:
        jobs.extend(Path(entry.path) for entry in os.scandir(target) if entry.is_dir(follow_symlinks=False))
    except OSError:
        pass
started = time.time()
with ThreadPoolExecutor(max_workers=6) as pool:
    rows = list(pool.map(size_tree, jobs))
rows.sort(key=lambda x: x['bytes'], reverse=True)
output = {'note': 'logical file sizes; hard links may be counted more than once; inaccessible/reparse paths skipped',
          'seconds': time.time()-started, 'rows': rows}
(root/'disk-audit.json').write_text(json.dumps(output, indent=2, ensure_ascii=False), encoding='utf-8')
for row in rows[:28]:
    print(f"{row['bytes']/2**30:8.3f} GiB  {row['path']}  ({row['errors']} inaccessible)")
print(f'Scan seconds: {output["seconds"]:.1f}')
