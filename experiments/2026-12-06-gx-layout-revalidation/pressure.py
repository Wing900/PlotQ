"""Isolated admission pressure: fixed description, bounded native queue, recovery.
This bypasses frontend preparation and is never used as an E5 performance result.
"""
import hashlib,json,sys
from pathlib import Path
from time import perf_counter_ns
root=Path(__file__).resolve().parents[2]
out=root/'output/layout-revalidation-pressure-v1'
out.mkdir(exist_ok=False)
artifact=root/'output/interaction-perf-diagnostic-artifact-v5'
sys.path.insert(0,str(artifact))
sys.path.insert(0,str(root/'experiments/2026-12-05-gx-interaction-perf'))
import matplotlib
matplotlib.use('module://matplotlib_gx.frontend.backend')
from matplotlib import pyplot as plt
from matplotlib_gx import _native
from matplotlib_gx.frontend.semantics import describe
from scene import create_scene
results=[]
try:
    for n in (0,100000):
        scene=create_scene(n,'uniform'); canvas=scene.figure.canvas
        canvas.draw()
        metrics=canvas._configure(); metrics.begin_frame()
        description=describe(scene.figure,metrics,canvas._gx_adapters,canvas._gx_session)
        native=canvas._gx_renderer
        native.diagnostic_wait()
        attempts=[]
        for i in range(100):
            before=native.stats(); start=perf_counter_ns()
            try:
                receipt=native.draw_frame(canvas._gx_session,description)
                attempts.append(dict(index=i,status='SUBMITTED',elapsed_ns=perf_counter_ns()-start,before=before,after=native.stats()))
            except RuntimeError as error:
                failed=native.stats()
                attempts.append(dict(index=i,status='FAILED',error=str(error),elapsed_ns=perf_counter_ns()-start,before=before,after=failed))
                if 'GPU Figure busy' not in str(error): raise
                assert failed['text_retained_submissions']==3
                wait_start=perf_counter_ns(); native.diagnostic_wait(); waited=perf_counter_ns()-wait_start
                receipt=native.draw_frame(canvas._gx_session,description)
                after=native.stats()
                assert receipt.get('submitted',True)
                assert after['frame_count']==failed['frame_count']+1
                assert after['text_retained_submissions']==1
                results.append(dict(N=n,attempts=attempts,recovery_wait_ns=waited,recovery_receipt=receipt,recovery_stats=after,status='CAPACITY_3_CONFIRMED_AND_RECOVERED'))
                break
        else:
            results.append(dict(N=n,attempts=attempts,status='NO_BUSY_IN_FIXED_100_ATTEMPTS'))
        assert native.stats()['readback_count']==0
        plt.close(scene.figure)
finally:
    plt.close('all')
    (out/'results.json').write_text(json.dumps(dict(native_sha256=hashlib.sha256(Path(_native.__file__).read_bytes()).hexdigest(),artifact=str(artifact),command=sys.argv,endpoint='diagnostic direct native submit; NOT frontend/window performance',results=results),indent=2),encoding='utf-8')
print([(r['N'],r['status'],len(r['attempts'])) for r in results])
