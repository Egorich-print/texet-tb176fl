#!/usr/bin/env python3
"""Open a local virtual teXet reader with the Rust reader app behind it."""

from __future__ import annotations

import argparse
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import subprocess
import sys
from threading import Lock, Thread
import webbrowser


ROOT = Path(__file__).resolve().parent.parent
WEB = ROOT / "apps" / "simulator-cli" / "web"
STATIC = {
    "/": ("reader.html", "text/html; charset=utf-8"),
    "/reader.css": ("reader.css", "text/css; charset=utf-8"),
    "/reader.js": ("reader.js", "text/javascript; charset=utf-8"),
}
PGM = b"P5\n600 800\n255\n"
PIXELS = 600 * 800


class Reader:
    def __init__(self, process: subprocess.Popen):
        self.process = process
        self.lock = Lock()
        self.frame = self.read_frame()

    def read_frame(self) -> tuple[str, bytes]:
        output = self.process.stdout
        status = output.readline(64)
        if status == b"ERROR\n":
            raise ValueError("неизвестная команда")
        if not status.endswith(b"\n") or output.read(len(PGM)) != PGM:
            raise OSError("процесс читалки завершился или передал неполный кадр")
        pixels = output.read(PIXELS)
        if len(pixels) != PIXELS:
            raise OSError("процесс читалки передал неполный кадр")
        return status.decode("ascii").strip(), pixels

    def update(self, event: bytes) -> tuple[str, bytes]:
        with self.lock:
            self.process.stdin.write(event + b"\n")
            self.process.stdin.flush()
            self.frame = self.read_frame()
            return self.frame


class Handler(BaseHTTPRequestHandler):
    def setup(self):
        self.request.settimeout(10)
        super().setup()

    def reply(self, status: int, content_type: str, body: bytes, frame: str | None = None):
        self.send_response(status)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.send_header("X-Content-Type-Options", "nosniff")
        self.send_header("Content-Security-Policy", "default-src 'self'; frame-ancestors 'none'")
        if frame is not None:
            self.send_header("X-Reader-Frame", frame)
        self.end_headers()
        self.wfile.write(body)

    def log_request(self, code="-", size="-"):
        if isinstance(code, int) and code >= 400 and self.path != "/favicon.ico":
            super().log_request(code, size)

    def check_host(self) -> bool:
        if self.headers.get("Host") == self.server.local_host:
            return True
        self.send_error(403)
        return False

    def do_GET(self):
        if not self.check_host():
            return
        if self.path == "/frame":
            info, pixels = self.server.reader.frame
            self.reply(200, "application/octet-stream", pixels, info)
        elif self.path in STATIC:
            filename, content_type = STATIC[self.path]
            self.reply(200, content_type, (WEB / filename).read_bytes())
        elif self.path == "/favicon.ico":
            self.reply(204, "image/png", b"")
        else:
            self.send_error(404)

    def do_POST(self):
        if not self.check_host():
            return
        if self.path != "/input":
            self.send_error(404)
            return
        if self.headers.get("Origin") != f"http://{self.server.local_host}":
            self.send_error(403)
            return
        size = self.headers.get("Content-Length", "")
        if not size.isascii() or not size.isdecimal() or len(size) > 2 or not 1 <= int(size) <= 64:
            self.send_error(400)
            return
        event = self.rfile.read(int(size))
        if len(event) != int(size) or not all(32 <= byte <= 126 for byte in event):
            self.send_error(400)
            return
        try:
            info, pixels = self.server.reader.update(event)
        except ValueError:
            self.send_error(400)
            return
        except OSError:
            self.send_error(503)
            return
        self.reply(200, "application/octet-stream", pixels, info)


def main() -> int:
    parser = argparse.ArgumentParser(description="Запускает виртуальную читалку teXet TB-176FL.")
    parser.add_argument("books", nargs="*", type=Path, help="добавить книги в библиотеку при запуске")
    parser.add_argument("--port", type=int, default=0, help="локальный порт (по умолчанию свободный)")
    parser.add_argument("--no-open", action="store_true", help="напечатать адрес без запуска браузера")
    args = parser.parse_args()
    if not 0 <= args.port <= 65535:
        parser.error("--port должен быть в пределах 0–65535")

    books = [str(path.expanduser().absolute()) for path in args.books]
    command = [
        "cargo", "run", "--locked", "--release", "-p", "simulator-cli",
        "--bin", "tb176fl-reader", "--", *books,
    ]
    try:
        with ThreadingHTTPServer(("127.0.0.1", args.port), Handler) as server:
            server.local_host = "127.0.0.1"
            if server.server_port != 80:
                server.local_host += f":{server.server_port}"
            with subprocess.Popen(command, cwd=ROOT, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as process:
                try:
                    server.reader = Reader(process)
                    url = f"http://{server.local_host}/"
                    print(f"Виртуальная читалка · {url}\nОстановка · Ctrl+C", flush=True)
                    if not args.no_open:
                        Thread(target=webbrowser.open, args=(url,), daemon=True).start()
                    server.serve_forever()
                finally:
                    process.stdin.close()
    except KeyboardInterrupt:
        return 0
    except OSError as error:
        print(f"Виртуальная читалка: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
