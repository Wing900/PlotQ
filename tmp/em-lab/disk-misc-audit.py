"""Read-only inventory of small app caches, logs, dumps and updater leftovers."""
from pathlib import Path
import os
import stat
import json

root = Path(__file__).resolve().parent
user = Path.home()
local = user/'AppData/Local'
roaming = user/'AppData/Roaming'
starts = [local, roaming, user/'.codex', user/'.local', user/'.pi', Path('C:/Windows/Temp'), Path('C:/ProgramData')]
excluded = [local/'Temp', local/'Docker', local/'npm-cache', local/'uv', local/'BraveSoftware', local/'JianyingPro', local/'Programs']
excluded = [str(p).lower() for p in excluded]
names = {'cache', 'code cache', 'gpucache', 'shadercache', 'dawncache', 'dawngraphitecache',
         'dawnwebgpucache', 'cachestorage', 'logs', 'log', 'crashpad', 'crashdumps',
         'crash reports', 'crash-reports', 'd3dscache', 'squirreltemp', 'inetcache',
         'crx_cache', 'cacheddata', 'cache_data', 'cachedextensions', 'caches'}
totals, parents, counts = {}, {}, {}
special = []
errors = 0
stack = [str(p) for p in starts]
while stack:
    folder = stack.pop()
    if folder.lower() in excluded:
        continue
    totals[folder] = 0
    counts[folder] = 0
    try:
        with os.scandir(folder) as entries:
            for entry in entries:
                try:
                    meta = entry.stat(follow_symlinks=False)
                    if getattr(meta, 'st_file_attributes', 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT:
                        continue
                    if entry.is_dir(follow_symlinks=False):
                        parents[entry.path] = folder
                        stack.append(entry.path)
                    else:
                        totals[folder] += meta.st_size
                        counts[folder] += 1
                        if Path(entry.name).suffix.lower() in {'.dmp', '.hdmp', '.crdownload', '.msi', '.msix', '.msixbundle'}:
                            special.append({'path': entry.path, 'bytes': meta.st_size})
                except OSError:
                    errors += 1
    except OSError:
        errors += 1
for path in reversed(totals):
    parent = parents.get(path)
    if parent in totals:
        totals[parent] += totals[path]
        counts[parent] += counts[path]
matched = [p for p in totals if Path(p).name.lower() in names and totals[p] >= 2**20]
selected = [p for p in matched if not any(p != a and p.lower().startswith(a.lower()+os.sep) for a in matched)]
rows = [{'path': p, 'bytes': totals[p], 'files': counts[p]} for p in selected]
rows.sort(key=lambda r: r['bytes'], reverse=True)
special.sort(key=lambda r: r['bytes'], reverse=True)
output = {'note': 'Known large groups excluded; paths are candidates, not all disposable. Logical file lengths; reparse and inaccessible paths skipped.',
          'candidates': rows, 'special_files': special[:40], 'inaccessible': errors}
(root/'disk-misc-audit.json').write_text(json.dumps(output, indent=2, ensure_ascii=False), encoding='utf-8')
for row in rows[:45]:
    print(f"{row['bytes']/2**20:8.1f} MiB  {row['path']}")
print(f"Total candidates: {sum(r['bytes'] for r in rows)/2**30:.3f} GiB; count {len(rows)}")
