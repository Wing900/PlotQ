"""Loopback-only preview with local startup diagnostics; no browser control."""
from http.server import ThreadingHTTPServer, SimpleHTTPRequestHandler
from pathlib import Path
import json
import threading

root = Path(__file__).resolve().parent
lock = threading.Lock()

class Preview(SimpleHTTPRequestHandler):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=str(root / 'dist'), **kwargs)

    def end_headers(self):
        self.send_header('Cache-Control', 'no-store')
        super().end_headers()

    def do_POST(self):
        if self.path != '/__status':
            self.send_error(404)
            return
        size = int(self.headers.get('Content-Length', '0'))
        if size < 1 or size > 32768:
            self.send_error(400)
            return
        try:
            event = json.loads(self.rfile.read(size))
            with lock, (root / 'browser-events.jsonl').open('a', encoding='utf-8') as log:
                log.write(json.dumps(event, ensure_ascii=False) + '\n')
        except (ValueError, OSError):
            self.send_error(400)
            return
        self.send_response(204)
        self.end_headers()

ThreadingHTTPServer(('127.0.0.1', 8774), Preview).serve_forever()
