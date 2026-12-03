#!/usr/bin/env python3
"""Local host for the app (docs/index.html) with the headers shared memory and wasm threads need.

Open http://localhost:4173 on the same device: localhost counts as a secure context, a LAN address does not.
"""
import http.server
import pathlib
import socketserver
import sys

DIST_DIR = pathlib.Path(__file__).resolve().parent.parent / "docs"


class Handler(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=str(DIST_DIR), **kwargs)

    def end_headers(self):
        self.send_header("Cache-Control", "no-store, no-cache, must-revalidate, max-age=0")
        self.send_header("Cross-Origin-Opener-Policy", "same-origin")
        self.send_header("Cross-Origin-Embedder-Policy", "require-corp")
        self.send_header("Cross-Origin-Resource-Policy", "same-origin")
        self.send_header(
            "Content-Security-Policy",
            "default-src * 'unsafe-inline' 'unsafe-eval' 'wasm-unsafe-eval' data: blob:;",
        )
        super().end_headers()


class ReusableTCPServer(socketserver.TCPServer):
    allow_reuse_address = True


if __name__ == "__main__":
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 4173
    with ReusableTCPServer(("127.0.0.1", port), Handler) as httpd:
        print(f"Open http://localhost:{port}", flush=True)
        httpd.serve_forever()
