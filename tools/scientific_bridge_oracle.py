"""Freeze independent public-policy scientific results for the real-wheel gate."""
from pathlib import Path
import json
import matplotlib as mpl
from matplotlib import font_manager
from matplotlib.mathtext import MathTextParser
from matplotlib.ft2font import LoadFlags


def main():
    assert mpl.__version__ == '3.11.2'
    rows=[]
    policies=[(family,'DejaVu Sans:italic','cm','it') for family in MathTextParser._font_type_mapping]
    policies += [('custom','STIXSizeOneSym',fallback,default)
                 for fallback in [None,'cm','stix','stixsans']
                 for default in ['it','rm','regular','normal','bf','bfit','cal']]
    for family,italic,fallback,default in policies:
        config={'mathtext.it':italic,'mathtext.rm':'DejaVu Sans',
                'mathtext.fallback':fallback,'mathtext.default':default}
        with mpl.rc_context(config):
            for size,dpi in [(7.,96.),(10.1,123.4)]:
                prop=font_manager.FontProperties(family='DejaVu Sans',size=size,math_fontfamily=family)
                for text in [r'$\mathdefault{1.2\times10^{-3}}$',r'$\mathdefault{1^{..}}$']:
                    result=MathTextParser('path')._parse_cached(text,dpi,prop,True,LoadFlags.NO_HINTING)
                    rows.append(dict(config=config,family=family,text=text,size=size,dpi=dpi,
                        box=list(result[:3]),glyphs=[list(g[1:]) for g in result.glyphs]))
    path=Path('tests/fixtures/scientific-fallback-oracle/bridge.json')
    path.write_text(json.dumps(dict(matplotlib=mpl.__version__,cases=rows),indent=2)+'\n',encoding='utf-8',newline='\n')
    print(f'{len(rows)} bridge oracle cases')


if __name__=='__main__':main()
