"""Freeze scientific numeric vector layout from official Matplotlib, without GX."""
from pathlib import Path
import argparse
import hashlib
import json
import platform
import matplotlib as mpl
from matplotlib import font_manager, _mathtext
from matplotlib.ft2font import LoadFlags
from matplotlib.mathtext import MathTextParser

def f(value):return repr(float(value))
def main():
 parser=argparse.ArgumentParser(description=__doc__)
 parser.add_argument('--output',type=Path,default=Path('tests/fixtures/scientific-oracle'))
 args=parser.parse_args()
 if mpl.__version__!='3.11.2':raise RuntimeError('Matplotlib 3.11.2 required')
 args.output.mkdir(parents=True,exist_ok=True)
 font=Path(font_manager.findfont('DejaVu Sans'))
 labels=['0','10','-10','1.25','0.001','−3.14','10^{2}','10^{-3}','10^{+12}','10^{0}','2.5^{−0.5}',r'1.2\times10^{-3}',r'-1.234\times2.5^{12}',r'1\times10','1+2','1..2','...','++','−','1.','1.^{2}','+1^{+2.}','1^{1+2}','1^{..}',r'1.\times.2^{3}']
 rows=[];metrics=[]
 for size in [1.,6.,7.,10.,10.1,13.,24.]:
  for dpi in [72.,96.,100.,123.4,150.,192.]:
   prop=font_manager.FontProperties(family='DejaVu Sans',size=size,math_fontfamily='dejavusans')
   for body in labels:
    text='$\\mathdefault{'+body+'}$'
    result=MathTextParser('path')._parse_cached(text,dpi,prop,True,LoadFlags.NO_HINTING)
    if result.rects or any(Path(g[0].fname).resolve()!=font.resolve() for g in result.glyphs):raise RuntimeError('outside single-face glyph-only contract')
    glyphs=[(g[2],g[3],g[1],g[4],g[5]) for g in result.glyphs]
    rows.append((text,size,dpi,*result[:3],glyphs))
   face=font_manager.get_font(str(font));face.set_size(size,dpi)
   for ch in '0123456789.+−×mx':
    glyph=face.load_char(ord(ch),flags=LoadFlags.NO_HINTING)
    metrics.append((ord(ch),size,dpi,face.get_char_index(ord(ch)),glyph.linearHoriAdvance/65536,glyph.horiBearingY/64,glyph.height/64-glyph.horiBearingY/64))
 lines=['// Generated independently by tools/scientific_math_oracle.py.', 'const SCIENTIFIC_CASES: &[ScientificCase] = &[']
 for text,size,dpi,width,height,depth,glyphs in rows:
  gs='&['+','.join('('+str(g[0])+','+str(g[1])+','+','.join(f(v) for v in g[2:])+')' for g in glyphs)+']'
  lines.append('ScientificCase { text: '+json.dumps(text,ensure_ascii=False)+', size: '+f(size)+', dpi: '+f(dpi)+', width: '+f(width)+', height: '+f(height)+', depth: '+f(depth)+', glyphs: '+gs+' },')
 lines.append('];\nconst METRIC_CASES: &[(u32,f64,f64,u16,f64,f64,f64)] = &[')
 for row in metrics:lines.append('('+str(row[0])+','+f(row[1])+','+f(row[2])+','+str(row[3])+','+','.join(f(v) for v in row[4:])+'),')
 lines.append('];\n')
 fixture=args.output/'cases.rs';fixture.write_text('\n'.join(lines),encoding='utf-8',newline='\n')
 identity=dict(python=platform.python_version(),matplotlib=mpl.__version__,font_sha256=hashlib.sha256(font.read_bytes()).hexdigest(),mathtext_source_sha256=hashlib.sha256(Path(_mathtext.__file__).read_bytes()).hexdigest(),fixture_sha256=hashlib.sha256(fixture.read_bytes()).hexdigest(),cases=len(rows),glyphs=sum(len(row[-1]) for row in rows),metrics=len(metrics),load_flags='NO_HINTING',math_fontfamily='dejavusans',method='official independent vector parser; no GX import')
 (args.output/'manifest.json').write_text(json.dumps(identity,indent=2)+'\n',encoding='utf-8',newline='\n');print(json.dumps(identity,indent=2))
if __name__=='__main__':main()
