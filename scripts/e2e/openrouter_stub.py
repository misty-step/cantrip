#!/usr/bin/env python3
"""Loopback OpenRouter stub. Scenario from argv[2]; logs each request's path and
non-secret payload fields to argv[3] (JSON lines)."""
import json, sys, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
port, scenario, log = int(sys.argv[1]), sys.argv[2], sys.argv[3]
class H(BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def reply(self, code, obj):
        b = json.dumps(obj).encode()
        self.send_response(code); self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(b))); self.end_headers(); self.wfile.write(b)
    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        content = body.get("messages", [{}])[0].get("content")
        audio = isinstance(content, list) and any(p.get("type") == "input_audio" for p in content)
        rec = {"path": self.path, "model": body.get("model"), "provider": body.get("provider"),
               "keyterms": body.get("keyterms"), "language": body.get("language"),
               "reasoning": body.get("reasoning"), "max_tokens": body.get("max_tokens"),
               "has_audio": audio, "auth_bearer": self.headers.get("Authorization", "").startswith("Bearer ")}
        with open(log, "a") as f: f.write(json.dumps(rec) + "\n")
        if audio:
            if scenario == "stt500": return self.reply(500, {"error": {"message": "upstream"}})
            words = "" if scenario == "sttempty" else "send it to ana on monday wait no actually tuesday"
            if body.get("response_format"):
                words = json.dumps({"text": words, "segments": []})
            return self.reply(200, {"choices": [{"finish_reason": "stop", "message": {"content": words}}]})
        if scenario == "llm500": return self.reply(500, {"error": {"message": "x"}})
        if scenario == "llmempty": return self.reply(200, {"choices": [{"finish_reason": "stop", "message": {"content": ""}}]})
        if scenario == "llmlength": return self.reply(200, {"choices": [{"finish_reason": "length", "message": {"content": "Send it to"}}]})
        if scenario == "llmslow": time.sleep(6)
        return self.reply(200, {"choices": [{"finish_reason": "stop", "message": {"content": "Send it to Ana on Tuesday."}}]})
ThreadingHTTPServer(("127.0.0.1", port), H).serve_forever()
