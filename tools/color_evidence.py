"""Record the frozen scalar-color batch and its independently unpacked wheel."""
import hashlib
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
FILES = [
    '.gitattributes', 'src-core/gx-engine/src/lib.rs', 'src-core/gx-python/src/lib.rs',
    'src-core/gx-python/src/color_mapping.rs',
    'python/matplotlib_gx/frontend/scalar_colors.py',
    *[f'python/matplotlib_gx/frontend/artists/{name}.py'
      for name in ('quiver', 'quadmesh', 'pathcollection', 'paths')],
    'tests/python/test_native_scalar_colors.py', 'tools/color_normalization_oracle.py',
    'reports/native-color-oracle.json', 'reports/native-color-domain.md',
    *[str(path.relative_to(ROOT)).replace('\\', '/')
      for path in sorted((ROOT/'src-core/gx-engine/src/color').glob('*.rs'))],
]


def sha(path): return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    wheel = ROOT/'output/color-wheels-acceptance/matplotlib_gx-0.1.0-cp312-cp312-win_amd64.whl'
    native = next((ROOT/'output/color-acceptance-site/matplotlib_gx').glob('_native*.pyd'))
    evidence = {
        'date': '2026-12-03',
        'status': 'frozen intermediate batch; remaining boundaries documented',
        'wheel': str(wheel.relative_to(ROOT)), 'wheel_sha256': sha(wheel),
        'native': str(native.relative_to(ROOT)), 'native_sha256': sha(native),
        'source_hash_scope': 'working files after tests, not a clean-checkout commit attestation',
        'source_sha256': {name: sha(ROOT/name) for name in FILES},
        'tests': {'core': '1 aggregate test, 520 normalized values + 1040 exact RGBA rows',
                  'product': '18 tests, including 80 norm/dtype/alpha subcases',
                  'pixels': '36/36 independent-process Quiver frames, exact identity',
                  'clippy': 'CPU Python bridge --no-deps -D warnings'},
    }
    (ROOT/'reports/native-color-checks/manifest.json').write_text(
        json.dumps(evidence, indent=2)+'\n', encoding='utf8', newline='\n')
    print(json.dumps({'native_sha256': sha(native), 'files': len(FILES)}))


if __name__ == '__main__': main()
