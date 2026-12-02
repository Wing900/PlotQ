"""Seal immutable experiment evidence; does not run product/GPU tests."""
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
from datetime import datetime, timezone

ROOT = Path(__file__).resolve().parents[2]
FINAL = ROOT / 'output/interaction-perf-final-audit'

def sha(path):
    h = hashlib.sha256()
    with path.open('rb') as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b''):
            h.update(chunk)
    return h.hexdigest()

def read(path):
    return json.loads(path.read_text(encoding='utf-8-sig'))

def main():
    destination = FINAL / 'manifest.json'
    assert not destination.exists(), 'Never overwrite a sealed manifest'
    result = read(FINAL / 'results.json')
    assert result['status'] == 'AUDITED_EXPERIMENT_DELIVERABLES; CANDIDATE_BLOCKED_NOT_PROMOTED'
    paths = set()
    driver = Path(__file__).parent
    paths.update(p for p in driver.iterdir() if p.is_file())
    reports = [ROOT/'reports'/name for name in ('interactive-performance-perf-experiment.md', 'interactive-performance-perf-blocker.md')]
    paths.update(reports)
    paths.add(ROOT/'docs/superpowers/plans/2026-12-05-interactive-performance-experiments.md')
    # Archive evidence, not duplicated extracted packages/build caches/full git trees.
    for top in (ROOT/'output').glob('interaction-perf*'):
        if top.is_file():
            paths.add(top)
            continue
        if 'diagnostic-source' in top.name:
            paths.update(p for p in top.iterdir() if p.is_file() and (p.suffix == '.patch' or p.name == 'source-manifest.json'))
            continue
        if 'diagnostic-artifact' in top.name:
            continue
        for directory, dirs, files in os.walk(top):
            dirs[:] = [d for d in dirs if d not in ('artifact', '__pycache__', '.git', 'target')]
            for filename in files:
                p = Path(directory)/filename
                if p.name not in ('manifest.json', 'completion-audit.json') or p.parent != FINAL:
                    paths.add(p)
    entries = [{'path':p.relative_to(ROOT).as_posix(), 'bytes':p.stat().st_size, 'sha256':sha(p)} for p in sorted(paths)]
    baseline = read(ROOT/'output/interaction-perf-e1-original/manifest.json')
    data = {
        'status':'COMPLETE_EXPERIMENT_REPORT; CANDIDATE_BLOCKED_NOT_PROMOTED',
        'sealed_utc':datetime.now(timezone.utc).isoformat(),
        'baseline_manifest':'output/interaction-perf-e1-original/manifest.json',
        'baseline_head':baseline['head'], 'baseline_dirty_diff_sha256':baseline['dirty_diff_sha256'],
        'baseline_identity_note':'Initial manifest and archived wheels are authoritative; final shared worktree includes independent M6 changes.',
        'current_worktree_status':subprocess.check_output(['git','status','--short'],cwd=ROOT,text=True,encoding='utf-8'),
        'requirements':result['requirements'],
        'failed_runs':result['failures'],
        'execution_ledger':{'phase2':0,'phase3':1,'phase4':0,'phase5':1,'candidate_regression':0},
        'phase5_stop':'7 successful processes; 1 candidate warmup failure; 28 not started; no candidate retry',
        'preparation_exclusions':{'source-v1':'mixed M6 source; not used in paired measurements','source-v2':'aborted on untracked source hash mismatch'},
        'commands':'README.md, phase2.ps1 through phase5.ps1 and per-run manifests; all driver sources hashed below',
        'environment':'output/interaction-perf-20261205-build/environment.json',
        'missing_endpoints':['GPU timestamp','present','scanout','fresh standalone C10 full OS window timing'],
        'scope':'E0/E1, E2 with blocked 2D migration, selected E5 single-variable experiment; no product promotion or merge',
        'excluded_from_file_list':['extracted wheel artifact duplicates','full reconstructed source trees (patches/source-manifests included)','build caches','this manifest and completion-audit.json to avoid self-reference'],
        'files':entries,
    }
    destination.write_text(json.dumps(data,ensure_ascii=False,indent=2),encoding='utf-8')
    for item in entries:
        p=ROOT/item['path']
        assert p.stat().st_size == item['bytes'] and sha(p) == item['sha256'], item['path']
    links=[]
    for report in reports:
        text=report.read_text(encoding='utf-8-sig')
        assert 'IN_PROGRESS' not in text
        for target in re.findall(r'\]\(([^)]+)\)',text):
            if '://' in target: continue
            p=(report.parent/target).resolve()
            assert p.exists(), target
            links.append(str(p.relative_to(ROOT)))
    completion={'status':'COMPLETE_EXPERIMENT_REPORT_WITH_BLOCKED_CANDIDATE','verified_file_count':len(entries),'manifest_sha256':sha(destination),'report_links_verified':links,'requirements':list(result['requirements']),'candidate_promoted':False,'product_tests_launched_by_seal':False}
    (FINAL/'completion-audit.json').write_text(json.dumps(completion,ensure_ascii=False,indent=2),encoding='utf-8')
    print(json.dumps(completion,ensure_ascii=False))

if __name__ == '__main__': main()
