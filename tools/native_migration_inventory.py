"""Freeze frontend functions, direct calls and existing test names without imports.

This is a static inventory, not a call graph or an acceptance result. Read a
baseline zip to avoid concurrent implementation edits changing the baseline.
"""
from __future__ import annotations
import argparse
import ast
import hashlib
import json
from pathlib import Path
import subprocess
import zipfile

# Input/trigger/cost/replacement are manually reviewed module contracts. Exact
# per-function signatures, guards and calls below let reviewers refine them.
CONTRACTS = {
 'axis_layout': ('Axis, scale, locator/formatter, renderer', 'each visible axis draw; temporary same-frame reuse', 'O(T) ticks and label layout; repeated calls depend on shared axes', 'solve/axis + solve/axes/layout'),
 'semantics': ('Figure/Axes/Artist properties, native session authorities', 'validate and describe every draw; retire after collection', 'O(A+T+L) descriptors plus adapter-specific array scans', 'native figure coordinator + solve/axes/layout + text'),
 'composition': ('Figure membership/order, viewport, target generation', 'every draw including cold and failed retry', 'O(V+A); official lazy range/aspect solving', 'native figure inputs + render/chart/composition'),
 'backend': ('canvas size/DPI/font, Artist mutations, window events', 'draw/query/window scroll/close', 'O(A) stale publication; constant-size scroll range arithmetic', 'native query/interaction; retain API and callback dispatch'),
 'metrics': ('text/font/size/DPI', 'each layout request; per-frame font validation cache', 'O(L) metrics; font-height cache initialization', 'existing text/service + text/metrics'),
 'numeric_math': ('scientific notation string, font, DPI', 'layout requests; official parser caches internally', 'O(L) parse/glyph assembly on miss', 'existing text/numeric extended to frozen numeric grammar'),
 'scales': ('scale objects, line Path, data/axis transforms', 'every validation; positive finite scan on Path/log-dimension change', 'O(N) changed-path log validation; affine extraction otherwise', 'solve/transform native linear/log semantics'),
 'events': ('physical pointer, buttons/modifiers, window size', 'each OS event', 'constant-size coordinate conversion; official MouseEvent inverse and 3D callbacks', 'interaction + native query; Python callback delivery'),
 'windowing': ('window manager, timers and event queues', 'show/pump/timer/fire', 'O(W+timers), event scheduling', 'retain Python host lifecycle/callbacks; native window owns rendering'),
 'registry': ('Axes membership, kind, owner and generation budget', 'capture every attempted frame; commit after submit; close', 'O(V) set/membership operations', 'native figure identity/revisions; retain Python object identity map'),
 'artists/annotation': ('Annotation xy, coordinates, clip, text offset', 'visible annotation text every draw', 'constant-size coordinate/clip solving', 'native annotation positioning + text layout'),
 'artists/arrow': ('FancyArrowPatch connection/arrow style, patches, DPI, transform', 'first draw, stale, DPI/transform change, or patchA/B present', 'path geometry by official display solver; O(P)', 'native connection/arrow derived geometry'),
 'artists/quiver': ('U/V/mask/XY/angles, scale units, width/head/pivot, view/DPI', 'profile every draw; geometry on identity/style/view key change', 'O(N) vertex solve, transform, finite scan, per-arrow Path; scalar mapping every sync', 'native vector-field geometry + normalize/LUT'),
 'artists/line2d': ('Line2D/AxLine data, drawstyle, transforms and styles', 'sync each draw; official recache on source invalidation', 'O(N) recache/step/log; AxLine two endpoints on view change', 'native line semantic input + solve/transform'),
 'artists/linemarker': ('raw xy, markevery, marker style, affine/nonaffine transform', 'profile each draw; selection on xy/selection key; float sampling on view change', 'O(N) transform/sample/finite scan; O(K) markevery key bytes', 'native marker sampling + transform dependency'),
 'artists/pathcollection': ('offset/mask, sizes/face/edge/width, cmap/clim, marker shape', 'profile/finite/mask checks each draw; scalar mapping on stale; select on offsets change', 'O(N) stable scans possible; O(N) data/style selection and mapping on update', 'native collection admission + normalize/LUT + mask'),
 'artists/quadmesh': ('coordinates, scalar/RGBA array, cmap/clim, snap transform', 'profile each draw; colors on stale/array change; snap on view', 'O(N) coordinate mask/profile; O(N) colors and tobytes on invalidation', 'existing RenderGrid + native scalar mapping/snap input'),
 'artists/paths': ('Path vertices/codes, patch/collection styles, transform', 'profile and code classification each draw; seam geometry on Path identity change', 'O(P+Ncodes) stable validation; O(Nvertices) seam/dedup on update', 'existing RenderPath + native path admission/topology/style cycling'),
 'artists/fillbetween': ('FillBetween Paths, face/edge, offsets and transform', 'profile/code scan each draw; upload on Path identity/list change', 'O(P+Ncodes) checks; source descriptors on invalidation', 'native fill-between source derivation + existing fill admission'),
 'artists/axesimage': ('image array/mask, Normalize, colormap, extent/origin/alpha', 'profile/LUT each draw; data conversion and scan on array identity change', 'O(B) LUT bins every profile; O(Npixels) conversion/mask/Inf on update', 'existing image normalize/render + native LUT/mask admission'),
 'artists/rectangle': ('Rectangle geometry, affine transform, face/edge/width/DPI', 'validation and description every draw', 'O(1) two corners, bounds and four border strips per rectangle', 'native rectangle derived geometry'),
 'scene3d/scene': ('Axes3D limits/aspect/camera, artists, axis labels and target', 'each visible view; axes geometry on limits/DPI/visibility key', 'O(A+labels), official projection and inverse each draw; adapter data work', 'solve/camera3d + native axis decoration/query'),
 'scene3d/lines': ('Line3D XYZ arrays, style, stale and prior snapshot', 'source identity changed or stale; style validated every draw', 'O(N) mask/finite, column_stack and equality on dirty; constant metadata otherwise', 'native XYZ admission/mask/finite revisions'),
 'scene3d/collections': ('3D offsets/faces, invalid vertices, uniform styles', 'style/profile each draw; data/topology on stale or first draw', 'O(N) XYZ/equality; O(F*K) face mask/fan indices on update', 'native scatter/mesh admission and topology'),
}

def digest(data):
 return hashlib.sha256(data).hexdigest()

class Functions(ast.NodeVisitor):
 def __init__(self, source): self.source=source; self.scope=[]; self.rows=[]
 def visit_ClassDef(self,node):
  self.scope.append(node.name); self.generic_visit(node); self.scope.pop()
 def visit_FunctionDef(self,node):
  # Only direct body calls belong to this function; nested helpers get own row.
  calls=[]; guards=[]; operations=[]
  def walk(n):
   if n is not node and isinstance(n,(ast.FunctionDef,ast.AsyncFunctionDef,ast.ClassDef)): return
   if isinstance(n,ast.Call): calls.append({'line':n.lineno,'callee':ast.unparse(n.func)})
   if isinstance(n,ast.If): guards.append({'line':n.lineno,'condition':ast.unparse(n.test)})
   if isinstance(n,(ast.For,ast.While,ast.ListComp,ast.SetComp,ast.DictComp,ast.GeneratorExp,ast.BinOp)):
    operations.append({'line':n.lineno,'kind':type(n).__name__})
   for child in ast.iter_child_nodes(n): walk(child)
  walk(node)
  self.rows.append(dict(name='.'.join([*self.scope,node.name]),line=node.lineno,end_line=node.end_lineno,
    parameters=ast.unparse(node.args),calls=calls,conditions=guards,operations=operations,
    measured_call_count=None,measured_bytes=None,measured_ns=None,
    evidence='static-source; runtime frequency is conditional, not measured'))
  self.scope.append(node.name); self.generic_visit(node); self.scope.pop()
 visit_AsyncFunctionDef=visit_FunctionDef

def main():
 parser=argparse.ArgumentParser(description=__doc__)
 parser.add_argument('--snapshot',type=Path)
 parser.add_argument('--manifest',type=Path)
 parser.add_argument('--output',type=Path,required=True)
 args=parser.parse_args()
 root=Path(__file__).resolve().parents[1]
 if args.snapshot:
  with zipfile.ZipFile(args.snapshot) as archive:
   sources={name:archive.read(name) for name in archive.namelist()}
 else:
  names=subprocess.check_output(['git','ls-files','-c','-o','--exclude-standard','-z'],cwd=root).decode().split('\0')
  sources={name:(root/name).read_bytes() for name in set(names)-{''} if (root/name).is_file()}
 modules=[]; tests=[]
 for name,data in sorted(sources.items()):
  if name.startswith('python/matplotlib_gx/frontend/') and name.endswith('.py'):
   source=data.decode('utf-8-sig'); parsed=ast.parse(source); functions=Functions(source);functions.visit(parsed)
   module=name.removeprefix('python/matplotlib_gx/frontend/').removesuffix('.py')
   contract=CONTRACTS.get(module,('exports/error types','import','no numerical solver','retain boundary/export declarations'))
   modules.append(dict(path=name,sha256=digest(data),input=contract[0],trigger=contract[1],cost=contract[2],replacement=contract[3],functions=functions.rows,
     explicit_rejections=[{'line':n.lineno,'expression':ast.unparse(n.exc)} for n in ast.walk(parsed) if isinstance(n,ast.Raise) and n.exc is not None]))
  if name.startswith('tests/python/') and name.endswith('.py'):
   parsed=ast.parse(data.decode('utf-8-sig')); functions=Functions('');functions.visit(parsed)
   tests.append(dict(path=name,sha256=digest(data),tests=[{'name':f['name'],'line':f['line']} for f in functions.rows if f['name'].split('.')[-1].startswith('test_')],execution='NOT_RUN_BY_INVENTORY'))
 references=['README.md','reports/c07-2d-capability-map.md','reports/math-m2-m4-merge.md','reports/math-m6-merge.md','reports/gx-native-computation-replacement-plan.md']
 result=dict(schema_version=1,method='AST direct calls, guards and numerical/control syntax; no dynamic resolution or test execution',
  snapshot_sha256=digest(args.snapshot.read_bytes()) if args.snapshot else None,
  baseline=json.loads(args.manifest.read_text(encoding='utf-8')) if args.manifest else None,
  support_sources=[{'path':name,'sha256':digest(sources[name])} for name in references],modules=modules,test_catalog=tests)
 args.output.parent.mkdir(parents=True,exist_ok=True)
 args.output.write_text(json.dumps(result,ensure_ascii=False,indent=2)+'\n',encoding='utf-8')
 print(json.dumps({'modules':len(modules),'functions':sum(len(m['functions']) for m in modules),'test_files':len(tests),'test_functions':sum(len(t['tests']) for t in tests),'output':str(args.output)}))

if __name__=='__main__':main()
