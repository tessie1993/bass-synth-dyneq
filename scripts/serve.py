#!/usr/bin/env python3
"""Minimal HTTP server for dist/bass-synth.html with WASM/AudioWorklet-friendly headers."""
import http.server
import pathlib
import socketserver

DIST_DIR = pathlib.Path(__file__).resolve().parent.parent / "dist"


class Handler(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=str(DIST_DIR), **kwargs)

    def end_headers(self):
        self.send_header("Cache-Control", "no-store, no-cache, must-revalidate, max-age=0")
        self.send_header("Access-Control-Allow-Origin", "*")
        self.send_header(
            "Content-Security-Policy",
            "default-src * 'unsafe-inline' 'unsafe-eval' 'wasm-unsafe-eval' data: blob:;",
        )
        super().end_headers()


class ReusableTCPServer(socketserver.TCPServer):
    allow_reuse_address = True


if __name__ == "__main__":
    with ReusableTCPServer(("0.0.0.0", 4173), Handler) as httpd:
        print("Serving bass-synth on http://0.0.0.0:4173", flush=True)
        httpd.serve_forever()
