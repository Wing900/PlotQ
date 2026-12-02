"""Create isolated diagnostic source tree; never mutate the product workspace."""
import argparse
import difflib
import hashlib
import json
import io
from pathlib import Path
import shutil
import subprocess
import zipfile

ROOT=Path(__file__).resolve().parents[2]

def main():
    p=argparse.ArgumentParser(__doc__); p.add_argument('--output',type=Path,required=True)
    p.add_argument('--baseline',type=Path,required=True)
    args=p.parse_args(); target=args.output.resolve(); target.mkdir(parents=True,exist_ok=False)
    baseline=json.loads((args.baseline/'manifest.json').read_text(encoding='utf-8'))
    archive=subprocess.check_output(['git','archive','--format=zip',baseline['head']],cwd=ROOT)
    with zipfile.ZipFile(io.BytesIO(archive)) as z: z.extractall(target)
    # Standalone Git context makes apply independent of the surrounding worktree.
    subprocess.run(['git','init','--quiet',str(target)],check=True)
    subprocess.run(['git','apply',str((args.baseline/'dirty.patch').resolve())],cwd=target,check=True)
    paths=baseline['untracked']
    hashes={}
    for name in paths:
        path=Path(name)
        if path.parts[0] in ('docs','docx','reports','tmp','.github'): continue
        source=ROOT/path
        if not source.is_file(): continue
        if path.parts[0] not in ('python','src-core','tests','tools','experiments'): continue
        recovered=ROOT/'output'/'interaction-perf-20261205-build'/('baseline-'+path.name)
        if recovered.is_file() and hashlib.sha256(recovered.read_bytes()).hexdigest()==paths[name]: source=recovered
        frozen=ROOT/'output/interaction-perf-diagnostic-source-v3'/path
        if frozen.is_file() and hashlib.sha256(frozen.read_bytes()).hexdigest()==paths[name]: source=frozen
        if hashlib.sha256(source.read_bytes()).hexdigest()!=paths[name]:
            if path.parts[0] in ('python','src-core'):
                # Python artifacts are authoritative; unused new M6 modules may
                # differ, so only restore wheel members below.
                if path.parts[0]=='src-core': raise ValueError('baseline native source changed: '+name)
            continue
        dest=target/path; dest.parent.mkdir(parents=True,exist_ok=True); shutil.copy2(source,dest)
        hashes[name]=hashlib.sha256(source.read_bytes()).hexdigest()
    # Restore every packaged frontend byte from the measured wheel, insulating
    # the experiment from concurrent M6 edits.
    for source in (args.baseline/'artifact'/'matplotlib_gx').rglob('*.py'):
        dest=target/'python'/'matplotlib_gx'/source.relative_to(args.baseline/'artifact'/'matplotlib_gx')
        dest.parent.mkdir(parents=True,exist_ok=True); shutil.copy2(source,dest)
    patches=[]
    def change(name,old,new):
        path=target/name; before=path.read_text(encoding='utf-8')
        assert before.count(old)==1,(name,old)
        after=before.replace(old,new)
        patches.extend(difflib.unified_diff(before.splitlines(True),after.splitlines(True),fromfile='a/'+name,tofile='b/'+name))
        path.write_text(after,encoding='utf-8')
    change('src-core/gx-python/Cargo.toml','[features]\n','[features]\nperf-diagnostics = ["matplotlib-gx-core/perf-diagnostics"]\n')
    change('src-core/gx-engine/Cargo.toml','[features]\n','[features]\nperf-diagnostics = []\n')
    name='src-core/gx-engine/src/render/primitives/marker/resources/mod.rs'
    change(name,'    pub descriptor_bytes: u64,','    pub descriptor_bytes: u64,\n    /// Diagnostic subset of descriptor traffic for per-point styles.\n    #[cfg(feature = "perf-diagnostics")]\n    pub style_bytes: u64,')
    change(name,'        self.descriptor_bytes = self.descriptor_bytes.saturating_add(other.descriptor_bytes);','        self.descriptor_bytes = self.descriptor_bytes.saturating_add(other.descriptor_bytes);\n        #[cfg(feature = "perf-diagnostics")]\n        { self.style_bytes = self.style_bytes.saturating_add(other.style_bytes); }')
    change(name,'                    stats.descriptor_bytes += self.uploads.stage_attributes(','                    let style_bytes = self.uploads.stage_attributes(')
    change(name,'                        &self.point_scratch,\n                    );','                        &self.point_scratch,\n                    );\n                    stats.descriptor_bytes += style_bytes;\n                    #[cfg(feature = "perf-diagnostics")]\n                    { stats.style_bytes += style_bytes; }')
    change('src-core/gx-python/src/rendering.rs','            result.set_item("marker_point_bytes", markers.point_bytes)?;','            result.set_item("marker_point_bytes", markers.point_bytes)?;\n            #[cfg(feature = "perf-diagnostics")]\n            {\n                result.set_item("marker_style_bytes", markers.style_bytes)?;\n                result.set_item("marker_descriptor_bytes", markers.descriptor_bytes - markers.style_bytes)?;\n                result.set_item("marker_uniform_bytes", markers.uniform_bytes)?;\n                result.set_item("marker_layout_rebuilds", markers.layout_rebuilds)?;\n            }')
    change('src-core/gx-python/src/rendering.rs','        result.set_item("submitted", true)?;','''        #[cfg(feature = "perf-diagnostics")]
        {
            if let Some(overlay) = renderer.resident_text() {
                let stats = overlay.stats();
                result.set_item("text_atlas_bytes_cumulative", stats.mask_bytes)?;
                result.set_item("text_atlas_uploads_cumulative", stats.mask_uploads)?;
                result.set_item("text_instance_bytes_cumulative", stats.instance_bytes)?;
                result.set_item("text_label_bytes_cumulative", stats.label_bytes)?;
                result.set_item("text_order_bytes_cumulative", stats.order_bytes)?;
            }
            let shape = service.shape_stats();
            let raster = service.raster_stats();
            result.set_item("text_shape_hits_cumulative", shape.hits)?;
            result.set_item("text_shape_misses_cumulative", shape.misses)?;
            result.set_item("text_raster_hits_cumulative", raster.hits)?;
            result.set_item("text_raster_misses_cumulative", raster.misses)?;
        }
        result.set_item("submitted", true)?;''')
    change('src-core/gx-python/src/rendering.rs',"    fn stats<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {",'''    #[cfg(feature = "perf-diagnostics")]
    fn diagnostic_wait(&self) -> PyResult<u64> {
        self.ensure_open()?;
        let renderer = self.renderer.as_ref().ok_or_else(|| runtime("target not configured"))?;
        let elapsed = renderer.wait_last_draw().map_err(runtime)?;
        Ok(elapsed.as_nanos() as u64)
    }
    fn stats<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {''')
    change('src-core/gx-python/src/rendering.rs','        d.set_item("closed", self.closed)?;','''        d.set_item("closed", self.closed)?;
        #[cfg(feature = "perf-diagnostics")]
        if let Some(renderer) = self.renderer.as_ref()
            && let Some(overlay) = renderer.resident_text()
        {
            d.set_item("text_pinned_glyph_keys", overlay.stats().outstanding)?;
            d.set_item("text_retained_submissions", overlay.diagnostic_submission_count())?;
        }''')
    change('src-core/gx-engine/src/render/primitives/text/resident/overlay.rs','    pub fn stats(&self) -> OverlayStats {','''    #[cfg(feature = "perf-diagnostics")]
    pub fn diagnostic_submission_count(&self) -> usize {
        self.atlas.in_flight_ids().len()
    }

    /// Cumulative overlay counters.
    pub fn stats(&self) -> OverlayStats {''')
    (target/'diagnostic.patch').write_text(''.join(patches),encoding='utf-8')
    (target/'source-manifest.json').write_text(json.dumps(hashes,indent=2),encoding='utf-8')

if __name__=='__main__': main()
