"""Stands for maven.minecraftforge.net, which now and then thinks for half a minute before it says anything, and says of a file it has that there is none.
Here it does so every time: a file comes after so many seconds, a list or a checksum after half of that. An odd one also says 404 the first time it is asked for the installer's
checksum and for about every fifth library. What it sends in the end is what the real server has."""
import collections, hashlib, http.server, pathlib, re, shutil, socket, ssl, subprocess, sys, threading, time

NAME = "maven.minecraftforge.net"
HOSTS = r"C:\Windows\System32\drivers\etc\hosts"


def run(*words, folder):
    done = subprocess.run([str(word) for word in words], cwd=folder, capture_output=True, text=True, errors="replace")
    if done.returncode:
        raise SystemExit(f"{words[0]}: {done.stdout[-300:]} {done.stderr[-600:]}")


def certified(folder):
    """A certificate for that name, by an authority that exists only here."""
    openssl = shutil.which("openssl") or r"C:\Program Files\Git\usr\bin\openssl.exe"
    (folder / "leaf.cnf").write_text(f"subjectAltName=DNS:{NAME}\nbasicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature,keyEncipherment\nextendedKeyUsage=serverAuth\n")
    (folder / "request.cnf").write_text("[req]\ndistinguished_name=name\nx509_extensions=ca\nprompt=no\n[name]\nCN=For this test only\n"
                                        "[ca]\nbasicConstraints=critical,CA:TRUE\nkeyUsage=critical,keyCertSign,cRLSign\nsubjectKeyIdentifier=hash\n")
    run(openssl, "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "2", "-config", "request.cnf", "-keyout", "ca.key", "-out", "ca.crt", folder=folder)
    run(openssl, "req", "-newkey", "rsa:2048", "-nodes", "-config", "request.cnf", "-subj", f"/CN={NAME}", "-keyout", "leaf.key", "-out", "leaf.csr", folder=folder)
    run(openssl, "x509", "-req", "-days", "2", "-in", "leaf.csr", "-CA", "ca.crt", "-CAkey", "ca.key", "-CAcreateserial", "-extfile", "leaf.cnf", "-out", "leaf.crt", folder=folder)


class Slow:
    def __init__(self, folder, seconds, port=443, is_odd=True):
        self.folder, self.seconds, self.is_odd = pathlib.Path(folder), seconds, is_odd
        self.folder.mkdir(parents=True, exist_ok=True)
        self.real = socket.gethostbyname(NAME)
        self.asked, self.said, self.kept, self.lock = collections.Counter(), [], {}, threading.Lock()
        certified(self.folder)
        desk = self

        class Answer(http.server.BaseHTTPRequestHandler):
            protocol_version = "HTTP/1.1"

            def do_GET(self):
                desk.answer(self)

            do_HEAD = do_GET

            def log_message(self, *_):
                pass

        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", port), Answer)
        self.server.daemon_threads = True
        self.server.handle_error = lambda *_: None
        secure = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        secure.load_cert_chain(self.folder / "leaf.crt", self.folder / "leaf.key")
        # Each one shakes hands on its own thread.
        self.server.socket = secure.wrap_socket(self.server.socket, server_side=True, do_handshake_on_connect=False)
        threading.Thread(target=self.server.serve_forever, daemon=True).start()

    def stands_in(self):
        """From now on this computer takes it for the real one."""
        run("certutil", "-addstore", "-f", "Root", self.folder / "ca.crt", folder=self.folder)
        with open(HOSTS, "a") as hosts:
            hosts.write(f"\n127.0.0.1 {NAME}\n")
        subprocess.run(["ipconfig", "/flushdns"], capture_output=True)
        done = subprocess.run(["curl.exe", "-sS", "-o", "NUL", "-w", "%{http_code} from %{remote_ip} after %{time_starttransfer} s", "--ssl-no-revoke", f"https://{NAME}/ready"],
                              capture_output=True, text=True, timeout=60)
        return f"{done.stdout} {done.stderr}".strip()

    def fetched(self, path):
        """What the real one says to that, asked once."""
        with self.lock:
            lock = self.kept.setdefault(path, [threading.Lock(), None])
        with lock[0]:
            if lock[1] is None:
                into = self.folder / hashlib.sha1(path.encode()).hexdigest()
                words = ["curl", "-sSL", "--max-time", "90", "--retry", "3", "--resolve", f"{NAME}:443:{self.real}", "-o", str(into), "-w", "%{http_code}", f"https://{NAME}{path}"]
                done = subprocess.run(words, capture_output=True, text=True)
                status = int(done.stdout[-3:] or 0) or 502
                lock[1] = (status, into.read_bytes() if into.exists() else b"")
        return lock[1]

    def answer(self, asks):
        began, path = time.monotonic(), asks.path
        if path == "/ready":
            status, body, waits = 200, b"ready", 0
        else:
            with self.lock:
                self.asked[path] += 1
                is_first = self.asked[path] == 1
            status, body = self.fetched(path)
            waits = self.seconds if path.endswith((".jar", ".zip")) else self.seconds / 2
            is_doubtful = self.is_odd and (path.endswith("-installer.jar.sha1") or path.endswith(".jar") and "installer" not in path and int(hashlib.sha1(path.encode()).hexdigest(), 16) % 5 == 0)
            if is_first and is_doubtful and status == 200:
                status, body = 404, b"not found"
        time.sleep(max(0, began + waits - time.monotonic()))
        whole, part = len(body), re.fullmatch(r"bytes=(\d+)-(\d*)", asks.headers.get("Range") or "")
        if part and status == 200 and int(part[1]) < whole:
            first, last = int(part[1]), min(int(part[2] or whole - 1), whole - 1)
            status, body = 206, body[first:last + 1]
        is_there = True
        try:
            asks.send_response(status)
            if status == 206:
                asks.send_header("Content-Range", f"bytes {first}-{last}/{whole}")
            asks.send_header("Content-Length", str(len(body)))
            asks.end_headers()
            if asks.command == "GET":
                asks.wfile.write(body)
            asks.wfile.flush()
        except OSError:
            is_there = False
            asks.close_connection = True
        if path != "/ready":
            with self.lock:
                self.said.append((path, status, is_there))

    def heard(self):
        """What it was asked and what became of the answers."""
        with self.lock:
            said, asked = list(self.said), sum(self.asked.values())
        came = collections.Counter(status for _, status, is_there in said if is_there)
        gone = sum(not is_there for _, _, is_there in said)
        answers = ", ".join(f"{count} times {status}" for status, count in sorted(came.items())) or "nothing"
        return f"it was asked {asked} times for {len(self.asked)} files and said {answers}; {gone} times nobody was waiting any more"


if __name__ == "__main__":
    slow = Slow(sys.argv[1], float(sys.argv[2]), int(sys.argv[3]))
    print("ready", flush=True)
    time.sleep(float(sys.argv[4]))
    print(slow.heard())
