"""Require all ten exact general-marker methods on an isolated real wheel."""
import argparse,json,os,re,subprocess,sys
from pathlib import Path
from tools.c07_binding_check import ROOT,unpack_wheel
from tools.c07_drawing_check import inventory
REQUIRED={'test_marker_path_c07_product.MarkerPaths':(
 'test_builtin_glyph_catalog_and_fixed_pixel_marker',
 'test_custom_path_affine_marker_transform',
 'test_compound_nonzero_self_crossing_and_mathtext_path',
 'test_half_fill_direction_alpha_and_global_point_order',
 'test_scatter_half_markerstyle_uses_official_primary_only',
 'test_set_marker_fillstyle_original_vertices_and_markevery',
 'test_vector_scatter_masks_colors_size_and_updates',
 'test_style_view_dpi_residency_and_lifecycle',
 'test_mixed_order_clip_and_failed_draw_preserves_pixels',
),'test_marker_path_c07_boundary.MarkerPathBoundary':('test_owned_strides_invalid_atomic_budget_and_close',)}
def main():
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('--wheel',type=Path,required=True);p.add_argument('--output',type=Path,required=True);a=p.parse_args()
 expected=ROOT/'.venv-baseline/Scripts/python.exe'
 if Path(sys.executable).resolve()!=expected.resolve():raise RuntimeError('use baseline interpreter')
 before=inventory();meta=unpack_wheel(a.wheel,a.output);out=a.output.resolve()
 env=os.environ.copy();env.update(PYTHONPATH=meta['artifact'],GX_BINDING_ARTIFACT=meta['artifact'],PYTHONNOUSERSITE='1',MPLCONFIGDIR=str(out/'mplconfig'))
 command=[str(expected),'-m','unittest','discover','-s','tests/python','-p','test_marker_path_c07_*.py','-v']
 r=subprocess.run(command,cwd=ROOT,env=env,capture_output=True,text=True,timeout=240);log=r.stdout+r.stderr
 (out/'product-tests.txt').write_text(log,encoding='utf-8')
 required=[f'{c}.{n}'for c,names in REQUIRED.items()for n in names];match=re.search(r'^Ran (\d+) tests? in ',log,re.MULTILINE);count=int(match[1])if match else 0
 skipped='... skipped 'in log or 'skipped='in log;after=inventory()
 code=r.returncode or int(count!=len(required)or skipped or before!=after or not all(f'({name}) ... ok'in log for name in required))
 meta.update(command=command,returncode=code,test_count=count,required_tests=required,skipped=skipped,baseline_unchanged=before==after,baseline_inventory=before,
 source_commit=subprocess.check_output(['git','rev-parse','HEAD'],cwd=ROOT,text=True).strip(),source_status=subprocess.check_output(['git','status','--porcelain'],cwd=ROOT,text=True).splitlines())
 (out/'evidence.json').write_text(json.dumps(meta,ensure_ascii=False,indent=2,allow_nan=False)+'\n',encoding='utf-8');print(log,end='');return code
if __name__=='__main__':raise SystemExit(main())
