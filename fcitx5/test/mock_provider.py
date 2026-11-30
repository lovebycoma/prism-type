#!/usr/bin/env python3
"""A tiny OpenAI-compatible server for tests. It answers with the text inside
<text> tags, upper-cased, so results are predictable. With a response_format,
the answer is wrapped as {"result": ...} like a structured reply."""

import json
import sys
from http.server import BaseHTTPRequestHandler, HTTPServer


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        body = json.dumps({"data": [{"id": "mock-chat"}]}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.end_headers()
        self.wfile.write(body)

    def do_POST(self):
        request = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        prompt = request["messages"][-1]["content"]
        reply = prompt.split("<text>\n")[-1].split("\n</text>")[0].upper()
        if "response_format" in request:
            reply = json.dumps({"result": reply}, ensure_ascii=False)
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.end_headers()
        for part in (reply[:3], reply[3:]):
            chunk = {"choices": [{"delta": {"content": part}}]}
            self.wfile.write(f"data: {json.dumps(chunk)}\n\n".encode())
        self.wfile.write(b"data: [DONE]\n\n")


HTTPServer(("127.0.0.1", int(sys.argv[1])), Handler).serve_forever()
