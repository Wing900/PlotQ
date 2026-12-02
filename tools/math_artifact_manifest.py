"""Record a built wheel and source identity without importing product code."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import zipfile


def digest(data):
    return hashlib.sha256(data).hexdigest()


def main():
    parser = argparse.ArgumentParser(__doc__)
    parser.add_argument("wheel", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--evidence-root", type=Path, action="append",
                        help="Evidence trees to hash; defaults to output/math-engine")
    parser.add_argument("--source", type=Path, action="append", default=[],
                        help="Additional repository source paths to include")
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[1]
    if args.output.exists():
        parser.error("manifest exists; retain old provenance and choose a new name")
    def git(*arguments):
        return subprocess.check_output(["git", *arguments], cwd=root, text=True).strip()
    changed = git("diff", "--name-only").splitlines()
    new = git("ls-files", "--others", "--exclude-standard", "python", "src-core",
              "examples/interactive_math", "examples/math_*", "tools/math_*",
              "tools/run_math_example.ps1",
              "tests/python/test_math_*", "reports/math-*.md").splitlines()
    extra_sources = []
    for source in args.source:
        resolved = (root / source).resolve()
        if not resolved.is_relative_to(root) or not resolved.is_file():
            parser.error(f"source must be a repository file: {source}")
        extra_sources.append(resolved.relative_to(root).as_posix())
    sources = sorted(set(changed + new + ["Cargo.lock", "pyproject.toml"] + extra_sources))
    manifest = {"head": git("rev-parse", "HEAD"), "dirty": git("status", "--porcelain"),
        "python": sys.version, "wheel": str(args.wheel), "wheel_sha256": digest(args.wheel.read_bytes()),
        "source_sha256": {p: digest((root/p).read_bytes()) for p in sources if (root/p).is_file()},
        "wheel_members": {}, "python_source_match": {}, "status": "IDENTITY_RECORD_SEE_ACCEPTANCE_REPORT"}
    with zipfile.ZipFile(args.wheel) as archive:
        for name in archive.namelist():
            if name.endswith("/"):
                continue
            checksum = digest(archive.read(name))
            manifest["wheel_members"][name] = checksum
            if name.startswith("matplotlib_gx/") and name.endswith((".py", ".pyi")):
                source = root / "python" / name
                manifest["python_source_match"][name] = source.is_file() and digest(source.read_bytes()) == checksum
    manifest["logs"] = {str(p.relative_to(root)): digest(p.read_bytes())
        for p in [*root.glob("reports/math-*.log"), *root.glob("output/math-engine/*.log")]}
    evidence = []
    for evidence_root in args.evidence_root or [Path("output/math-engine")]:
        evidence_root = root / evidence_root
        if not evidence_root.is_dir():
            parser.error(f"missing evidence root: {evidence_root}")
        evidence.extend(p for p in evidence_root.rglob("*")
                        if p.is_file() and p.suffix in (".json", ".jsonl", ".png", ".txt", ".log")
                        and not any(part.startswith(("artifact", "wheels", "release"))
                                    for part in p.relative_to(evidence_root).parts[:-1]))
    manifest["evidence_sha256"] = {str(p.relative_to(root)): digest(p.read_bytes())
                                 for p in evidence if p.resolve() != args.output.resolve()}
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with args.output.open("x", encoding="utf-8") as output:
        json.dump(manifest, output, indent=2, ensure_ascii=False)
    if not all(manifest["python_source_match"].values()):
        raise SystemExit("wheel Python sources differ from worktree; see manifest")
    print(f"Recorded {len(sources)} source paths and {len(manifest['wheel_members'])} wheel members")


if __name__ == "__main__":
    main()
