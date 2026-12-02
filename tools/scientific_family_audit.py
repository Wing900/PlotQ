"""Independent audit of admitted scientific font-family and metric-face policy."""
from pathlib import Path
import hashlib
import json
import matplotlib as mpl
from matplotlib import _mathtext, font_manager
from matplotlib.ft2font import LoadFlags
from matplotlib.mathtext import MathTextParser


def main():
    if mpl.__version__ != '3.11.2':
        raise RuntimeError('Matplotlib 3.11.2 required')
    regular = Path(font_manager.findfont('DejaVu Sans')).resolve()
    observations = []
    original_quad = _mathtext.TruetypeFonts.get_quad
    original_xheight = _mathtext.TruetypeFonts.get_xheight
    active = []

    def traced(method, kind):
        def call(self, fontname, fontsize, dpi):
            value = method(self, fontname, fontsize, dpi)
            consts = self.get_font_constants()
            constant = getattr(consts, 'quad' if kind == 'quad' else 'x_height')
            font = None
            if constant is None:
                info = self._get_info(fontname, mpl.rcParams['mathtext.default'],
                                      'm' if kind == 'quad' else 'x', fontsize, dpi)
                path = Path(info.font.fname)
                font = dict(name=path.name, sha256=hashlib.sha256(path.read_bytes()).hexdigest())
            active.append(dict(kind=kind, fontname=fontname, value=value,
                               constant=constant, metric_face=font))
            return value
        return call

    _mathtext.TruetypeFonts.get_quad = traced(original_quad, 'quad')
    _mathtext.TruetypeFonts.get_xheight = traced(original_xheight, 'xheight')
    try:
        for family in MathTextParser._font_type_mapping:
            for default in ['it', 'regular', 'rm', 'normal']:
                for body in ['10^{2}', r'1.2\times10^{-3}', '1+2', '1^{..}']:
                    with mpl.rc_context({'mathtext.default': default}):
                        prop = font_manager.FontProperties(family='DejaVu Sans', size=10,
                                                           math_fontfamily=family)
                        active.clear()
                        result = MathTextParser('path')._parse_cached(
                            '$\\mathdefault{' + body + '}$', 100., prop, True,
                            LoadFlags.NO_HINTING)
                        cls = MathTextParser._font_type_mapping[family]
                        constants = cls(prop, LoadFlags.NO_HINTING).get_font_constants()
                        observations.append(dict(family=family, default=default, body=body,
                            admitted=not result.rects and all(Path(g[0].fname).resolve() == regular for g in result.glyphs),
                            box=list(result[:3]), glyphs=[(Path(g[0].fname).name, *g[1:]) for g in result.glyphs],
                            metrics=list(active), constants={k:getattr(constants,k) for k in ['script_space','delta','sup1','quad','x_height']}))
    finally:
        _mathtext.TruetypeFonts.get_quad = original_quad
        _mathtext.TruetypeFonts.get_xheight = original_xheight
    target = Path('reports/native-scientific-family-audit.json')
    target.write_text(json.dumps(dict(matplotlib=mpl.__version__, observations=observations),
                                 indent=2, ensure_ascii=False)+'\n', encoding='utf-8', newline='\n')
    print(json.dumps(dict(cases=len(observations), admitted=sum(o['admitted'] for o in observations),
         metric_faces=sorted({m['metric_face']['name'] for o in observations for m in o['metrics'] if m['metric_face']})), indent=2))


if __name__ == '__main__':
    main()
