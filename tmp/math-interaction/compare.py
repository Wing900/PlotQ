import sys,json,time,queue,threading,subprocess,base64,csv,hashlib,argparse
from http.server import ThreadingHTTPServer,SimpleHTTPRequestHandler
from pathlib import Path
import numpy as np
from PIL import Image
from common import ROOT,params,reference
REPO=ROOT.parents[1];sys.path.insert(0,str(REPO/'tools'))
from interactive_agg_compare import Worker
commands=queue.Queue();replies=queue.Queue()
class Handler(SimpleHTTPRequestHandler):
    def __init__(self,*a,**kw):super().__init__(*a,directory=str(ROOT),**kw)
    def log_message(self,*a):pass
    def end_headers(self):
        self.send_header('Cross-Origin-Opener-Policy','same-origin')
        self.send_header('Cross-Origin-Embedder-Policy','require-corp')
        super().end_headers()
    def do_GET(self):
        if self.path=='/next':
            data=commands.get();self.send_response(200);self.send_header('Content-Type','application/json');self.end_headers();self.wfile.write(json.dumps(data).encode())
        else:super().do_GET()
    def do_POST(self):
        if self.path!='/reply':self.send_error(404);return
        replies.put(json.loads(self.rfile.read(int(self.headers['Content-Length']))));self.send_response(200);self.end_headers();self.wfile.write(b'OK')
def web_request(p):
    commands.put(p);result=replies.get(timeout=90)
    if 'error' in result:raise RuntimeError(result)
    return result
def main(args):
    output=ROOT/args.output;output.mkdir(exist_ok=False)
    server=ThreadingHTTPServer(('127.0.0.1',8743),Handler);threading.Thread(target=server.serve_forever,daemon=True).start()
    native=REPO/'tmp/raster-quality/build/release/math_wave.exe'
    engine=None;agg=None;browser=None;rows=[];metadata={}
    try:
        engine=Worker([str(native),str(ROOT)],output/'gx.log');assert engine.response()=='READY'
        agg=Worker([sys.executable,str(ROOT/'agg_worker.py')],output/'agg.log');assert agg.response()=='READY'
        log=open(output/'edge.log','w',encoding='utf-8')
        browser=subprocess.Popen([r'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe','--headless=new','--no-first-run','--no-default-browser-check','--disable-background-networking','--disable-background-timer-throttling','--disable-renderer-backgrounding','--force-device-scale-factor=1','--force-color-profile=srgb',f'--user-data-dir={ROOT/args.output/"edge-profile"}','--use-angle=d3d11','--enable-webgl','--ignore-gpu-blocklist','--remote-debugging-port=0','http://127.0.0.1:8743/web.html?bench=1'],stdout=log,stderr=log)
        ready=replies.get(timeout=90);assert ready.get('ready'),ready;metadata['webgl']=ready['info']
        workers={'gx':lambda p:json.loads(engine.request(json.dumps(p))),'agg':lambda p:json.loads(agg.request(json.dumps(p))),'webgl':web_request}
        for batch in range(args.batches):
            for mode in ['rotate','deform','mixed']:
                order=['gx','agg','webgl'];order=order[batch%3:]+order[:batch%3]
                for name in order:
                    print('START',batch,mode,name,flush=True)
                    for index in range(-args.warmup,args.samples):
                        p=params(mode,index,args.samples);start=time.perf_counter_ns();timing=workers[name](p);roundtrip=time.perf_counter_ns()-start
                        rows.append(dict(backend=name,mode=mode,batch=batch,index=index,phase='warmup' if index<0 else 'measured',roundtrip_ns=roundtrip,params=p,**timing))
                    group=[r['complete_ns']/1e6 for r in rows if r['backend']==name and r['mode']==mode and r['batch']==batch and r['phase']=='measured']
                    print(f'DONE {name} {mode}: mean={np.mean(group):.3f}ms p95={np.percentile(group,95):.3f}ms',flush=True)
        for name in workers:workers[name](reference())
        engine.request(json.dumps({'snapshot':args.output+'/gx.rgba'}));agg.request(json.dumps({'snapshot':args.output+'/agg.png'}));snap=web_request({'snapshot':True});(output/'webgl.png').write_bytes(base64.b64decode(snap['snapshot'].split(',',1)[1]));Image.fromarray(np.fromfile(output/'gx.rgba',dtype=np.uint8).reshape(1080,1920,4)).save(output/'gx.png')
        metadata['status']='COMPLETE'
    finally:
        if engine:engine.close()
        if agg:agg.close()
        if browser:
            if browser.poll() is None:
                subprocess.run(['taskkill','/PID',str(browser.pid),'/T','/F'],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
            browser.wait(timeout=10)
        server.shutdown()
        metadata.update(size=[1920,1080],grid=129,triangles=32768,samples=args.samples,warmup=args.warmup,batches=args.batches,
                        endpoint='worker received parameters -> completed raster/GPU frame; excludes transport, pixel readback, GUI and physical scanout',
                        native_sha256=hashlib.sha256(native.read_bytes()).hexdigest(),controller_sha256=hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),rows=rows)
        metadata['summary']=[]
        for mode in ['rotate','deform','mixed']:
            for backend in ['gx','agg','webgl']:
                selected=[r for r in rows if r['phase']=='measured' and r['mode']==mode and r['backend']==backend]
                if selected:
                    times=np.array([r['complete_ns']/1e6 for r in selected]);metadata['summary'].append(dict(mode=mode,backend=backend,frames=len(times),mean_ms=float(times.mean()),p50_ms=float(np.percentile(times,50)),p95_ms=float(np.percentile(times,95)),completed_fps=float(1000/times.mean()),over_16_67_percent=float(100*np.mean(times>1000/60)),build_mean_ms=float(np.mean([r['build_ns']/1e6 for r in selected])),upload_bytes=sum(r['geometry_upload_bytes'] for r in selected)))
        (output/'results.json').write_text(json.dumps(metadata,indent=2),encoding='utf-8')
        print(json.dumps(metadata['summary'],indent=2),flush=True)
if __name__=='__main__':
    parser=argparse.ArgumentParser();parser.add_argument('--output',required=True);parser.add_argument('--samples',type=int,default=24);parser.add_argument('--warmup',type=int,default=4);parser.add_argument('--batches',type=int,default=3);main(parser.parse_args())
