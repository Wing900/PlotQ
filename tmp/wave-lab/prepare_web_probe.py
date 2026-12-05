"""Freeze the in-progress Web backend; never modify its owning worktree."""
from pathlib import Path
import json
import shutil
import hashlib

root = Path(__file__).resolve().parents[2]
source = Path('D:/project_2/PlotCat-worktrees/plotq-web')
probe = root / 'tmp/wave-web-probe'
snapshot = probe / 'engine'
snapshot.mkdir(parents=True, exist_ok=True)
files = []
for name in ('plotq', 'plotq-core'):
    directory = source / 'src-core' / name
    target = snapshot / 'src-core' / name
    shutil.copytree(directory, target, ignore=shutil.ignore_patterns('target'), dirs_exist_ok=True)
    for path in directory.rglob('*'):
        if path.is_file() and 'target' not in path.parts:
            files.append({'path': str(path.relative_to(source)), 'sha256': hashlib.sha256(path.read_bytes()).hexdigest()})
(probe / 'snapshot.json').write_text(json.dumps(files, indent=2), encoding='utf-8')
(snapshot / 'Cargo.toml').write_text('''[workspace]
members = ["src-core/plotq", "src-core/plotq-core"]
resolver = "3"
[workspace.package]
edition = "2024"
rust-version = "1.99"
publish = false
[workspace.lints.rust]
unsafe_code = "forbid"
missing_docs = "warn"
[workspace.lints.clippy]
unwrap_used = "warn"
expect_used = "warn"
''', encoding='utf-8')
# Apply the already-built optional image/fill boundaries to this frozen copy.
for name in ('init.rs', 'context.rs', 'scene.rs'):
    shutil.copy2(root / 'src-core/plotq/src' / name, snapshot / 'src-core/plotq/src' / name)
manifest = snapshot / 'src-core/plotq/Cargo.toml'
text = manifest.read_text(encoding='utf-8')
text = text.replace('[features]\n', '[features]\ndefault = ["image", "fill"]\nimage = ["plotq-core/gpu-image"]\nfill = ["plotq-core/gpu-fill"]\n')
text = text.replace('["gpu-marker", "gpu-fill", "gpu-image", "text"]', '["gpu-marker", "text"]')
manifest.write_text(text, encoding='utf-8')
(probe / 'src').mkdir(exist_ok=True)
(probe / 'assets').mkdir(exist_ok=True)
shutil.copy2(root / 'tmp/wave-lab/assets/Waves-DejaVuSans.ttf', probe / 'assets/Waves-DejaVuSans.ttf')
shutil.copy2(source / 'Cargo.lock', probe / 'Cargo.lock')
(probe / 'Cargo.toml').write_text('''[package]
name = "plotq-waves-web-probe"
version = "0.1.0"
edition = "2024"
publish = false
[workspace]
[lib]
crate-type = ["cdylib"]
[features]
video = []
diagnostics = []
[dependencies]
plotq = { path = "engine/src-core/plotq", default-features = false, features = ["web"] }
plotq-core = { path = "engine/src-core/plotq-core", features = ["web"] }
wasm-bindgen = "=0.2.130"
wasm-bindgen-futures = "=0.4.80"
web-sys = { version = "=0.3.107", features = ["HtmlCanvasElement"] }
[profile.release]
opt-level = "s"
lto = "fat"
codegen-units = 1
panic = "abort"
strip = "symbols"
''', encoding='utf-8')
text = (root / 'tmp/wave-lab/src/main.rs').read_text(encoding='utf-8')
start = text.index('fn app(')
end = text.index('\nconst COLORS:', start)
text = text[:start] + '''fn app(title: &str, width: u32, height: u32) -> App {
    let face = FontFaceRecord {
        role: FontRole::Primary,
        family: "DejaVu Sans".into(),
        path: "embedded:waves.ttf".into(),
        sha256: "782d8a41f27fc242e988b20fd7e1a8af97b3e4e77d8c938066a9c8b966d98d8f".into(),
        face_index: 0,
        weight: 400,
        license: "Bitstream Vera / DejaVu".into(),
        covers_han: false,
    };
    let manifest = FontManifest::new()
        .with_face_bytes(face, &include_bytes!("../assets/Waves-DejaVuSans.ttf")[..])
        .expect("fixed experiment font metadata");
    App::new(title, width, height).fonts(manifest)
}
''' + text[end:]
text = text[:text.index('fn main()')] + '''use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct WebExperiment {
    runtime: Box<dyn WebRuntimeControl>,
}
#[wasm_bindgen]
impl WebExperiment {
    pub fn frame(&mut self, now: f64) -> Result<(), JsValue> {
        self.runtime.on_frame(now).map_err(|e| JsValue::from_str(&e.to_string()))
    }
    pub fn resize(&mut self, width: u32, height: u32, dpr: f64) -> Result<(), JsValue> {
        self.runtime.resize(width, height, dpr).map_err(|e| JsValue::from_str(&e.to_string()))
    }
    pub fn frames(&self) -> u64 { self.runtime.frame_presented() }
}
#[wasm_bindgen]
pub async fn start(canvas: web_sys::HtmlCanvasElement) -> Result<WebExperiment, JsValue> {
    let runtime = app("PlotQ · Waves", 1280, 800)
        .background(Color::rgba(253, 253, 250, 255))
        .run_on_canvas(canvas, |ctx| setup(ctx, Model::default()), State::update)
        .await.map_err(|e| JsValue::from_str(&e.to_string()))?;
    Ok(WebExperiment { runtime })
}
'''
(probe / 'src/lib.rs').write_text(text, encoding='utf-8')
print(probe)
