"""Read-only C: inventory, including hidden files. Metadata only; no reparse traversal."""
from concurrent.futures import ThreadPoolExecutor, as_completed
from pathlib import Path
import heapq
import json
import os
import shutil
import stat
import time

output_root = Path(__file__).resolve().parent
started = time.time()

def scan(path):
    stack = [path]
    totals, counts, parents = {}, {}, {}
    largest = []
    errors, skipped = [], 0
    while stack:
        folder = stack.pop()
        totals[folder] = 0
        counts[folder] = 0
        try:
            with os.scandir(folder) as entries:
                for entry in entries:
                    try:
                        meta = entry.stat(follow_symlinks=False)
                        if getattr(meta, 'st_file_attributes', 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT:
                            skipped += 1
                            continue
                        if entry.is_dir(follow_symlinks=False):
                            stack.append(entry.path)
                            parents[entry.path] = folder
                        else:
                            totals[folder] += meta.st_size
                            counts[folder] += 1
                            item = (meta.st_size, entry.path, meta.st_mtime)
                            if len(largest) < 30:
                                heapq.heappush(largest, item)
                            elif item[0] > largest[0][0]:
                                heapq.heapreplace(largest, item)
                    except OSError as error:
                        if len(errors) < 100:
                            errors.append([entry.path, error.winerror])
        except OSError as error:
            if len(errors) < 100:
                errors.append([folder, error.winerror])
    for folder in reversed(totals):
        if folder in parents:
            totals[parents[folder]] += totals[folder]
            counts[parents[folder]] += counts[folder]
    return {'path': path, 'bytes': totals[path], 'files': counts[path],
            'directories': [{'path': p, 'bytes': size} for p, size in totals.items() if size >= 128 * 2**20],
            'largest_files': sorted(largest, reverse=True), 'inaccessible': errors, 'reparse_skipped': skipped}

jobs, root_files = [], []
with os.scandir('C:\\') as entries:
    for entry in entries:
        try:
            meta = entry.stat(follow_symlinks=False)
            if getattr(meta, 'st_file_attributes', 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT:
                continue
            if entry.is_dir(follow_symlinks=False):
                jobs.append(entry.path)
            else:
                root_files.append({'path': entry.path, 'bytes': meta.st_size})
        except OSError:
            pass
rows = []
with ThreadPoolExecutor(max_workers=5) as pool:
    futures = [pool.submit(scan, path) for path in jobs]
    for future in as_completed(futures):
        row = future.result()
        rows.append(row)
        if row['bytes'] > 2**30:
            print(f"{row['bytes']/2**30:.2f} GiB: {row['path']}", flush=True)
rows.sort(key=lambda row: row['bytes'], reverse=True)
disk = shutil.disk_usage('C:\\')
result = {'seconds': time.time()-started, 'capacity': disk.total, 'used': disk.used, 'free': disk.free,
          'method': 'Logical file lengths, hidden files included. Hard links may be counted repeatedly; reparse points and inaccessible paths skipped. Folder totals are not allocated disk usage.',
          'root_files': root_files, 'rows': rows}
(output_root / 'disk-full-audit.json').write_text(json.dumps(result, indent=2, ensure_ascii=False), encoding='utf-8')
print(f"Done: {result['seconds']:.1f}s; free {disk.free/2**30:.2f} GiB", flush=True)
