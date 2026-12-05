from pathlib import Path
from http.server import ThreadingHTTPServer,SimpleHTTPRequestHandler
import re,base64,json
ROOT=Path(__file__).resolve().parent
class Handler(SimpleHTTPRequestHandler):
    def __init__(self,*a,**kw):super().__init__(*a,directory=str(ROOT),**kw)
    def log_message(self,*args):pass
    def do_POST(self):
        item=json.loads(self.rfile.read(int(self.headers['Content-Length'])))
        if not re.fullmatch(r'(webgl|canvas|svg)-view[0-2]\.png|browser-info\.json|error\.json',item['name']):self.send_error(400);return
        (ROOT/item['name']).write_bytes(base64.b64decode(item['data'].split(',',1)[1]));self.send_response(200);self.end_headers();self.wfile.write(b'OK')
print('3D capture server: http://127.0.0.1:8742',flush=True)
ThreadingHTTPServer(('127.0.0.1',8742),Handler).serve_forever()
