"""Freeze independent vector results for every builtin numeric math font family."""
from pathlib import Path
import hashlib
import json
import matplotlib as mpl
from matplotlib import font_manager, _mathtext
from matplotlib.ft2font import LoadFlags
from matplotlib.mathtext import MathTextParser


def f(value):
    return repr(float(value))


def main():
    if mpl.__version__ != '3.11.2':
        raise RuntimeError('Matplotlib 3.11.2 required')
    output = Path('tests/fixtures/scientific-family-oracle')
    output.mkdir(parents=True, exist_ok=True)
    regular = Path(font_manager.findfont('DejaVu Sans')).resolve()
    labels = ['0', '-10', '1.25', '10^{2}', '10^{-3}', '10^{+12}',
              '2.5^{−0.5}', r'1.2\times10^{-3}', r'-1.234\times2.5^{12}',
              '1+2', '1..2', '...', '++', '−', '1.^{2}', '1^{..}']
    rows = []
    files = {}
    for family in MathTextParser._font_type_mapping:
        policies = ['sans', 'serif'] if family == 'custom' else ['sans']
        for policy in policies:
            for default in ['it', 'regular', 'rm', 'normal']:
                with mpl.rc_context({'mathtext.default': default,
                                     'mathtext.it': 'DejaVu Serif:italic' if policy == 'serif' else 'DejaVu Sans:italic'}):
                    MathTextParser._parse_cached.cache_clear()
                    for size in [1., 7., 10.1, 24.]:
                        for dpi in [72., 100., 123.4, 192.]:
                            prop = font_manager.FontProperties(family='DejaVu Sans', size=size,
                                                               math_fontfamily=family)
                            fontset = MathTextParser._font_type_mapping[family](prop, LoadFlags.NO_HINTING)
                            consts = fontset.get_font_constants()
                            metric_face = ''
                            if consts.quad is None:
                                info = fontset._get_info('normal', default, 'm', size, dpi)
                                font = Path(info.font.fname)
                                metric_face = font.name
                                files[font.name] = font
                            for body in labels:
                                text = '$\\mathdefault{' + body + '}$'
                                result = MathTextParser('path')._parse_cached(text, dpi, prop, True, LoadFlags.NO_HINTING)
                                if result.rects or any(Path(g[0].fname).resolve() != regular for g in result.glyphs):
                                    raise RuntimeError('outside original output-face profile')
                                rows.append((family, policy, default, metric_face, text, size, dpi,
                                             *result[:3], [(g[2], g[3], g[1], g[4], g[5]) for g in result.glyphs]))
    lines = ['// Generated independently by tools/scientific_family_oracle.py.',
             'const FAMILY_CASES: &[FamilyCase] = &[']
    for family, policy, default, face, text, size, dpi, width, height, depth, glyphs in rows:
        gs = '&[' + ','.join('(' + str(g[0]) + ',' + str(g[1]) + ',' + ','.join(f(v) for v in g[2:]) + ')' for g in glyphs) + ']'
        strings = ', '.join(k + ': ' + json.dumps(v, ensure_ascii=False) for k, v in
                            [('family', family), ('policy', policy), ('default', default), ('metric_face', face), ('text', text)])
        numbers = ', '.join(k + ': ' + f(v) for k, v in
                            [('size', size), ('dpi', dpi), ('width', width), ('height', height), ('depth', depth)])
        lines.append('FamilyCase { ' + strings + ', ' + numbers + ', glyphs: ' + gs + ' },')
    lines.append('];\n')
    fixture = output / 'cases.rs'
    fixture.write_text('\n'.join(lines), encoding='utf-8', newline='\n')
    identities = {}
    for name, path in files.items():
        data = path.read_bytes()
        (output / name).write_bytes(data)
        identities[name] = hashlib.sha256(data).hexdigest()
    manifest = dict(matplotlib=mpl.__version__, cases=len(rows), glyphs=sum(len(r[-1]) for r in rows),
                    metric_fonts=identities, fixture_sha256=hashlib.sha256(fixture.read_bytes()).hexdigest(),
                    source_sha256=hashlib.sha256(Path(_mathtext.__file__).read_bytes()).hexdigest(),
                    method='official vector parser; no GX import; regular glyph face admission')
    (output / 'manifest.json').write_text(json.dumps(manifest, indent=2)+'\n', encoding='utf-8', newline='\n')
    print(json.dumps(manifest, indent=2))


if __name__ == '__main__':
    main()
