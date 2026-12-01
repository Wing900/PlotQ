"""Mandatory exact curved/compound product catalog from an isolated real wheel."""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import sys
from tools.c07_binding_check import ROOT, unpack_wheel
from tools.c07_drawing_check import inventory

REQUIRED = {
    'test_curves_c07_product.CurveContracts': (
        'test_pie_official_wedges_labels_and_updates',
        'test_wedge_annulus_and_ellipse_curves',
        'test_compound_winding_holes_islands_and_dummy',
        'test_contour_lines_and_filled_hole_cmap',
        'test_quadratic_cubic_boundary_and_failed_replacement',
    ),
    'test_curves_c07_boundary.CurveBoundary': (
        'test_native_strides_ownership_scale_and_revision',
        'test_native_invalid_types_and_failed_create_are_atomic',
        'test_contour_official_cmap_clim_update_clear',
        'test_circle_zoom_retains_source_and_hidden_outline_refresh',
    ),
}

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--wheel',type=Path,required=True)
    parser.add_argument('--output',type=Path,required=True)
    args=parser.parse_args();expected=ROOT/'.venv-baseline/Scripts/python.exe'
    if Path(sys.executable).resolve()!=expected.resolve(): raise RuntimeError('use baseline interpreter')
    before=inventory();metadata=unpack_wheel(args.wheel,args.output);out=args.output.resolve()
    env=os.environ.copy();env.update(PYTHONPATH=metadata['artifact'],PYTHONNOUSERSITE='1',MPLCONFIGDIR=str(out/'mplconfig'))
    command=[str(expected),'-m','unittest','discover','-s','tests/python','-p','test_curves_c07_*.py','-v']
    result=subprocess.run(command,cwd=ROOT,env=env,capture_output=True,text=True,timeout=180)
    log=result.stdout+result.stderr;(out/'product-tests.txt').write_text(log,encoding='utf-8')
    required=[f'{cls}.{name}' for cls,names in REQUIRED.items()for name in names]
    exact=all(f'({identity}) ... ok' in log for identity in required)
    match=re.search(r'^Ran (\d+) tests? in ',log,re.MULTILINE);count=int(match[1])if match else 0
    skipped='... skipped 'in log or 'skipped='in log
    after=inventory();code=result.returncode or int(not exact or count!=len(required)or skipped or before!=after)
    metadata.update(command=command,returncode=code,test_count=count,required_tests=required,skipped=skipped,
                    baseline_unchanged=before==after,baseline_inventory=before,
                    profile='official affine curved patches and noncrossing compound nonzero paths/contours',
                    source_commit=subprocess.check_output(['git','rev-parse','HEAD'],cwd=ROOT,text=True).strip(),
                    source_status=subprocess.check_output(['git','status','--porcelain'],cwd=ROOT,text=True).splitlines())
    (out/'evidence.json').write_text(json.dumps(metadata,ensure_ascii=False,indent=2,allow_nan=False)+'\n',encoding='utf-8')
    print(log,end='');print('Evidence:',out/'evidence.json');return code

if __name__=='__main__':raise SystemExit(main())
