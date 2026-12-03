"""Record the standalone whole-spacing FENV/errno contract probe."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--probe', type=Path, required=True)
parser.add_argument('--report', type=Path, required=True)
parser.add_argument('--cases', type=int, default=48)
args = parser.parse_args()
result = subprocess.run([str(args.probe.resolve())], check=True, text=True, capture_output=True)
rows = [json.loads(line) for line in result.stdout.splitlines()]
accepted = len(rows) == args.cases and all(row['status'] == 0 for row in rows)
args.report.write_text(json.dumps(dict(cases=len(rows), accepted=accepted, rows=rows,
    probe_sha256=hashlib.sha256(args.probe.read_bytes()).hexdigest()), indent=2)+'\n',
    encoding='utf-8', newline='\n')
print(dict(cases=len(rows), accepted=accepted))
if not accepted:
    raise SystemExit(1)
