"""Integration receipts; verify current source, executed tests and exact scope."""
import hashlib,json,re,subprocess,zipfile
from pathlib import Path
root=Path(__file__).resolve().parents[2]
out=root/'output/layout-integration-v1'
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
reg=json.loads((out/'regression/summary.json').read_text())
assert len(reg)==11 and all(r['returncode']==0 for r in reg)
tests=sum(sum(map(int,re.findall(r'^Ran (\d+) tests? in ',f.read_text(),re.M))) for f in (out/'regression').glob('*.log'))
assert tests==141
a=json.loads((out/'oracle-A/results.json').read_text()); b=json.loads((out/'oracle-B/results.json').read_text())
assert a==b and a['status']=='PASS' and len(a['rows'])==34
w=json.loads((out/'window/results.json').read_text())
assert w['status']=='PASS' and len(w['checks'])==3
assert all(c['release'] and c['capture_moves_no_repick'] and c['post_view_pick'] and c['idle_zero'] for c in w['checks'])
for batch in range(3): assert len(set(r['input_seq'] for r in w['rows'] if r['batch']==batch and r['phase']=='move'))==240
identity=json.loads((out/'source-identity.json').read_text())
with zipfile.ZipFile(root/identity['wheel']) as z:
    for name in z.namelist():
        if name.startswith('matplotlib_gx/') and name.endswith('.py'):
            assert (root/'python'/name).read_bytes()==z.read(name),name
paths=[p for p in out.rglob('*') if p.is_file() and p.name!='manifest.json']
paths.extend([root/'python/matplotlib_gx/frontend/axis_layout.py',root/'reports/interactive-layout-integration.md',Path(__file__)])
manifest=dict(status='SOURCE_INTEGRATED_VALIDATION_PASS_WITH_DOCUMENTED_PERFORMANCE_EXCEPTION',head_before_commit=subprocess.check_output(['git','rev-parse','HEAD'],cwd=root,text=True).strip(),worktree_before_commit=subprocess.check_output(['git','status','--short'],cwd=root,text=True,encoding='utf-8'),tests=tests,exact_oracle_cases=34,window_cases=3,window_hot_inputs=720,window_hot_move_receipts=sum(r['phase']=='move' for r in w['rows']),performance_exception='User requested integration after disclosure; large-N gate not passed; existing FrameBusy retained',independent_review=False,identity=identity,files=[dict(path=p.relative_to(root).as_posix(),sha256=sha(p)) for p in sorted(paths)])
p=out/'manifest-v2.json'
assert not p.exists()
p.write_text(json.dumps(manifest,ensure_ascii=False,indent=2),encoding='utf-8')
print(manifest['status'],len(paths),'files hashed')
