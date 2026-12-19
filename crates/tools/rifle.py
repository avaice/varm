#!/usr/bin/env python3
# VARM の AK の銃声（crates/varm/sounds/rifle.wav）を、shot.wav を低く・太く・荒くして作る
#   python3 crates/tools/rifle.py
import math
import os
import struct
import wave

RATE = 48000
SOUNDS = os.path.join(os.path.dirname(__file__), "../varm/sounds")
PITCH = 0.8  # 元の録音を鳴らす速さ
LOW = 3.5  # 220Hz より下を足す量
THUMP = 0.55  # 撃った瞬間の低い「ドン」の大きさ
DRIVE = 3.2  # 歪ませる強さ
TAIL = 0.26  # 鳴り始めから余韻を絞り始めるまでの秒数。連射で濁らないように短くする
FADE = 0.08  # 余韻を絞りきるまでの秒数


def read(name):
    with wave.open(os.path.join(SOUNDS, name)) as file:
        raw = file.readframes(file.getnframes())
    return [v / 32768 for v in struct.unpack(f"<{len(raw) // 2}h", raw)]


def write(name, samples, peak):
    top = max(abs(v) for v in samples)
    with wave.open(os.path.join(SOUNDS, name), "wb") as file:
        file.setnchannels(1)
        file.setsampwidth(2)
        file.setframerate(RATE)
        file.writeframes(b"".join(struct.pack("<h", int(v / top * peak * 32767)) for v in samples))


def speed(samples, rate):
    out = []
    at = 0.0
    while at < len(samples) - 1:
        i = int(at)
        out.append(samples[i] + (samples[i + 1] - samples[i]) * (at - i))
        at += rate
    return out


def lowpass(samples, hz):
    step = 1 - math.exp(-math.tau * hz / RATE)
    out, last = [], 0.0
    for v in samples:
        last += step * (v - last)
        out.append(last)
    return out


x = speed(read("shot.wav"), PITCH)
x = [v + low * LOW for v, low in zip(x, lowpass(lowpass(x, 220.0), 220.0))]
start = next(i for i, v in enumerate(x) if abs(v) > 0.05)
phase = 0.0
for i in range(start, min(start + int(0.18 * RATE), len(x))):
    t = (i - start) / RATE
    phase += math.tau * (58.0 + 110.0 * math.exp(-t * 40.0)) / RATE
    x[i] += math.sin(phase) * math.exp(-t * 22.0) * THUMP * min(t / 0.0015, 1.0)
top = max(abs(v) for v in x)
x = [math.tanh(DRIVE * v / top) / math.tanh(DRIVE) for v in x]
cut, fade = start + int(TAIL * RATE), int(FADE * RATE)
x = [v * max(0.0, 1.0 - max(0, i - cut) / fade) for i, v in enumerate(x[: cut + fade])]
write("rifle.wav", x, 0.9)
