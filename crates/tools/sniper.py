#!/usr/bin/env python3
# VARM の ASW の銃声（crates/varm/sounds/sniper.wav）を、shot.wav を低く・重く・派手にして、短い残響を足して作る
#   python3 crates/tools/sniper.py
import math
import os
import random
import struct
import wave

RATE = 48000
SOUNDS = os.path.join(os.path.dirname(__file__), "../varm/sounds")
PITCH = 0.73  # 元の録音を鳴らす速さ
CRACK = 0.12  # 鳴り始めから高い音まで残す秒数。そのあと同じ時間をかけて鈍らせる
DULL = 9000.0  # 鈍らせるときに残す高さ（Hz）
LOW = 1.1  # 180Hz より下を足す量
BODY = 0.6  # 「ァン」と伸びる胴鳴りの大きさ
THUMP = 0.55  # 撃った瞬間の低い「ドン」の大きさ
DRIVE = 7.0  # 歪ませる強さ
SNAP = 1.6  # 撃った瞬間に重ねる、元の速さの録音の高い音の大きさ
SHELF = 5.5  # 2500Hz より上を持ち上げる量
BASS = 1.5  # 高い音を持ち上げたあとに、150Hz より下を足す量
LIMIT = 5.0  # 最後に出っ張りを丸める強さ
TAIL = 0.4  # 鳴り始めから録音の余韻を絞り始めるまでの秒数
ROOM = 0.8  # 残響が 60dB 小さくなるまでの秒数
DAMP = 5500.0  # 残響に残す高さ（Hz）
WET = 0.35  # 残響の大きさ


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


def limit(samples, strength):
    top = max(abs(v) for v in samples)
    return [math.tanh(strength * v / top) / math.tanh(strength) for v in samples]


# Schroeder の残響。並べた櫛形フィルタ（返りを鈍らせる）のあとに、全域通過フィルタを続ける
def reverb(samples, seconds, damp, pre):
    n = len(samples) + int((seconds + pre) * RATE)
    dry = [0.0] * int(pre * RATE) + samples + [0.0] * (n - len(samples) - int(pre * RATE))
    wet = [0.0] * n
    step = 1 - math.exp(-math.tau * damp / RATE)
    for d in (1687, 1801, 1951, 2111, 2293, 2411):
        gain = 10 ** (-3 * d / (seconds * RATE))
        buf = [0.0] * d
        last = 0.0
        for i in range(n):
            out = buf[i % d]
            last += step * (out - last)
            buf[i % d] = dry[i] + last * gain
            wet[i] += out
    for d, gain in ((347, 0.6), (113, 0.6), (37, 0.6)):
        buf = [0.0] * d
        out = []
        for i in range(n):
            back = buf[i % d]
            v = wet[i] + back * gain
            buf[i % d] = v
            out.append(back - v * gain)
        wet = out
    return wet


def onset(samples):
    return next(i for i, v in enumerate(samples) if abs(v) > 0.05)


raw = read("shot.wav")
x = speed(raw, PITCH)
start = onset(x)
keep = int(CRACK * RATE)


def bright(i):
    t = i - start
    return 0.0 if t < 0 else 1.0 if t < keep else max(0.0, 1.0 - (t - keep) / keep)


x = [low + (v - low) * bright(i) for i, (v, low) in enumerate(zip(x, lowpass(lowpass(x, DULL), DULL)))]
x = [v + low * LOW for v, low in zip(x, lowpass(lowpass(x, 180.0), 180.0))]
# 胴鳴りは 150〜1500Hz の雑音
n = int(0.35 * RATE)
rng = random.Random(7)
noise = [rng.uniform(-1, 1) for _ in range(n)]
band = [a - b for a, b in zip(lowpass(lowpass(noise, 1500.0), 1500.0), lowpass(lowpass(noise, 150.0), 150.0))]
band_top = max(abs(v) for v in band)
top = max(abs(v) for v in x)
for i in range(min(n, len(x) - start)):
    t = i / RATE
    x[start + i] += band[i] / band_top * top * BODY * math.exp(-t * 14) * min(t / 0.003, 1)
phase = 0.0
for i in range(start, min(start + int(0.5 * RATE), len(x))):
    t = (i - start) / RATE
    phase += math.tau * (42 + 100 * math.exp(-t * 30)) / RATE
    x[i] += math.sin(phase) * math.exp(-t * 9) * THUMP * top * min(t / 0.002, 1)
x = limit(x, DRIVE)
# 高い音は、歪ませたあとに重ねて、つぶれないようにする
raw_start = onset(raw)
high = [v - low for v, low in zip(raw, lowpass(lowpass(raw, 2000.0), 2000.0))]
for i in range(min(int(0.12 * RATE), len(x) - start, len(high) - raw_start)):
    x[start + i] += high[raw_start + i] * SNAP * math.exp(-i / RATE * 25)
x = [v + (v - low) * SHELF for v, low in zip(x, lowpass(x, 2500.0))]
x = [v + low * BASS for v, low in zip(x, lowpass(lowpass(x, 150.0), 150.0))]
x = limit(x, LIMIT)
cut, fade = start + int(TAIL * RATE), int(0.1 * RATE)
x = [v * max(0.0, 1.0 - max(0, i - cut) / fade) for i, v in enumerate(x[: cut + fade])]
room = reverb(lowpass(x, DAMP), ROOM, DAMP, 0.025)
room_top = max(abs(v) for v in room)
out = [(x[i] if i < len(x) else 0.0) + room[i] / room_top * WET for i in range(len(room))]
# 残響の終わりは、ぷつりと切れないように絞る
fade = int(0.3 * RATE)
for i in range(fade):
    out[-1 - i] *= i / fade
write("sniper.wav", out, 0.9)
