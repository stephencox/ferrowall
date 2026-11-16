import http.server, sys, urllib.parse
out = sys.argv[1]
class H(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        body = self.rfile.read(int(self.headers.get('content-length', 0)))
        if 'urlencoded' in (self.headers.get('content-type') or ''):
            body = urllib.parse.parse_qs(body.decode('utf-8', 'replace')).get('d', [''])[0].encode()
        with open(out, 'ab') as f:
            f.write(body + b'\n')
        self.send_response(204); self.send_header('Access-Control-Allow-Origin', '*'); self.end_headers()
    def log_message(self, *a): pass
http.server.HTTPServer(('127.0.0.1', 12900), H).serve_forever()
