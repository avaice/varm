#!/usr/bin/env python3
# VARM のターンテーブルのレコードと声を、crates/varm/music/acid_breakbeat.mp3 から切り出す（Mac の afconvert を使う）
#   python3 crates/tools/record.py         record.json の範囲で、record.wav（繰り返す曲）と vocal.wav（声）を作る
#   python3 crates/tools/record.py edit    範囲をブラウザで選ぶ。保存すると作り直す
#   python3 crates/tools/record.py vocal   vocal.wav の先頭を 0 秒として選ぶ
import array
import http.server
import json
import os
import subprocess
import sys
import tempfile
import wave
import webbrowser

RATE = 48000
HERE = os.path.dirname(os.path.abspath(__file__))
SOURCE = os.path.join(HERE, "../varm/music/acid_breakbeat.mp3")
RANGES = os.path.join(HERE, "record.json")
PAGE = os.path.join(HERE, "record.html")
OUT = os.path.join(HERE, "../varm/sounds")
FADE = int(0.02 * RATE)
PORT = 8765


def ranges():
    with open(RANGES) as file:
        return json.load(file)


def read():
    with tempfile.TemporaryDirectory() as folder:
        path = os.path.join(folder, "full.wav")
        subprocess.run(["afconvert", "-f", "WAVE", "-d", "LEI16@48000", "-c", "1", SOURCE, path], check=True)
        with wave.open(path) as file:
            return array.array("h", file.readframes(file.getnframes()))


def write(name, samples, peak):
    top = max(abs(v) for v in samples) or 1.0
    data = array.array("h", (int(v / top * peak * 32767) for v in samples))
    with wave.open(os.path.join(OUT, name), "wb") as file:
        file.setnchannels(1)
        file.setsampwidth(2)
        file.setframerate(RATE)
        file.writeframes(data.tobytes())


def make():
    full = read()
    picked = ranges()
    start, end = (int(v * RATE) for v in picked["loop"])
    # 頭の切れ目には、ループの直後の続きを薄めながら重ねて、つなぎ目で音が飛ばないようにする
    record = [float(v) for v in full[start:end]]
    for i in range(min(FADE, len(full) - end)):
        t = i / FADE
        record[i] = record[i] * t + full[end + i] * (1.0 - t)
    write("record.wav", record, 0.6)

    make_vocal(full, picked["vocal"])


def make_vocal(full, bounds):
    start, end = (int(v * RATE) for v in bounds)
    vocal = [float(v) for v in full[start:end]]
    attack, tail = int(0.004 * RATE), int(0.03 * RATE)
    for i in range(min(attack, len(vocal))):
        vocal[i] *= i / attack
    for i in range(min(tail, len(vocal))):
        vocal[-1 - i] *= i / tail
    write("vocal.wav", vocal, 0.6)


class Page(http.server.BaseHTTPRequestHandler):
    def send(self, code, kind, body):
        self.send_response(code)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        files = {"/": (PAGE, "text/html; charset=utf-8"), "/source.mp3": (SOURCE, "audio/mpeg"), "/record.json": (RANGES, "application/json")}
        files["/vocal.wav"] = (os.path.join(OUT, "vocal.wav"), "audio/wav")
        if self.path not in files:
            return self.send(404, "text/plain", b"not found")
        path, kind = files[self.path]
        with open(path, "rb") as file:
            self.send(200, kind, file.read())

    def do_POST(self):
        if self.path not in ("/save", "/vocal"):
            return self.send(404, "text/plain", b"not found")
        try:
            picked = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
            if self.path == "/vocal":
                current = ranges()
                if picked["original"] != current["vocal"]:
                    raise ValueError("保存済みの範囲が変わりました。再読み込みしてください")
                start, end = picked["vocal"]
                a, b = current["vocal"]
                if not a <= start < end <= b or int(start * RATE) >= int(end * RATE):
                    raise ValueError("声の範囲を確認してください")
                picked = dict(current, vocal=[start, end])
                make_vocal(read(), picked["vocal"])
            for name in ["loop", "vocal"]:
                start, end = picked[name]
                if not 0.0 <= start < end:
                    raise ValueError(f"{name}: {start}〜{end}")
            with open(RANGES, "w") as file:
                json.dump({"loop": picked["loop"], "vocal": picked["vocal"]}, file, indent=2)
                file.write("\n")
            if self.path == "/save":
                make()
            self.send(200, "application/json", b"{}")
        except Exception as error:
            self.send(500, "text/plain; charset=utf-8", str(error).encode())

    def log_message(self, *args):
        pass


if sys.argv[1:] in (["edit"], ["vocal"]):
    server = http.server.HTTPServer(("127.0.0.1", PORT), Page)
    url = f"http://127.0.0.1:{PORT}/"
    if sys.argv[1] == "vocal":
        url += "#vocal"
    print(url, flush=True)
    webbrowser.open(url)
    server.serve_forever()
elif not sys.argv[1:]:
    make()
else:
    sys.exit("record.py [edit|vocal]")
