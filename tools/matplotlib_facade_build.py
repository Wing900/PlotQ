"""Deterministic static-source facade assembly; never edits installed packages.

Input is an unpacked pinned Matplotlib source tree. Output is a separate tree
suitable for the upstream wheel build. Every replacement must match the audited
source digest. The manifest records partial cutover explicitly.
"""
import argparse
import configparser
import os
import subprocess
import urllib.request
import ast
import hashlib
import json
import shutil
import tarfile
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
INVENTORY = ROOT / 'reports/matplotlib-facade-source-inventory.json'
PATCHES = ROOT / 'tools/matplotlib_facade_patches'
UPSTREAM = ROOT / 'tools/matplotlib_facade_upstream.json'


def digest(data):
    return hashlib.sha256(data).hexdigest()


def resolve_symbol(tree, symbol):
    """Resolve a reviewed class/function scope, including generated norm classes."""
    scope = tree
    for name in symbol.split('.'):
        matches = [node for node in scope.body
                   if isinstance(node, (ast.ClassDef, ast.FunctionDef)) and node.name == name]
        if len(matches) != 1:
            raise ValueError(f'expected one static scope for {symbol}, found {len(matches)} at {name}')
        scope = matches[0]
    return scope


def import_replacements(tree, declarations):
    """Redirect reviewed module bindings, preserving names and other imports."""
    groups = {}
    for declaration in declarations:
        matches = [(node, alias) for node in tree.body
                   if isinstance(node, ast.ImportFrom) and node.level == 0
                   and node.module == declaration['module']
                   for alias in node.names if alias.name == declaration['name']]
        if len(matches) != 1:
            raise ValueError(f'expected one source import for {declaration}')
        node, alias = matches[0]
        original, removed, providers = groups.setdefault(node.lineno, (node, set(), []))
        if alias.name in removed:
            raise ValueError(f'duplicate source import rewrite: {declaration}')
        removed.add(alias.name)
        providers.append(ast.ImportFrom(module=declaration['provider'], names=[alias], level=0))
    replacements, expected = [], []
    for original, removed, providers in groups.values():
        remaining = [alias for alias in original.names if alias.name not in removed]
        statements = ([ast.ImportFrom(module=original.module, names=remaining, level=original.level)]
                      if remaining else []) + providers
        replacements.append((original.lineno - 1, original.end_lineno,
                             ''.join(ast.unparse(node) + '\n' for node in statements)))
        expected.extend(statements)
    return replacements, expected


def assemble(source, output):
    source, output = source.resolve(), output.resolve()
    if output.exists() or source == output or source in output.parents:
        raise ValueError('output must be a new directory outside the source tree')
    inventory = json.loads(INVENTORY.read_text(encoding='utf-8'))
    sources = {}
    for entry in inventory['files']:
        path = source / 'lib' / entry['path']
        data = path.read_bytes()
        if digest(data) != entry['sha256']:
            raise ValueError(f'upstream digest mismatch: {path}')
        sources[entry['path']] = data
    rewrites = []
    for patch in sorted(PATCHES.glob('*.json')):
        spec = json.loads(patch.read_text(encoding='utf-8'))
        rel = spec['file']
        original = sources[rel].decode('utf-8')
        lines = original.splitlines(keepends=True)
        tree = ast.parse(original)
        replacements, expected_imports = import_replacements(tree, spec.get('imports', []))
        for symbol, body in spec['methods'].items():
            method = resolve_symbol(tree, symbol)
            # Preserve signature, decorators and documentation, replace executable body.
            statements = method.body
            if isinstance(statements[0], ast.Expr) and isinstance(statements[0].value, ast.Constant) and isinstance(statements[0].value.value, str):
                statements = statements[1:]
            start, end = statements[0].lineno - 1, method.end_lineno
            replacement = ''.join(' ' * (method.col_offset + 4) + line + '\n' for line in body.splitlines())
            replacements.append((start, end, replacement))
        for symbol, definition in spec.get('new_methods', {}).items():
            class_name, method_name = symbol.rsplit('.', 1)
            cls = resolve_symbol(tree, class_name)
            if any(isinstance(node, ast.FunctionDef) and node.name == method_name for node in cls.body):
                raise ValueError(f'new facade method already exists: {symbol}')
            method = ast.parse(definition).body[0]
            if not isinstance(method, ast.FunctionDef) or method.name != method_name:
                raise ValueError(f'invalid new facade method: {symbol}')
            inserted = '\n' + ''.join(' ' * (cls.col_offset + 4) + line + '\n' for line in definition.splitlines())
            replacements.append((cls.end_lineno, cls.end_lineno, inserted))
        for start, end, replacement in sorted(replacements, reverse=True):
            lines[start:end] = [replacement]
        transformed = ''.join(lines).encode('utf-8')
        checked = ast.parse(transformed)
        actual_imports = [ast.dump(node) for node in checked.body if isinstance(node, ast.ImportFrom)]
        for expected in expected_imports:
            if ast.dump(expected) not in actual_imports:
                raise ValueError(f'facade import verification failed: {ast.unparse(expected)}')
        for declaration in spec.get('imports', []):
            if any(isinstance(node, ast.ImportFrom) and node.level == 0
                   and node.module == declaration['module']
                   and any(alias.name == declaration['name'] for alias in node.names)
                   for node in checked.body):
                raise ValueError(f'old facade import remains: {declaration}')
        for symbol, body in spec['methods'].items():
            method = resolve_symbol(checked, symbol)
            statements = method.body
            if isinstance(statements[0], ast.Expr) and isinstance(statements[0].value, ast.Constant) and isinstance(statements[0].value.value, str):
                statements = statements[1:]
            if [ast.dump(node) for node in statements] != [ast.dump(node) for node in ast.parse(body).body]:
                raise ValueError(f'facade body deletion verification failed: {symbol}')
        for symbol, definition in spec.get('new_methods', {}).items():
            method = resolve_symbol(checked, symbol)
            if ast.dump(method) != ast.dump(ast.parse(definition).body[0]):
                raise ValueError(f'new facade method verification failed: {symbol}')
        sources[rel] = transformed
        rewrite = dict(file=rel, methods=sorted(spec['methods']), new_methods=sorted(spec.get('new_methods', {})), sha256=digest(transformed), patch_sha256=digest(patch.read_bytes()))
        if spec.get('imports'):
            rewrite['imports'] = spec['imports']
        rewrites.append(rewrite)
    if not rewrites:
        raise ValueError('no reviewed facade patches available')
    shutil.copytree(source, output, ignore=shutil.ignore_patterns('.git', '__pycache__', '*.pyc'))
    for rel, data in sources.items():
        (output / 'lib' / rel).write_bytes(data)
    pyproject = output / 'pyproject.toml'
    metadata = pyproject.read_text(encoding='utf-8')
    metadata = metadata.replace('dependencies = [\n', 'dependencies = [\n    "matplotlib-gx == 0.1.0",\n', 1)
    pyproject.write_text(metadata, encoding='utf-8', newline='\n')
    manifest = dict(schema_version=1, upstream_version=inventory['upstream_version'], product_version='3.11.2+gx.17',
                    inventory_sha256=digest(INVENTORY.read_bytes()), provider_abi=1,
                    upstream=json.loads(UPSTREAM.read_text(encoding='utf-8')),
                    status='partial static cutover; remaining inventory methods retain upstream bodies',
                    rewrites=rewrites)
    (output / 'gx-facade-manifest.json').write_text(json.dumps(manifest, indent=2) + '\n', encoding='utf-8', newline='\n')
    return manifest


def cache_dependencies(output, cache):
    """Use only upstream wrap URLs and digests; preserve upstream source recipes."""
    cache.mkdir(parents=True, exist_ok=True)
    destination = output / 'subprojects/packagecache'
    destination.mkdir(exist_ok=True)
    hashes = {}
    for wrap in sorted((output / 'subprojects').glob('*.wrap')):
        config = configparser.ConfigParser()
        config.read(wrap, encoding='utf-8')
        spec = config['wrap-file']
        target = cache / spec['source_filename']
        if not target.exists() or digest(target.read_bytes()) != spec['source_hash']:
            errors = []
            # The upstream fallback has the same required digest.
            for key in ['source_fallback_url', 'source_url']:
                if key not in spec:
                    continue
                try:
                    data = urllib.request.urlopen(spec[key], timeout=20).read()
                    if digest(data) != spec['source_hash']:
                        raise ValueError('dependency digest mismatch')
                    target.write_bytes(data)
                    break
                except Exception as error:
                    errors.append(str(error))
            else:
                raise RuntimeError(f'cannot fetch {target.name}: {errors}')
        shutil.copyfile(target, destination / target.name)
        hashes[target.name] = spec['source_hash']
    return hashes


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--archive', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--wheel-dir', type=Path)
    parser.add_argument('--python', default='python')
    parser.add_argument('--dependency-cache', type=Path, default=ROOT/'output/facade-dependency-cache')
    args = parser.parse_args()
    spec = json.loads(UPSTREAM.read_text(encoding='utf-8'))
    if digest(args.archive.read_bytes()) != spec['sha256']:
        raise ValueError('pinned upstream archive digest mismatch')
    with tempfile.TemporaryDirectory(prefix='gx-facade-') as temporary:
        with tarfile.open(args.archive) as archive:
            archive.extractall(temporary, filter='data')
        source = Path(temporary) / ('matplotlib-' + spec['version'])
        manifest = assemble(source, args.output)
    if args.wheel_dir:
        manifest['dependencies'] = cache_dependencies(args.output, args.dependency_cache)
        environment = dict(os.environ, SETUPTOOLS_SCM_PRETEND_VERSION_FOR_MATPLOTLIB=manifest['product_version'], SOURCE_DATE_EPOCH='1789142400')
        command = ['uv', 'build', '--wheel', '--python', args.python, '--build-constraints',
                   str(ROOT/'tools/matplotlib_facade_build_requirements.txt'), '--out-dir', str(args.wheel_dir), str(args.output)]
        subprocess.run(command, env=environment, check=True)
        manifest['wheels'] = {wheel.name:digest(wheel.read_bytes()) for wheel in sorted(args.wheel_dir.glob('matplotlib-*.whl'))}
        manifest['build_constraints_sha256'] = digest((ROOT/'tools/matplotlib_facade_build_requirements.txt').read_bytes())
        (args.output/'gx-facade-manifest.json').write_text(json.dumps(manifest, indent=2)+'\n', encoding='utf-8', newline='\n')
    print(json.dumps(manifest, indent=2))
