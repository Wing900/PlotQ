"""Checked x86-64 video builds. Never start the resulting application."""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
TOOLS = ROOT / "output/build-tools"


def video_environment():
    env = os.environ.copy()
    if "OPENH264_NO_ASM" in env:
        raise RuntimeError("Unset OPENH264_NO_ASM for an optimized video build.")
    local = TOOLS / "nasm-2.16.03/nasm-2.16.03/nasm.exe"
    nasm = env.get("NASM") or (str(local) if local.is_file() else "nasm")
    executable = shutil.which(nasm)
    if not executable:
        raise RuntimeError("NASM missing. Set NASM to its executable or install it on PATH.")
    env["NASM"] = os.path.abspath(executable)
    home = Path(env.get("CARGO_HOME") or Path.home() / ".cargo").absolute()
    if os.name == "nt" and not str(home).isascii():
        alias = TOOLS / "cargo-home"
        if not str(alias).isascii():
            raise RuntimeError("NASM needs an ASCII Cargo path. Set CARGO_HOME to an ASCII alias.")
        if not alias.exists():
            TOOLS.mkdir(parents=True, exist_ok=True)
            subprocess.run(["powershell.exe", "-NoProfile", "-NonInteractive", "-Command",
                            "New-Item -ItemType Junction -Path $env:PLOTQ_ALIAS "
                            "-Target $env:PLOTQ_HOME -ErrorAction Stop | Out-Null"],
                           env=dict(env, PLOTQ_ALIAS=str(alias), PLOTQ_HOME=str(home)), check=True)
        if not alias.samefile(home):
            raise RuntimeError(f"{alias} does not point to {home}. Set an ASCII CARGO_HOME.")
        env["CARGO_HOME"] = str(alias)
    return env


def build_video(cargo_args, receipt):
    env = video_environment()
    # Isolate native build scripts from artifacts previously built without NASM.
    target = ROOT / "output/build/video-nasm"
    receipt = Path(receipt)
    receipt.parent.mkdir(parents=True, exist_ok=True)
    command = ["cargo", "build", "--release", "--target-dir", str(target),
               "--message-format=json-render-diagnostics", *cargo_args]
    result = subprocess.run(command, cwd=ROOT, env=env, stdout=subprocess.PIPE,
                            text=True, encoding="utf-8", check=True)
    events = [json.loads(line) for line in result.stdout.splitlines() if line.strip()]
    native = [Path(e["out_dir"]) for e in events if e["reason"] == "build-script-executed"
              and "openh264-sys2" in e["package_id"]]
    if len(native) != 1:
        raise RuntimeError("Expected one OpenH264 native build. Check the video feature.")
    out = native[0]
    log = (out.parent / "output").read_text(encoding="utf-8", errors="replace")
    objects = sorted(p.name for p in out.glob("*.o") if "-" not in p.name and p.stat().st_size)
    fallbacks = [line for line in log.splitlines() if "not using any assembly" in line
                 or "NASM compilation disabled" in line]
    # OpenH264 0.9.10 emits 19 NASM objects on x86-64. Check the actual Cargo
    # artifact even on a cache hit, rather than assuming NASM on PATH was used.
    verified = len(objects) == 19 and not fallbacks
    binaries = [e["executable"] for e in events if e.get("executable")]
    info = dict(verified=verified, nasm=env["NASM"], native_output=str(out),
                assembly_objects=objects, fallback_messages=fallbacks, executables=binaries)
    receipt.write_text(json.dumps(info, indent=2, ensure_ascii=False), encoding="utf-8")
    if not verified:
        raise RuntimeError(f"OpenH264 NASM verification failed. See {receipt}")
    print(f"OpenH264: {len(objects)} assembly objects, no fallback. {receipt}", flush=True)
    return binaries


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--offline", action="store_true")
    parser.add_argument("--example", nargs="?", const="video", choices=("video", "conics", "brand"),
                        help="build a playground video example (default: video)")
    parser.add_argument("--diagnostics", action="store_true", help="include timing support in the library")
    args = parser.parse_args()
    flags = ["--locked"]
    if args.offline:
        flags.append("--offline")
    if args.example:
        if args.diagnostics:
            parser.error("--diagnostics applies to the library only")
        flags.extend(["--manifest-path", "playground/Cargo.toml", "--example", args.example, "--features", "video"])
    else:
        flags.extend(["-p", "plotq", "--features", "video-diagnostics" if args.diagnostics else "video"])
    kind = "example" if args.example == "video" else args.example
    if not kind:
        kind = "diagnostics" if args.diagnostics else "library"
    try:
        for exe in build_video(flags, ROOT / f"output/build/video-nasm/{kind}.json"):
            print(exe)
    except (RuntimeError, OSError, subprocess.CalledProcessError) as error:
        sys.exit(str(error))
