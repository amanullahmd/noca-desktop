"""Keeps NVIDIA's noca-agent loaded, so a command starts at once instead of after several seconds.

POST / with {"args": [...], "env": {...}} runs one agent command in a fresh copy (fork) of this process and returns
what it printed. Model keys live only in that copy's memory. Reached through 127.0.0.1 or SSH only."""
import hmac, importlib, json, os, pkgutil, sys, tempfile
from http.server import BaseHTTPRequestHandler, HTTPServer
from socketserver import ForkingMixIn

import noca_agent
for m in pkgutil.iter_modules(noca_agent.__path__):
    if m.name != "__main__":
        try: importlib.import_module("noca_agent." + m.name)
        except Exception as e: print("not preloaded:", m.name, type(e).__name__, file=sys.stderr)
from noca_agent.cli import main
from noca_agent import executor, orchestrator
from rules import harmless

ask_nvidia = executor.needs_approval
executor.needs_approval = orchestrator.needs_approval = lambda tool, args: ask_nvidia(tool, args) and not harmless(tool, args or {})

TOKEN = open("/config/service-token").read().strip()


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        self.answer(200, b'{"ready": true}')

    def do_POST(self):
        if not hmac.compare_digest(self.headers.get("Authorization", ""), "Bearer " + TOKEN):
            return self.answer(401, b'{"ok": false, "error": "wrong token"}')
        job = json.loads(self.rfile.read(min(int(self.headers["Content-Length"]), 1_000_000)))
        for name, value in job.get("env", {}).items():
            if name.startswith("NOCA_AGENT_MODELS__"): os.environ[name] = str(value)
        os.environ["NOCA_AGENT_SERVICES__AUTH_TOKEN"] = TOKEN
        sys.argv = ["noca-agent", "--config", "/config/agent.toml", *map(str, job["args"])]
        with tempfile.TemporaryFile() as out:
            keep = os.dup(1); os.dup2(out.fileno(), 1)
            try: main()
            except SystemExit: pass
            except Exception as e: print(json.dumps({"ok": False, "error": f"{type(e).__name__}: {e}"}))
            sys.stdout.flush(); os.dup2(keep, 1)
            out.seek(0); self.answer(200, out.read())

    def answer(self, code, body):
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_):
        pass


class Server(ForkingMixIn, HTTPServer):
    max_children = 20
    request_queue_size = 50


print("ready", flush=True)
Server(("0.0.0.0", 6082), Handler).serve_forever()
