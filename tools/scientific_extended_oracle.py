"""Freeze official vector output for builtin formatter MathText extensions."""
import argparse
import hashlib
import itertools
import json
from pathlib import Path


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output',type=Path,required=True)
    args=parser.parse_args()
    import matplotlib as mpl
    from matplotlib import font_manager, ticker
    from matplotlib.mathtext import MathTextParser
    assert mpl.__version__=='3.11.2',mpl.__version__
    mpl.rcdefaults()
    texts={}
    for overline in [False,True]:
        formatter=ticker.LogitFormatter(use_overline=overline)
        values=[.0001,.002,.02,.1,.23,.5,.77,.9,.98,.998,.9999]
        formatter.set_locs(values)
        for value in values:
            label=formatter(value)
            texts.setdefault(label,[]).append(dict(kind='logit',value=value,overline=overline))
    for unit,separator in itertools.product(['Hz','m/s','Ω','µm',''],[' ','\u2009']):
        formatter=ticker.EngFormatter(unit=unit,sep=separator,useMathText=True)
        formatter.create_dummy_axis()
        formatter.axis.set_view_interval(-1e6,1e6)
        formatter.set_locs([-1e6,0,1e6])
        for value in [-1e6,-.001,0,1.25,1000]:
            label=formatter(value)
            texts.setdefault(label,[]).append(dict(kind='engineering',value=value,unit=unit,separator=separator))
    for unit in ['Hz','m/s','Ω']:
        formatter=ticker.EngFormatter(unit=unit,useMathText=True,useOffset=True)
        formatter.create_dummy_axis()
        formatter.axis.set_view_interval(1e9,1e9+1000)
        formatter.set_locs([1e9,1e9+500,1e9+1000])
        texts[formatter.get_offset()]=[dict(kind='engineering_offset',unit=unit)]
    for text in [r'$\mathdefault{2\cdot10^{-3}}$',r'$\mathdefault{1-\frac{1}{2}}$']:
        texts[text]=[dict(kind='restricted_composition')]
    vector=MathTextParser('path')
    rows=[]
    fractions=[]
    fonts={}
    for (text,sources),family,(size,dpi) in itertools.product(texts.items(),
            ['dejavusans','dejavuserif','stix','stixsans','cm','custom'],[(10.,72.),(13.25,123.4)]):
        prop=font_manager.FontProperties(family='DejaVu Sans',size=size,math_fontfamily=family)
        parsed=vector.parse(text,dpi=dpi,prop=prop)
        glyphs=[]
        for face,point_size,code,glyph,x,y in parsed.glyphs:
            path=Path(face.fname)
            key=hashlib.sha256(path.read_bytes()).hexdigest()
            fonts.setdefault(key,dict(file=path.name,sha256=key))
            glyphs.append(dict(face=key,size=point_size,codepoint=code,glyph=glyph,x=x,y=y))
        rows.append(dict(text=text,sources=sources,family=family,size=size,dpi=dpi,
                         box=[parsed.width,parsed.height,parsed.depth],glyphs=glyphs,
                         rects=[list(rect) for rect in parsed.rects]))
        if text==r'$\mathdefault{\frac{1}{2}}$':
            from matplotlib.ft2font import LoadFlags
            fontset=MathTextParser._font_type_mapping[family](prop,LoadFlags.NO_HINTING)
            dimensions=[]
            for ch in ['1','2']:
                metric=fontset.get_metrics('default',mpl.rcParams['mathtext.default'],ch,size,dpi)
                dimensions.append([metric.advance,metric.iceberg,metric.height-metric.iceberg])
            constants=fontset.get_font_constants()
            fractions.append(dict(inputs=dimensions,
                policy=[fontset.get_underline_thickness('default',size,dpi),fontset.get_axis_height('default',size,dpi),
                        fontset.get_xheight('default',size,dpi),constants.num2,constants.denom2],
                dimensions=[parsed.width,parsed.height-parsed.depth,parsed.depth],
                origins=[[g['x'],g['y']] for g in glyphs],rect=list(parsed.rects[0])))
    args.output.mkdir(parents=True,exist_ok=True)
    artifact=args.output/'cases.json'
    artifact.write_text(json.dumps(dict(matplotlib=mpl.__version__,fonts=fonts,cases=rows),ensure_ascii=False,indent=2)+'\n',encoding='utf-8',newline='\n')
    def rust(values):
        return '['+','.join(rust(v) if isinstance(v,list) else repr(float(v)) for v in values)+']'
    fixture=args.output/'fractions.rs'
    fixture.write_text('// Generated independently by scientific_extended_oracle.py.\n'+
        'pub const CASES: &[([[f64;3];2],[f64;5],[f64;3],[[f64;2];2],[f64;4])] = &[\n'+
        ''.join('('+','.join(rust(row[key]) for key in ['inputs','policy','dimensions','origins','rect'])+'),\n' for row in fractions)+'];\n',
        encoding='utf-8',newline='\n')
    numeric=args.output/'numeric.rs'
    def number(value):return repr(float(value))
    selected=[row for row in rows if row['text'].startswith(r'$\mathdefault{')]
    numeric.write_text('// Official Matplotlib 3.11.2 vectors; generated independently.\n'+
        'const NUMERIC_CASES: &[NumericCase] = &[\n'+''.join(
            'NumericCase {text:r#"'+row['text']+'"#,family:"'+row['family']+'",size:'+number(row['size'])+',dpi:'+number(row['dpi'])+
            ',dimensions:'+rust(row['box'])+',glyphs:&['+','.join('('+str(g['codepoint'])+','+str(g['glyph'])+','+','.join(number(g[key]) for key in ['size','x','y'])+')' for g in row['glyphs'])+'],rules:&'+rust(row['rects'])+'},\n'
            for row in selected)+'];\n',encoding='utf-8',newline='\n')
    manifest=dict(matplotlib=mpl.__version__,cases=len(rows),texts=len(texts),fonts=len(fonts),
                  generator_sha256=hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
                  cases_sha256=hashlib.sha256(artifact.read_bytes()).hexdigest(),
                  fractions_sha256=hashlib.sha256(fixture.read_bytes()).hexdigest(),
                  numeric_cases=len(selected),numeric_sha256=hashlib.sha256(numeric.read_bytes()).hexdigest())
    (args.output/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n',encoding='utf-8',newline='\n')
    print(json.dumps(manifest,indent=2))


if __name__=='__main__':main()
