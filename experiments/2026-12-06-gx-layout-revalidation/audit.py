import hashlib,json,zipfile
from pathlib import Path
root=Path(__file__).resolve().parents[2]
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
a=root/'output/math-m6/release-v7/matplotlib_gx-0.1.0-cp312-cp312-win_amd64.whl'
b=root/'output/layout-revalidation-candidate-v1'/a.name
with zipfile.ZipFile(a) as az,zipfile.ZipFile(b) as bz:
    assert set(az.namelist())==set(bz.namelist())
    changed=[name for name in az.namelist() if az.read(name)!=bz.read(name)]
    assert sorted(changed)==['matplotlib_gx-0.1.0.dist-info/RECORD','matplotlib_gx/frontend/axis_layout.py']
    for wheel,artifact in [(az,root/'output/math-m6/release-v7/artifact'),(bz,root/'output/layout-revalidation-candidate-v1/artifact')]:
        for name in wheel.namelist():
            if name.endswith(('.py','.pyd')): assert (artifact/name).read_bytes()==wheel.read(name),name
    assert (root/'python/matplotlib_gx/frontend/axis_layout.py').read_bytes()==az.read('matplotlib_gx/frontend/axis_layout.py')
ledger=json.loads((root/'output/layout-revalidation-v1/ledger.json').read_text())
assert len(ledger)==36
failures={build:sum(r['returncode']!=0 for r in ledger if r['build']==build) for build in 'AB'}
assert failures==dict(A=3,B=2)
for r in ledger:
    run=root/'output/layout-revalidation-v1'/r['name']
    lines=(run/'frames.jsonl').read_text().splitlines()
    if r['returncode']==0: assert len(lines)==240
    else: assert 'GPU Figure busy' in (run.with_suffix('.log')).read_text()
pressure=json.loads((root/'output/layout-revalidation-pressure-v1/results.json').read_text())
assert all(r['status']=='CAPACITY_3_CONFIRMED_AND_RECOVERED' for r in pressure['results'])
paths=set(Path(__file__).parent.glob('*.*'))
paths.add(root/'reports/interactive-layout-revalidation-merge.md')
paths.update([a,b])
for folder in ['layout-revalidation-v1','layout-revalidation-pressure-v1']:
    paths.update(p for p in (root/'output'/folder).rglob('*') if p.is_file())
for name in ('e5.py','scene.py','candidate.py','candidate_axis_layout.py'):
    paths.add(root/'experiments/2026-12-05-gx-interaction-perf'/name)
manifest=dict(status='REVALIDATION_COMPLETE_PROMOTION_BLOCKED',failures=failures,completed=31,planned=36,changed_wheel_members=changed,product_axis_layout_unchanged=True,files=[dict(path=p.relative_to(root).as_posix(),sha256=sha(p)) for p in sorted(paths)])
output=root/'output/layout-revalidation-manifest-v1.json'
assert not output.exists()
output.write_text(json.dumps(manifest,ensure_ascii=False,indent=2),encoding='utf-8')
assert all(sha(root/r['path'])==r['sha256'] for r in manifest['files'])
print(manifest['status'],len(manifest['files']),'hashed files; all planned processes accounted for')
