"""Verify declared native notices against the actual unmodified wheel archive."""
import argparse
from email.parser import BytesParser
import hashlib
import json
from pathlib import Path
import tomllib
import zipfile


def verify(wheel, root):
    patterns = tomllib.loads((root/'pyproject.toml').read_text(encoding='utf-8'))['project']['license-files']
    expected = {}
    for pattern in patterns:
        matches = [p for p in root.glob(pattern) if p.is_file()]
        assert matches, f'notice pattern has no files: {pattern}'
        for path in matches:
            path.resolve().relative_to(root.resolve())
            expected[path.relative_to(root).as_posix()] = path.read_bytes()
    with zipfile.ZipFile(wheel) as archive:
        metadata_names = [name for name in archive.namelist() if name.endswith('.dist-info/METADATA')]
        assert len(metadata_names) == 1, metadata_names
        metadata = BytesParser().parsebytes(archive.read(metadata_names[0]))
        declared = set(metadata.get_all('License-File', []))
        prefix = metadata_names[0].removesuffix('METADATA')+'licenses/'
        records = []
        for relative, data in sorted(expected.items()):
            assert relative in declared, f'missing metadata notice: {relative}'
            member = prefix+relative
            assert archive.read(member) == data, f'notice bytes changed: {relative}'
            records.append(dict(path=relative, sha256=hashlib.sha256(data).hexdigest()))
    return dict(wheel_sha256=hashlib.sha256(wheel.read_bytes()).hexdigest(),
                metadata_version=metadata['Metadata-Version'], notices=records)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--wheel', type=Path, required=True)
    parser.add_argument('--root', type=Path, default=Path(__file__).resolve().parents[1])
    parser.add_argument('--report', type=Path)
    args = parser.parse_args()
    report = verify(args.wheel, args.root)
    if args.report:
        args.report.write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8', newline='\n')
    print(f"{len(report['notices'])} native notice files match wheel metadata and archive bytes")


if __name__ == '__main__':
    main()
