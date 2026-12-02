"""Requirement-oriented evidence audit and untouched-sample summaries."""
import argparse
from collections import defaultdict
import csv
import hashlib
import json
from pathlib import Path
import re
import zipfile
import numpy as np

ROOT=Path(__file__).resolve().parents[2]
OUT=ROOT/'output'

def sha(p): return hashlib.sha256(p.read_bytes()).hexdigest()
def read(p): return json.loads(p.read_text(encoding='utf-8-sig'))
def rows(p): return [json.loads(line) for line in p.read_text(encoding='utf-8').splitlines()]
def quantiles(values):
    return dict(samples=len(values),**{f'p{p}':float(np.percentile(values,p)) for p in (50,95,99)},mean=float(np.mean(values)))

def main():
    parser=argparse.ArgumentParser(__doc__); parser.add_argument('--output',type=Path,required=True)
    args=parser.parse_args(); args.output.mkdir(parents=True,exist_ok=False)
    result={'requirements':{},'failures':[]}
    req=result['requirements']
    audit=read(OUT/'interaction-perf-e1-audit/audit.json')
    assert audit['status']=='PASS_E1_MATRIX_COUNTERS_AND_DIAGNOSTIC_PIXEL_PARITY'
    req['E0_E1_full_matrix']=audit
    candidate=OUT/'interaction-perf-e5-candidate/matplotlib_gx-0.1.0-cp312-cp312-win_amd64.whl'
    original=OUT/'interaction-perf-20261205-build/wheels'/candidate.name
    with zipfile.ZipFile(original) as a, zipfile.ZipFile(candidate) as b:
        assert set(a.namelist())==set(b.namelist())
        changed=[n for n in a.namelist() if a.read(n)!=b.read(n)]
        assert sorted(changed)==sorted(['matplotlib_gx/frontend/axis_layout.py','matplotlib_gx-0.1.0.dist-info/RECORD'])
    req['single_variable_candidate']=dict(changed_members=changed,base_sha256=sha(original),candidate_sha256=sha(candidate),native_identical=True,product_applied=False)
    a=read(OUT/'interaction-perf-oracle-A/results.json'); b=read(OUT/'interaction-perf-oracle-B/results.json')
    assert a==b and a['status']=='PASS' and len(a['rows'])==34
    req['E5_pixels_public_semantics']=dict(cases=34,exact_equal=True)
    window=[]
    for build,expected in [('A',24),('B',3)]:
        data=read(OUT/f'interaction-perf-window-{build}/results.json')
        assert data['status']=='PASS' and len(data['checks'])==expected
        assert all(c['capture_moves_no_repick'] and c['post_view_pick'] and c['release'] and c['idle_zero'] for c in data['checks'])
        groups=defaultdict(list)
        for row in data['rows']:
            if row['phase']=='move': groups[(row['batch'],row['style'],row['N'])].append(row)
        assert len(groups)==expected
        for key,group in groups.items():
            assert len(group)==240
            window.append(dict(build=build,batch=key[0],style=key[1],N=key[2],handler_to_submit_ms=quantiles([r['handler_to_submit_ns']/1e6 for r in group]),adjacent_submit_ms=quantiles([r['adjacent_submit_ns']/1e6 for r in group])))
    result['window']=window
    req['E2_standard_window']=dict(combinations=27,actual_OS_input=True,capture_and_release=True,standard_path='Python callbacks, no C10 index',C10_migration='BLOCKED_NO_PRODUCT_ENTRY')
    reg=OUT/'interaction-perf-candidate-regression'
    assert len(read(reg/'summary.json'))==11 and all(x['returncode']==0 for x in read(reg/'summary.json'))
    tests={}; count=0
    for log in reg.glob('*.log'):
        text=log.read_text(encoding='utf-8')
        numbers=[int(n) for n in re.findall(r'^Ran (\d+) tests? in ',text,re.M)]
        if numbers:
            assert 'FAILED (' not in text and '... skipped ' not in text and 'skipped=' not in text
            tests[log.name]=sum(numbers); count+=sum(numbers)
    assert count==141
    req['candidate_regression']=dict(total=count,catalogs=tests,skipped=0)
    paired=[]
    for batch in range(3):
        for build in ('A','B','D'):
            name=f'interaction-perf-paired-{build}{batch}'
            if build=='D' and batch==2: name+='-retry'
            root=OUT/name; manifest=read(root/'manifest.json')
            assert manifest['status']=='MEASURED_NOT_ACCEPTED'
            records=rows(root/'frames.jsonl'); assert len(records)==1928
            for r in read(root/'summary.json'):
                if r['phase']=='hot':
                    assert r['samples']==240
                    paired.append(dict(build=build,pair=batch,style=r['style'],N=r['N'],action=r['action'],total_ms=r['total_ms'],native=r['receipt_fields']))
    result['paired']=paired
    failed=read(OUT/'interaction-perf-paired-D2/manifest.json')
    assert failed['status']=='FAILED' and 'GPU Figure busy' in failed['error']
    result['failures'].append(dict(run='interaction-perf-paired-D2',error=failed['error'],partial_rows=len(rows(OUT/'interaction-perf-paired-D2/frames.jsonl')),replacement='D2-retry; original preserved'))
    req['probe_perturbation_and_old_path']=dict(complete_processes=9,failed_processes=1,raw_failure_retained=True)
    e5=[]
    for series in ('initial','diagnostic'):
        for build in ('A','B'):
            for batch in range(3):
                roots=([OUT/f'interaction-perf-e5-isolated-{build}{batch}-{n}-{mode}' for n in (0,100000) for mode in ('static','position','text')]
                    if series=='isolated' else [OUT/f'interaction-perf-e5-{"diagnostic-" if series=="diagnostic" else ""}{build}{batch}'])
                groups=defaultdict(list)
                for root in roots:
                    assert read(root/'manifest.json')['status']=='MEASURED_NOT_ACCEPTED'
                    for r in rows(root/'frames.jsonl'): groups[(r['N'],r['mode'])].append(r)
                assert len(groups)==6
                for key,group in groups.items():
                    assert len(group)==240
                    item=dict(series=series,build=build,batch=batch,N=key[0],mode=key[1],total_ms=quantiles([r['total_ns']/1e6 for r in group]),prepare_ms=quantiles([r['receipt']['frontend_prepare_ns']/1e6 for r in group]),native_ms=quantiles([r['receipt']['native_draw_ns']/1e6 for r in group]))
                    if series=='diagnostic':
                        expected_ticks=9 if build=='A' else 2
                        assert all(r['probe']['static._update_ticks.calls']==expected_ticks for r in group)
                        assert all(r['native_delta']['text_atlas_bytes']==0 for r in group)
                        item['probes']={k:quantiles([r['probe'].get(k,0) for r in group]) for k in group[0]['probe']}
                        item['native_deltas']={k:dict(min=min(r['native_delta'][k] for r in group),max=max(r['native_delta'][k] for r in group),mean=float(np.mean([r['native_delta'][k] for r in group]))) for k in group[0]['native_delta']}
                        item['thread_cpu_sum_ms']=sum(r['thread_cpu_ns'] for r in group)/1e6
                        item['gc_max_ms']=max(r['gc_ns'] for r in group)/1e6
                    e5.append(item)
    result['E5']=e5
    req['E5_modes_and_counters']=dict(series=['initial multi-scene','diagnostic'],batches_per_condition=3,samples_per_batch=240,tick_calls_before=9,tick_calls_after=2,hot_atlas_upload_bytes=0)
    isolated=[]
    for root in sorted(OUT.glob('interaction-perf-e5-isolated-*')):
        if not root.is_dir(): continue
        manifest=root/'manifest.json'
        records=rows(root/'frames.jsonl')
        if manifest.exists():
            assert read(manifest)['status']=='MEASURED_NOT_ACCEPTED' and len(records)==240
            isolated.append(dict(run=root.name,status='COMPLETED',samples=240,total_ms=quantiles([r['total_ns']/1e6 for r in records])))
        else:
            log=root.with_suffix('.log').read_text(encoding='utf-8-sig')
            assert 'GPU Figure busy: resident text submissions are still in flight' in log
            failure=dict(run=root.name,status='FAILED_BEFORE_HOT_SAMPLING',samples=len(records),error='GPU Figure busy: resident text submissions are still in flight',action='STOP_CANDIDATE_PROMOTION; no retry')
            isolated.append(failure); result['failures'].append(failure)
    assert len(isolated)==8 and sum(r['status']=='COMPLETED' for r in isolated)==7
    result['E5_independent_process_followup']=isolated
    req['followup_stop_rule']=dict(planned_cases=36,completed=7,failed=1,not_started_after_stop=28,candidate_promoted=False,reason='actual busy failure and unresolved multi-scene timing variation')
    queue=[]
    for version in ('v4','v5'):
        root=OUT/f'interaction-perf-queue-{version}'; manifest=read(root/'manifest.json')
        records=rows(root/'frames.jsonl'); assert len(records)==6264 and not manifest['failures']
        for batch in range(3):
            for style in ('uniform','vector'):
                for n in (0,100000):
                    for policy in ('async','completion'):
                        group=[r for r in records if r['phase']=='hot' and (r['batch'],r['style'],r['N'],r['policy'])==(batch,style,n,policy)]
                        assert len(group)==240
                        item=dict(version=version,batch=batch,style=style,N=n,policy=policy,submit_ms=quantiles([r['submit_ns']/1e6 for r in group]))
                        if policy=='completion': item['completion_ms']=quantiles([r['completion_ns']/1e6 for r in group])
                        if version=='v5':
                            item['retained_submissions_max']=max(r['retained_after'] for r in group)
                            item['pinned_glyph_keys_max']=max(r['pinned_glyph_keys'] for r in group)
                            assert item['retained_submissions_max']<=3
                        queue.append(item)
    result['queue']=queue
    req['E0_endpoints']=dict(exact_setter_entry=True,queue_completion='separate diagnostic policy',v4_counter_erratum='retained_before/after were glyph key counts, not queue depth',v5_counter_corrected=True,GPU_timestamp='NOT_MEASURED',present='NOT_MEASURED',scanout='NOT_MEASURED')
    protocol=(OUT/'interaction-perf-c10-protocol.log').read_text(encoding='utf-8-sig')
    assert '31 passed; 0 failed; 0 ignored' in protocol
    native=[]
    for path in [OUT/'interaction-perf-c10-warm.log',*[OUT/f'interaction-perf-c10-cold-{b}.log' for b in range(3)],OUT/'interaction-perf-c10-drag.log']:
        for line in path.read_text(encoding='utf-8-sig').splitlines():
            if not line.startswith('raw,'): continue
            parts=line.split(',')
            if 'warm' in path.name:
                _,workload,n,batch,cell,phase,frame,value=parts
                native.append(dict(source=path.name,workload=workload,N=int(n),batch=int(batch),cell=int(cell),phase=phase,frame=int(frame),ms=float(value)))
            elif 'cold' in path.name:
                _,workload,n,cell,phase,frame,value=parts
                native.append(dict(source=path.name,workload=workload,N=int(n),batch=int(path.stem[-1]),cell=int(cell),phase=phase,frame=int(frame),ms=float(value)))
            else:
                _,n,batch,orbit,frame,submit,complete=parts
                for phase,value in [('submit',submit),('completion',complete)]:
                    native.append(dict(source=path.name,workload='orbit' if orbit=='true' else 'drag',N=int(n),batch=int(batch),cell=None,phase=phase,frame=int(frame),ms=float(value)))
    assert len(native)==2160+8640+2880
    with (args.output/'native-frames.csv').open('w',newline='',encoding='utf-8') as stream:
        writer=csv.DictWriter(stream,fieldnames=list(native[0])); writer.writeheader(); writer.writerows(native)
    groups=defaultdict(list)
    for r in native: groups[(r['workload'],r['N'],r['batch'],r['cell'],r['phase'])].append(r['ms'])
    result['native_C10']=[dict(workload=k[0],N=k[1],batch=k[2],cell=k[3],phase=k[4],ms=quantiles(v)) for k,v in groups.items()]
    req['E2_native_isolation']=dict(protocol_tests=31,raw_rows=len(native),window_timing='NOT_RERUN; standard 2D cannot call C10 picker',ids='scan/tiles full hit-ID equality and selected/cycled overlap asserted in native probes and protocol tests',sample_count_GPU=1,diameter_px=22,not_comparable_to_standard_2D=True)
    result['status']='AUDITED_EXPERIMENT_DELIVERABLES; CANDIDATE_BLOCKED_NOT_PROMOTED'
    (args.output/'results.json').write_text(json.dumps(result,indent=2),encoding='utf-8')
    print(result['status'])

if __name__=='__main__': main()
