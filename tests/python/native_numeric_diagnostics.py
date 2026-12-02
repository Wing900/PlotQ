"""Independent NumPy error-policy publication oracle, including C stderr output."""
import argparse
import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import warnings
import numpy as np

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT/'tests/fixtures/numeric-diagnostics.json'


def worker(case, provider):
    events = []
    class Sink:
        def write(self, text):
            events.append(['log', text])
    def callback(description, flags):
        events.append(['call', description, flags])
        if case.get('callback_mutates'):
            np.seterr(all='raise')
        if case.get('callback_raises'):
            raise RuntimeError('user callback stopped')
    policy = dict(all=case['mode'])
    policy.update(case.get('policy', {}))
    np.seterr(**policy)
    callback_kind = case.get('callback', 'normal')
    np.seterrcall(None if callback_kind == 'missing' else Sink() if case['mode']=='log' else callback)
    if provider:
        spec = importlib.util.spec_from_file_location('diagnostics_provider', ROOT/'python/matplotlib_gx/frontend/numeric_diagnostics.py')
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        execute = lambda: module.publish([(case['operation'], case['flags'], case.get('ignored', 0))])
    else:
        def execute():
            ignored = case.get('ignored',0)
            local = {name:'ignore' for bit,name in ((1,'divide'),(2,'over'),(4,'under'),(8,'invalid')) if ignored&bit}
            with np.errstate(**local):
                if case['flags'] == 9:
                    np.divide([1., 0.], [0., 0.])
                elif case['flags'] == 10:
                    np.multiply([1e308, np.inf], [1e308, 0.])
                elif case['flags'] == 12:
                    np.multiply([1e-300, np.inf], [1e-300, 0.])
                else:
                    raise AssertionError('unknown operation fixture')
    error = None
    with warnings.catch_warnings(record=True) as caught:
        warnings.simplefilter('error' if case.get('warning_error') else 'always')
        try:
            execute()
        except Exception as exc:
            error = [type(exc).__name__, str(exc)]
    return dict(events=events, warnings=[[type(w.message).__name__, str(w.message)] for w in caught],error=error)


def cases():
    for mode in ('ignore','warn','raise','call','print','log'):
        for flags,operation in ((9,'divide'),(10,'multiply'),(12,'multiply')):
            yield dict(mode=mode,flags=flags,operation=operation)
        for ignored in (1,8,9):
            yield dict(mode=mode,flags=9,operation='divide',ignored=ignored)
    for mode in ('call','log'):
        yield dict(mode=mode,flags=9,operation='divide',callback='missing')
    yield dict(mode='call',flags=9,operation='divide',callback_mutates=True)
    yield dict(mode='call',flags=9,operation='divide',callback_raises=True)
    yield dict(mode='warn',flags=9,operation='divide',warning_error=True)
    yield dict(mode='call',flags=9,operation='divide',policy=dict(divide='ignore'))
    yield dict(mode='print',flags=9,operation='divide',policy=dict(invalid='raise'))


def evaluate(case, provider):
    command = [sys.executable, str(Path(__file__).resolve()), '--worker', json.dumps(case)]
    if provider:command.append('--provider')
    result = subprocess.run(command,capture_output=True,text=True,encoding='utf-8',check=True)
    return dict(result=json.loads(result.stdout),stderr=result.stderr)


def main():
    parser=argparse.ArgumentParser()
    parser.add_argument('--capture',action='store_true')
    parser.add_argument('--worker')
    parser.add_argument('--provider',action='store_true')
    args=parser.parse_args()
    if args.worker:
        print(json.dumps(worker(json.loads(args.worker),args.provider)))
        return
    if args.capture:
        rows=[dict(case=case,expected=evaluate(case,False)) for case in cases()]
        FIXTURE.write_text(json.dumps(rows,indent=2)+'\n',encoding='utf-8',newline='\n')
        print('captured',len(rows),'error policy cases')
        return
    rows=json.loads(FIXTURE.read_text(encoding='utf-8'))
    for index,row in enumerate(rows):
        actual=evaluate(row['case'],True)
        assert actual==row['expected'],(index,row['case'],actual,row['expected'])
    print('verified',len(rows),'error policy cases including raw C stderr')


if __name__=='__main__':main()
