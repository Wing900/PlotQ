"""Figure-owned text lifetime, resource transactions and shared renderer queries."""
import argparse
import hashlib
import json
from pathlib import Path
import sys


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--site',type=Path,required=True)
    parser.add_argument('--report',type=Path,required=True)
    args=parser.parse_args()
    sys.path.insert(0,str(args.site.resolve()))
    from matplotlib import font_manager
    from matplotlib_gx import _native
    from matplotlib_gx.frontend.numeric_math import declarations
    from matplotlib_gx.frontend.text_queries import TextQueries
    session=_native.NativeFigureSession()
    assert not session.text_stats()['font_configured']
    path=font_manager.findfont('DejaVu Sans')
    sha=hashlib.sha256(Path(path).read_bytes()).hexdigest()
    session.configure_fonts(path,sha)
    first=session.text_stats()['font_generation']
    session.configure_fonts(path,sha)
    assert session.text_stats()['font_generation']==first
    a=TextQueries(session,72.)
    b=TextQueries(session,144.)
    height=a.font_height_metrics(12.)
    assert all(abs(y-2*x)<1e-10 for x,y in zip(height,b.font_height_metrics(12.)))
    expected=a.measure_text('shared shaping authority',12.)
    calls=session.text_stats()['shaping_calls']
    assert a.measure_text('shared shaping authority',12.)==expected
    assert session.text_stats()['shaping_calls']==calls
    try:
        session.configure_fonts(path,'0'*64)
    except ValueError:
        pass
    else:
        raise AssertionError('invalid font identity accepted')
    assert session.text_stats()['font_generation']==first
    assert a.measure_text('shared shaping authority',12.)==expected
    records,chains=declarations({})
    session.configure_scientific_fonts(records)
    second=session.text_stats()['font_generation']
    assert second>first
    session.configure_scientific_fonts(records)
    assert session.text_stats()['font_generation']==second
    scientific=a.measure_scientific(r'$\mathdefault{1.2\times10^{-3}}$',12.,'dejavusans',chains['dejavusans'])
    assert scientific[0]>0 and scientific[3]
    if hasattr(session,'declared_font_height'):
        from matplotlib_gx.frontend.font_declarations import identity
        extra=font_manager.findfont('DejaVu Sans Mono')
        assert session.declared_font_height(identity(extra,{}),12.,72.) is not None
        generation=session.text_stats()['font_generation']
        assert generation>second
        session.configure_scientific_fonts(records)
        assert session.text_stats()['font_generation']==generation
        assert a.measure_scientific(r'$\mathdefault{1.2\times10^{-3}}$',12.,'dejavusans',chains['dejavusans'])==scientific
    renderer_queries=False
    if hasattr(_native,'FigureRenderer'):
        lines=_native.LineSession()
        renderers=[_native.FigureRenderer(lines,session) for _ in range(2)]
        # No configure_target call: these queries allocate no GPU device.
        expected=session.measure_text('two render targets',11.,100.)
        calls=session.text_stats()['shaping_calls']
        for renderer in renderers:
            assert renderer.measure_text('two render targets',11.)==expected
            assert session.text_stats()['shaping_calls']==calls
        renderers[0].close()
        assert session.measure_text('two render targets',11.,100.)==expected
        session.close()
        try:
            renderers[1].measure_text('two render targets',11.)
        except (ValueError,RuntimeError):
            pass
        else:
            raise AssertionError('closed Figure allowed renderer text query')
        renderer_queries=True
    else:
        session.close()
    try:
        a.measure_text('closed',12.)
    except (ValueError,RuntimeError):
        pass
    else:
        raise AssertionError('closed Figure allowed CPU text query')
    report=dict(native_sha256=hashlib.sha256(Path(_native.__file__).read_bytes()).hexdigest(),
        cpu_queries=True,font_transaction=True,independent_dpi=True,shared_shape_cache=True,
        renderer_queries=renderer_queries,gpu_target_created=False,close_lifetime=True)
    report['query_faces_preserve_scientific_indices']=hasattr(session,'declared_font_height')
    args.report.write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8',newline='\n')
    print(json.dumps(report,indent=2))


if __name__=='__main__':main()
