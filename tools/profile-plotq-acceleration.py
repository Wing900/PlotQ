"""Run the offscreen acceleration benchmark. Only the temporary crate exposes readback."""
import csv
import shutil
import statistics
import subprocess
import tempfile
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def summarize(path):
    samples = defaultdict(list)
    with path.open(encoding="utf-8") as stream:
        for name, _, index, elapsed, update, upload in csv.reader(stream):
            if int(index) >= (1 if name.startswith("init") else 10):
                samples[name].append((int(elapsed)/1e6, int(update)/1e6, int(upload)))
    print("case,n,p50_ms,p95_ms,update_or_init_ms,point_bytes")
    for name, rows in samples.items():
        times, updates, uploads = zip(*rows)
        p95 = statistics.quantiles(times, n=100, method="inclusive")[94]
        print(f"{name},{len(rows)},{statistics.median(times):.4f},{p95:.4f},"
              f"{statistics.median(updates):.4f},{statistics.median(uploads):.0f}")


def main():
    source = ROOT / "src-core/plotq"
    out = Path(tempfile.mkdtemp(prefix="acceleration-", dir=ROOT / "output"))
    print(out, flush=True)
    for folder in ("src", "assets"):
        shutil.copytree(source / folder, out / folder)
    manifest = (source / "Cargo.toml").read_text(encoding="utf-8").split("[dev-dependencies]")[0]
    manifest = manifest.replace("../plotq-core", "../../src-core/plotq-core")
    manifest = manifest.replace("edition.workspace = true", 'edition = "2024"')
    manifest = manifest.replace("rust-version.workspace = true", "").replace("publish.workspace = true", "")
    (out / "Cargo.toml").write_text(manifest + "\n[workspace]\n", encoding="utf-8")
    shutil.copy(ROOT / "Cargo.lock", out)
    with (out / "src/lib.rs").open("a", encoding="utf-8") as lib:
        lib.write("\nimpl Canvas { pub fn probe(&self) -> &plotq_core::render::OffscreenRenderer { &self.renderer } }\n")
    shutil.copy(Path(__file__).with_suffix(".rs"), out / "src/main.rs")
    with (out / "data.csv").open("wb") as data, (out / "log").open("wb") as log:
        subprocess.run(["cargo", "run", "--offline", "--release", "--manifest-path",
                        str(out / "Cargo.toml")], cwd=ROOT, stdout=data, stderr=log, check=True)
    summarize(out / "data.csv")


if __name__ == "__main__":
    main()
