#!/usr/bin/env python3
# タイトルの決定、戻る、ランク送り。Mac で python3 crates/tools/menu.py
import array
import math
from pathlib import Path
import subprocess
import tempfile
import wave

HERE = Path(__file__).resolve().parent
OUT = HERE / "../varm/sounds"
RATE = 48000


def read(path):
    with wave.open(str(path)) as f:
        assert (f.getframerate(), f.getnchannels(), f.getsampwidth()) == (RATE, 1, 2)
        return array.array("h", f.readframes(f.getnframes()))


def write(name, data):
    peak = max(map(abs, data))
    pcm = array.array("h", (round(x * 30000 / peak) for x in data))
    with wave.open(str(OUT / name), "wb") as f:
        f.setparams((1, 2, RATE, 0, "NONE", ""))
        f.writeframes(pcm.tobytes())


# タイトル曲冒頭の強い一打。次の打音の前で絞る
with tempfile.TemporaryDirectory() as folder:
    path = Path(folder) / "title.wav"
    subprocess.run(["afconvert", "-f", "WAVE", "-d", "LEI16@48000", "-c", "1",
                    HERE / "opening/music.m4a", path], check=True)
    title = read(path)

def attack(start, end):
    hit = title[int(start * RATE):int(end * RATE)]
    for i in range(len(hit)):
        hit[i] = int(hit[i] * min(1, i / 72, ((len(hit) - 1 - i) / 3000) ** 2))
    return hit


# 決定には約 1.03 秒のアタックを使う
# 約0.25秒後の次の打音を入れず、最初の一打の反射音だけで余韻を伸ばす
confirm = attack(1.026, 1.270)
tail = [0.0] * round(0.410 * RATE)
for delay, gain in [(0, 1), (71, 0.21), (103, 0.17), (137, 0.14), (166, 0.10)]:
    offset = delay * RATE // 1000
    for i, sample in enumerate(confirm):
        tail[offset + i] += sample * gain
write("confirm.wav", tail)

# 逆再生の一打に、低くなりながら吸い込まれる音を重ねる
hit = attack(0.178, 0.32)
back = []
for i, sample in enumerate(reversed(hit)):
    t = i / (len(hit) - 1)
    phase = math.tau * (i / RATE) * (950 - 430 * t)
    back.append(sample + 8500 * math.sin(phase) * t ** 2 * min(1, (1 - t) * 12))
write("back.wav", back)

# レコードを手で押し出して止める。戻すときは同じ溝を逆向きに速く引く
record = read(OUT / "record.wav")
for forward in (True, False):
    scratch = []
    count = int(RATE * (0.155 if forward else 0.125))
    for i in range(count):
        t = i / (count - 1)
        position = 0.5 - 0.5 * math.cos(math.pi * t)
        at = RATE * (0.012 + 0.205 * (position if forward else 1 - position))
        j = int(at)
        sample = record[j] + (record[j + 1] - record[j]) * (at - j)
        scratch.append(sample * math.sin(math.pi * t))
    write("forward.wav" if forward else "reverse.wav", scratch)
