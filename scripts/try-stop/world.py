"""world.py [milliseconds]: a model on this computer that answers in no time and costs nothing: it repeats each line with a word before it, and its reviewer corrects every fourth.
It stands where Ollama would, so moru is started as everybody starts it."""
import json, re, sys, threading, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

SLOW = 0.0
# Where Ollama answers, which moru asks as one of the AIs on this computer.
PORT = 11434
ROW = re.compile(r'^(\d[\d.]*) (?:\[[^\]]*\] )?(".*")$')
asked = 0


def rows(said):
    found = []
    for line in said.split("\n"):
        if hit := ROW.match(line):
            try:
                found.append((hit[1], json.loads(hit[2])))
            except ValueError:
                pass
    return found


def answer(said):
    wanted, lines = said.split("\n")[-1], rows(said)
    if wanted.startswith(("Translate ", "These rows are translated")):
        return json.dumps({number: f"번역 {text}" for number, text in lines}, ensure_ascii=False)
    if wanted.startswith("Correct what"):
        return json.dumps({"rows": {number: {"kind": "style", "text": f"검수한 {text}", "why": "말투"} for at, (number, text) in enumerate(lines) if at % 4 == 1}, "names": []}, ensure_ascii=False)
    return json.dumps({"about": "작은 모드팩"}, ensure_ascii=False)


class Model(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *_):
        pass

    def says(self, body, kind="application/json", status=200):
        data = body if isinstance(body, bytes) else json.dumps(body, ensure_ascii=False).encode()
        self.send_response(status)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        if self.path == "/v1/models":
            self.says({"object": "list", "data": [{"id": "echo", "object": "model"}]})
        elif self.path == "/api/tags":
            self.says({"models": [{"name": "echo", "model": "echo"}]})
        elif self.path == "/asked":
            self.says({"asked": asked})
        else:
            self.says({}, status=404)

    def do_POST(self):
        global asked
        body = json.loads(self.rfile.read(int(self.headers.get("Content-Length", 0))))
        asked += 1
        time.sleep(SLOW)
        last = body["messages"][-1]["content"]
        said = answer(last if isinstance(last, str) else "".join(part.get("text", "") for part in last))
        if self.path == "/api/chat":
            whole = {"model": "echo", "message": {"role": "assistant", "content": said}, "done": True, "done_reason": "stop", "prompt_eval_count": 10, "eval_count": 5}
            return self.says((json.dumps(whole, ensure_ascii=False) + "\n").encode(), "application/x-ndjson")
        part = lambda delta, end: "data: " + json.dumps({"id": "x", "object": "chat.completion.chunk", "model": "echo", "choices": [{"index": 0, "delta": delta, "finish_reason": end}]}, ensure_ascii=False) + "\n\n"
        self.says((part({"role": "assistant", "content": said}, None) + part({}, "stop") + "data: [DONE]\n\n").encode(), "text/event-stream")


class Server(ThreadingHTTPServer):
    def handle_error(self, *_):
        """moru goes away with its lines open when it is closed."""


def serve():
    server = Server(("127.0.0.1", PORT), Model)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server


if __name__ == "__main__":
    SLOW = int(sys.argv[1]) / 1000 if len(sys.argv) > 1 else SLOW
    serve()
    print("ready", flush=True)
    threading.Event().wait()
