#!/usr/bin/env python3
"""Simple mock origin server for testing edge server"""
from http.server import HTTPServer, BaseHTTPRequestHandler
import time
import json

class TestOriginHandler(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path == '/media/test.html':
            content = b'''<!DOCTYPE html>
<html>
<head><title>Test Page</title></head>
<body>
    <h1>Hello from Origin Server!</h1>
    <p>This is test content for edge server caching and compression.</p>
    <p>Lorem ipsum dolor sit amet, consectetur adipiscing elit.</p>
</body>
</html>'''
            self.send_response(200)
            self.send_header('Content-Type', 'text/html')
            self.send_header('Content-Length', str(len(content)))
            self.end_headers()
            self.wfile.write(content)
            print(f"[{time.strftime('%H:%M:%S')}] Served /media/test.html")
            
        elif self.path == '/media/large.json':
            # Large JSON for compression testing (>1KB)
            data = {"users": [{"id": i, "name": f"User {i}", "email": f"user{i}@example.com", "description": "Lorem ipsum dolor sit amet, consectetur adipiscing elit. Sed do eiusmod tempor incididunt ut labore et dolore magna aliqua."} for i in range(50)]}
            content = json.dumps(data, indent=2).encode()
            self.send_response(200)
            self.send_header('Content-Type', 'application/json')
            self.send_header('Content-Length', str(len(content)))
            self.end_headers()
            self.wfile.write(content)
            print(f"[{time.strftime('%H:%M:%S')}] Served /media/large.json ({len(content)} bytes)")
            
        else:
            self.send_response(404)
            self.end_headers()
    
    def log_message(self, format, *args):
        pass

if __name__ == '__main__':
    server = HTTPServer(('localhost', 8080), TestOriginHandler)
    print("Mock origin server running on http://localhost:8080")
    print("Available endpoints:")
    print("  - /media/test.html (HTML content)")
    print("  - /media/large.json (JSON content, >1KB for compression testing)")
    server.serve_forever()
