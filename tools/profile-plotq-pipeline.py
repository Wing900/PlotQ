"""Compare double and triple buffering using the existing local wave-lab scene."""
import json
import shutil
import statistics
import subprocess
import tempfile
import time
from pathlib import Path

from build_plotq_video import ROOT, build_video
from plotq_profile_common import decoded_hashes


def main():
    source = ROOT / "tmp/wave-lab"
    out = Path(tempfile.mkdtemp(prefix="video-pipeline-", dir=ROOT / "output"))
    print(out, flush=True)
    (out / "src").mkdir()
    shutil.copytree(source / "assets", out / "assets")
    shutil.copy(source / "src/main.rs", out / "src")
    shutil.copy(Path(__file__).with_suffix(".rs"), out / "src/bench.rs")
    shutil.copy(ROOT / "Cargo.lock", out)
    # Keep the output path separate from the interactive demo binary.
    manifest = (source / "Cargo.toml").read_text(encoding="utf-8")
    manifest = manifest.replace("gx-wave-lab", "plotq-pipeline-probe").replace(
        "default-features = false", 'features = ["bundled-font"]')
    (out / "Cargo.toml").write_text(manifest, encoding="utf-8")
    exe, = build_video(["--offline", "--features", "diagnostics", "--manifest-path",
                        str(out / "Cargo.toml")], out / "build.json")
    modes = ["two", "three"]
    results = []
    for scene in ["waves", "dot"]:
        for iteration in range(3):
            for mode in (modes if iteration % 2 == 0 else reversed(modes)):
                folder = out / f"{scene}-{mode}-{iteration}"
                folder.mkdir()
                start = time.perf_counter()
                subprocess.run([exe, "--benchmark", str(folder), scene, mode], timeout=180, check=True)
                wall = time.perf_counter() - start
                capture, finish = map(float, (folder / "times.txt").read_text().split())
                results.append(dict(scene=scene, mode=mode, iteration=iteration, wall=wall,
                                    capture=capture, finish=finish))
                print(folder.name, round(wall, 3), flush=True)
                (out / "results.json").write_text(json.dumps(results, indent=2))
    for scene in ["waves", "dot"]:
        reference = decoded_hashes(out / f"{scene}-two-0/video.mp4")
        for mode in modes:
            for i in range(3):
                video = out / f"{scene}-{mode}-{i}/video.mp4"
                if decoded_hashes(video) != reference:
                    raise RuntimeError(f"decoded frame mismatch in {video}")
            wall = statistics.median(r["wall"] for r in results if r["scene"] == scene and r["mode"] == mode)
            print(scene, mode, round(wall, 3), round(600 / wall, 1), "decoded frames match", flush=True)


if __name__ == "__main__":
    main()
