"""Serves the test media on 127.0.0.1, with the failures a site can answer with."""

import functools
import http.server
import sys
import time

STATUS = {'/gone': 410, '/missing': 404, '/login': 401, '/forbidden': 403, '/busy': 429, '/broken': 500}


class Handler(http.server.SimpleHTTPRequestHandler):
    extensions_map = {
        **http.server.SimpleHTTPRequestHandler.extensions_map,
        '.m3u8': 'application/vnd.apple.mpegurl', '.mpd': 'application/dash+xml', '.vtt': 'text/vtt',
        '.ts': 'video/mp2t', '.m4s': 'video/iso.segment',
    }
    slow = False

    def do_GET(self):
        path = self.path.split('?')[0]
        for prefix, status in STATUS.items():
            if path.startswith(prefix):
                return self.send_error(status)
        self.slow = path.startswith('/slow/')
        if self.slow:
            self.path = self.path[len('/slow'):]
        super().do_GET()

    def copyfile(self, source, outputfile):
        try:
            while block := source.read(16384):
                outputfile.write(block)
                if self.slow:
                    time.sleep(0.05)
        except ConnectionError:
            pass


handler = functools.partial(Handler, directory=sys.argv[1])
http.server.ThreadingHTTPServer(('127.0.0.1', 8765), handler).serve_forever()
