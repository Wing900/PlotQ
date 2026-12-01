"""Require exact grid methods on an isolated real wheel; no install or skip."""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import sys
from tools.c07_binding_check import ROOT,unpack_wheel
from tools.c07_drawing_check import inventory

REQUIRED={
 'test_grid_c07_product.GridContracts':(
  'test_flat_official_quadmesh_mapping_and_updates',
  'test_nearest_auto_rgba_and_masked_faces',
  'test_pcolor_official_masks_paths_and_edges',
  'test_snap_view_reverse_dpi_and_close_retain_source',
  'test_order_clip_and_rejection_preserve_pixels',
  'test_concave_unstructured_cells_and_coordinate_masks',
 ),
 'test_grid_c07_boundary.GridBoundary':(
  'test_owned_strides_style_view_revision_and_close',
  'test_dtype_shape_mask_nonfinite_and_atomic_replacement',
  'test_snap_collapse_empty_colors_and_closed_authority',
 ),
}

def main():
 parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--wheel',type=Path,required=True);parser.add_argument('--output',type=Path,required=True)
 args=parser.parse_args();expected=ROOT/'.venv-baseline/Scripts/python.exe'
 if Path(sys.executable).resolve()!=expected.resolve():raise RuntimeError('use baseline interpreter')
 before=inventory();metadata=unpack_wheel(args.wheel,args.output);out=args.output.resolve()
 env=os.environ.copy();env.update(PYTHONPATH=metadata['artifact'],PYTHONNOUSERSITE='1',MPLCONFIGDIR=str(out/'mplconfig'))
 command=[str(expected),'-m','unittest','discover','-s','tests/python','-p','test_grid_c07_*.py','-v']
 result=subprocess.run(command,cwd=ROOT,env=env,capture_output=True,text=True,timeout=180)
 log=result.stdout+result.stderr;(out/'product-tests.txt').write_text(log,encoding='utf-8')
 required=[f'{cls}.{name}'for cls,names in REQUIRED.items()for name in names]
 exact=all(f'({name}) ... ok'in log for name in required)
 match=re.search(r'^Ran (\d+) tests? in ',log,re.MULTILINE);count=int(match[1])if match else 0
 skipped='... skipped 'in log or 'skipped='in log;after=inventory()
 code=result.returncode or int(not exact or count!=len(required)or skipped or before!=after)
 metadata.update(command=command,returncode=code,test_count=count,required_tests=required,skipped=skipped,baseline_unchanged=before==after,baseline_inventory=before,
                 profile='official flat/nearest/auto QuadMesh with bulk native snap and mapped/masked PolyQuadMesh',
                 source_commit=subprocess.check_output(['git','rev-parse','HEAD'],cwd=ROOT,text=True).strip(),
                 source_status=subprocess.check_output(['git','status','--porcelain'],cwd=ROOT,text=True).splitlines())
 (out/'evidence.json').write_text(json.dumps(metadata,ensure_ascii=False,indent=2,allow_nan=False)+'\n',encoding='utf-8')
 print(log,end='');print('Evidence:',out/'evidence.json');return code

if __name__=='__main__':raise SystemExit(main())
