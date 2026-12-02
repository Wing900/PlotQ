"""Candidate-only published Python contracts, all GPU work sequential."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

def main():
    p=argparse.ArgumentParser(__doc__); p.add_argument('--wheel',type=Path,required=True); p.add_argument('--artifact',type=Path,required=True); p.add_argument('--output',type=Path,required=True)
    args=p.parse_args(); args.output.mkdir(parents=True,exist_ok=False)
    root=Path(__file__).resolve().parents[2]; records=[]
    catalogs=[('standard','tools.c07_drawing_check',None),('scatter','tools.c07_drawing_check','--scatter'),('bars','tools.c07_drawing_check','--bars'),('images','tools.c07_drawing_check','--images'),('fills','tools.c07_drawing_check','--fills'),('two-d','tools.c07_drawing_check','--two-d'),('alpha','tools.c07_alpha_check',None),('grid','tools.c07_grid_check',None),('curves','tools.c07_curves_check',None)]
    try:
        for name,module,flag in catalogs:
            command=[sys.executable,'-m',module,'--wheel',str(args.wheel),'--output',str(args.output/name)]
            if flag: command.append(flag)
            result=subprocess.run(command,cwd=root,capture_output=True,text=True)
            (args.output/(name+'.log')).write_text(result.stdout+result.stderr,encoding='utf-8')
            records.append(dict(name=name,command=command,returncode=result.returncode))
            if result.returncode: raise RuntimeError(name+' regression failed')
        env=os.environ.copy(); env.update(PYTHONPATH=str(args.artifact.resolve()),PYTHONNOUSERSITE='1')
        for pattern in ('test_math_engine_product.py','test_math_log_product.py'):
            command=[sys.executable,'-m','unittest','discover','-s','tests/python','-p',pattern,'-v']
            result=subprocess.run(command,cwd=root,env=env,capture_output=True,text=True)
            (args.output/(pattern+'.log')).write_text(result.stdout+result.stderr,encoding='utf-8')
            records.append(dict(name=pattern,command=command,returncode=result.returncode,source_sha256=hashlib.sha256((root/'tests/python'/pattern).read_bytes()).hexdigest()))
            if result.returncode: raise RuntimeError(pattern+' regression failed')
    finally:
        (args.output/'summary.json').write_text(json.dumps(records,indent=2),encoding='utf-8')

if __name__=='__main__': main()
