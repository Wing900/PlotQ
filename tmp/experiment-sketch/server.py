"""Local sketch page and autosave, bound to loopback only."""
import base64
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent


class Handler(SimpleHTTPRequestHandler):
    def do_POST(self):
        if self.path != '/save':
            self.send_error(404)
            return
        try:
            length = int(self.headers.get('Content-Length', '0'))
            if not 0 < length <= 12 * 1024 * 1024:
                raise ValueError('invalid payload size')
            data = json.loads(self.rfile.read(length))
            png = data.pop('png')
            prefix = 'data:image/png;base64,'
            if not png.startswith(prefix):
                raise ValueError('expected PNG')
            image = base64.b64decode(png[len(prefix):], validate=True)
            if not image.startswith(b'\x89PNG\r\n\x1a\n'):
                raise ValueError('invalid PNG')
            draft = ROOT / 'drawing.new.json'
            draft.write_text(json.dumps(data, ensure_ascii=False), encoding='utf-8')
            draft.replace(ROOT / 'drawing.json')
            draft = ROOT / 'drawing.new.png'
            draft.write_bytes(image)
            draft.replace(ROOT / 'drawing.png')
        except (ValueError, KeyError, TypeError):
            self.send_error(400, 'Invalid sketch')
            return
        except OSError:
            self.send_error(500, 'Could not save sketch')
            return
        self.send_response(200)
        self.end_headers()
        self.wfile.write(b'OK')


if __name__ == '__main__':
    server = ThreadingHTTPServer(('127.0.0.1', 0), partial(Handler, directory=str(ROOT)))
    url = f'http://127.0.0.1:{server.server_port}/'
    (ROOT / 'address.txt').write_text(url, encoding='utf-8')
    print(url, flush=True)
    server.serve_forever()
