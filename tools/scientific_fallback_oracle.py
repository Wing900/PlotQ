"""Freeze custom metric-glyph fallback results independently of GX."""
from pathlib import Path
import hashlib
import json
import matplotlib as mpl
from matplotlib import font_manager, _mathtext
from matplotlib.ft2font import LoadFlags
from matplotlib.mathtext import MathTextParser


def main():
    if mpl.__version__ != '3.11.2':
        raise RuntimeError('Matplotlib 3.11.2 required')
    output = Path('tests/fixtures/scientific-fallback-oracle')
    output.mkdir(parents=True, exist_ok=True)
    rows, fonts = [], {}
    missing = Path(font_manager.findfont('STIXSizeOneSym'))
    fonts[missing.name] = (missing, font_manager.get_font(str(missing)).family_name)
    regular = Path(font_manager.findfont('DejaVu Sans')).resolve()
    for fallback in [None, 'cm', 'stix', 'stixsans']:
        for default in ['it', 'rm', 'regular', 'normal', 'bf', 'bfit', 'cal']:
            with mpl.rc_context({'mathtext.it': 'STIXSizeOneSym', 'mathtext.rm': 'DejaVu Sans',
                                 'mathtext.fallback': fallback, 'mathtext.default': default}):
                for size in [1., 10.1, 24.]:
                    for dpi in [72., 123.4, 192.]:
                        prop = font_manager.FontProperties(family='DejaVu Sans', size=size, math_fontfamily='custom')
                        fontset = _mathtext.UnicodeFonts(prop, LoadFlags.NO_HINTING)
                        quad = fontset._get_info('normal', default, 'm', size, dpi)
                        path = Path(quad.font.fname)
                        fonts[path.name] = (path, quad.font.family_name)
                        for body in [r'1.2\times10^{-3}', '1+2', '1^{..}']:
                            text = '$\\mathdefault{' + body + '}$'
                            result = MathTextParser('path')._parse_cached(text, dpi, prop, True, LoadFlags.NO_HINTING)
                            if result.rects or any(Path(g[0].fname).resolve() != regular for g in result.glyphs):
                                raise RuntimeError('outside original admitted glyph face')
                            rows.append(dict(fallback=fallback or 'none', default=default, text=text,
                                             metric_face=path.name, metric_char=quad.num, size=size, dpi=dpi,
                                             width=result.width, height=result.height, depth=result.depth,
                                             glyphs=[(g[2], g[3], g[1], g[4], g[5]) for g in result.glyphs]))
    lines = ['// Independent official custom-font fallback oracle.',
             'const FALLBACK_CASES: &[FallbackCase] = &[']
    for row in rows:
        fields = []
        for key, value in row.items():
            if key == 'glyphs':
                value = '&[' + ','.join('(' + ','.join(str(v) if i < 2 else repr(float(v)) for i,v in enumerate(g)) + ')' for g in value) + ']'
            elif isinstance(value, str): value = json.dumps(value, ensure_ascii=False)
            elif key == 'metric_char': value = str(value)
            else: value = repr(float(value))
            fields.append(key + ': ' + value)
        lines.append('FallbackCase { ' + ', '.join(fields) + ' },')
    lines.append('];\nconst FALLBACK_FONTS: &[(&str, &str, &str)] = &[')
    identities = {}
    for name, (path, family) in fonts.items():
        data = path.read_bytes()
        (output / name).write_bytes(data)
        digest = hashlib.sha256(data).hexdigest()
        identities[name] = digest
        lines.append('(' + ','.join(json.dumps(v) for v in [name, family, digest]) + '),')
    lines.append('];\n')
    fixture = output / 'cases.rs'
    fixture.write_text('\n'.join(lines), encoding='utf-8', newline='\n')
    manifest = dict(matplotlib=mpl.__version__, cases=len(rows), glyphs=sum(len(r['glyphs']) for r in rows),
                    metric_fonts=identities, fixture_sha256=hashlib.sha256(fixture.read_bytes()).hexdigest())
    (output/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n',encoding='utf-8',newline='\n')
    print(json.dumps(manifest,indent=2))


if __name__ == '__main__':
    main()
