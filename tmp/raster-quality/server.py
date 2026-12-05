from http.server import ThreadingHTTPServer, SimpleHTTPRequestHandler
from pathlib import Path
import base64,json,re
ROOT=Path(__file__).resolve().parent
class Handler(SimpleHTTPRequestHandler):
    def __init__(self,*a,**kw):super().__init__(*a,directory=str(ROOT),**kw)
    def log_message(self,*a):pass
    def do_POST(self):
        data=json.loads(self.rfile.read(int(self.headers['Content-Length'])))
        if not re.fullmatch(r'(canvas|svg|webgl)-phase[0-3]\.png|svg-dom-phase[0-3]\.json|browser-(metadata|error)\.json|source\.svg',data['name']):
            self.send_error(400);return
        (ROOT/data['name']).write_bytes(base64.b64decode(data['data'].split(',',1)[1]))
        self.send_response(200);self.end_headers();self.wfile.write(b'OK')
print('Serving quality experiment on http://127.0.0.1:8741',flush=True)
ThreadingHTTPServer(('127.0.0.1',8741),Handler).serve_forever()
