"""Static dev server for the Tauri frontend with no-cache headers.

WebView2 caches aggressively (the cache survives app restarts), which can leave
the webview running stale JS/CSS after the frontend changes. Sending no-cache
headers forces a fresh load on every launch.

Usage: python dev_server.py   (serves ./src at http://localhost:1420)
"""
import http.server
import os
import socketserver

PORT = 1420
ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "src")


class NoCacheHandler(http.server.SimpleHTTPRequestHandler):
    def end_headers(self):
        self.send_header("Cache-Control", "no-store, no-cache, must-revalidate, max-age=0")
        self.send_header("Pragma", "no-cache")
        self.send_header("Expires", "0")
        super().end_headers()

    def log_message(self, fmt, *args):
        pass  # keep the console quiet


if __name__ == "__main__":
    os.chdir(ROOT)
    socketserver.TCPServer.allow_reuse_address = True
    with socketserver.TCPServer(("127.0.0.1", PORT), NoCacheHandler) as httpd:
        print(f"Serving {ROOT} at http://localhost:{PORT} (no-cache)")
        httpd.serve_forever()
