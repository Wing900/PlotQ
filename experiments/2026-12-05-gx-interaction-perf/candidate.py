"""Create a separately reviewable single-variable Python wheel experiment."""
import argparse
import base64
import csv
import difflib
import hashlib
import io
import json
from pathlib import Path
import zipfile

def main():
    p=argparse.ArgumentParser(__doc__); p.add_argument('--wheel',type=Path,required=True); p.add_argument('--output',type=Path,required=True)
    args=p.parse_args(); args.output.mkdir(parents=True,exist_ok=False)
    with zipfile.ZipFile(args.wheel) as z: files={n:z.read(n) for n in z.namelist()}
    name='matplotlib_gx/frontend/axis_layout.py'
    before=files[name].decode()
    after=Path(__file__).with_name('candidate_axis_layout.py').read_text(encoding='utf-8')
    files[name]=after.encode()
    (args.output/'candidate.patch').write_text(''.join(difflib.unified_diff(before.splitlines(True),after.splitlines(True),fromfile='a/python/'+name,tofile='b/python/'+name)),encoding='utf-8')
    record=next(n for n in files if n.endswith('.dist-info/RECORD'))
    buf=io.StringIO(newline=''); writer=csv.writer(buf)
    for n,b in files.items():
        if n!=record: writer.writerow([n,'sha256='+base64.urlsafe_b64encode(hashlib.sha256(b).digest()).rstrip(b'=').decode(),len(b)])
    writer.writerow([record,'','']); files[record]=buf.getvalue().encode()
    wheel=args.output/args.wheel.name
    with zipfile.ZipFile(wheel,'w',compression=zipfile.ZIP_DEFLATED) as z:
        for n,b in files.items(): z.writestr(n,b)
    with zipfile.ZipFile(wheel) as z: z.extractall(args.output/'artifact')
    (args.output/'identity.json').write_text(json.dumps(dict(base_wheel_sha256=hashlib.sha256(args.wheel.read_bytes()).hexdigest(),wheel_sha256=hashlib.sha256(wheel.read_bytes()).hexdigest(),changed_members=[name,record],native='BYTE_IDENTICAL_TO_BASE_WHEEL',method='Repackage release wheel with one Python module and updated RECORD; no native rebuild',status='EXPERIMENT_ONLY_NOT_MERGED'),indent=2),encoding='utf-8')

if __name__=='__main__': main()
