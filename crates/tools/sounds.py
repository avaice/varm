#!/usr/bin/env python3
# VARM の、録音でない効果音を作る（crates/varm/sounds/ の kill1〜5.wav、menu.wav、hit.wav、hurt.wav）
#   python3 crates/tools/sounds.py
import math
import os
import random
import struct
import wave

RATE = 48000
OUT = os.path.join(os.path.dirname(__file__), "../varm/sounds")
# 鐘のように響く倍音。高いものほど小さく、早く消える
PARTIALS = [(1.0, 1.0, 1.0), (2.76, 0.5, 1.9), (5.40, 0.3, 3.2), (8.93, 0.16, 5.0)]


def silence(seconds):
    return [0.0] * int(seconds * RATE)


# at 秒から鳴る、高さ pitch（Hz）の鐘。fade は、音が消えていく速さ
def bell(out, at, pitch, level, fade):
    start = int(at * RATE)
    for i in range(start, len(out)):
        t = (i - start) / RATE
        attack = min(t / 0.002, 1.0)
        for ratio, part, faster in PARTIALS:
            if pitch * ratio > 20000.0:
                continue  # 高すぎる倍音は、折り返して濁る
            out[i] += math.sin(math.tau * pitch * ratio * t) * math.exp(-t * fade * faster) * part * level * attack


# 叩いた瞬間の、短い雑音
def tick(out, at, level, rng):
    start = int(at * RATE)
    last = 0.0
    for i in range(start, min(start + int(0.012 * RATE), len(out))):
        t = (i - start) / RATE
        white = rng.uniform(-1.0, 1.0)
        out[i] += (white - last) * math.exp(-t * 420.0) * level  # 前との差を取って、高い音だけを残す
        last = white


# 腹に響く低い音。高さが下がりながら消える
def thump(out, at, level):
    start = int(at * RATE)
    phase = 0.0
    for i in range(start, min(start + int(0.3 * RATE), len(out))):
        t = (i - start) / RATE
        phase += math.tau * (55.0 + 90.0 * math.exp(-t * 28.0)) / RATE
        out[i] += math.sin(phase) * math.exp(-t * 13.0) * level


# 細かくきらめく高い音
def sparkle(out, at, seconds, level, rng):
    start = int(at * RATE)
    for _ in range(int(seconds * 55)):
        bell(out, at + rng.uniform(0.0, seconds), rng.choice([3520.0, 4186.0, 5274.0, 7040.0]), level * rng.uniform(0.3, 1.0), 26.0)
    return start


def kill(count, rng):
    a, cs, e = 880.0, 1108.7, 1318.5
    if count == 1:
        out = silence(0.45)
        bell(out, 0.0, a, 0.8, 11.0)
        tick(out, 0.0, 0.5, rng)
    elif count == 2:
        out = silence(0.5)
        bell(out, 0.0, cs, 0.8, 10.0)
        bell(out, 0.0, cs / 2, 0.3, 12.0)
        tick(out, 0.0, 0.55, rng)
    elif count == 3:
        out = silence(0.65)
        bell(out, 0.0, e, 0.75, 9.0)
        bell(out, 0.055, e * 1.5, 0.45, 9.0)
        bell(out, 0.0, e / 2, 0.3, 11.0)
        tick(out, 0.0, 0.6, rng)
        thump(out, 0.0, 0.35)
    elif count == 4:
        out = silence(0.9)
        for i, pitch in enumerate([a, e, a * 2]):
            bell(out, i * 0.05, pitch, 0.5 + i * 0.12, 7.5)
        bell(out, 0.1, a * 3, 0.3, 8.0)
        tick(out, 0.0, 0.65, rng)
        thump(out, 0.0, 0.6)
        sparkle(out, 0.12, 0.3, 0.07, rng)
    else:
        out = silence(1.5)
        for i, pitch in enumerate([a, cs, e, a * 2, cs * 2]):
            bell(out, i * 0.045, pitch, 0.42 + i * 0.1, 4.5)
            bell(out, i * 0.045, pitch * 1.004, 0.2, 4.5)  # 少しずらした音を重ねて、うならせる
        bell(out, 0.23, e * 2, 0.5, 4.0)
        bell(out, 0.0, a / 2, 0.4, 6.0)
        tick(out, 0.0, 0.7, rng)
        tick(out, 0.18, 0.5, rng)
        thump(out, 0.0, 0.8)
        thump(out, 0.18, 0.5)
        sparkle(out, 0.2, 0.8, 0.09, rng)
    return out


# スイッチのばねが弾けて、少し遅れて底に当たる
def menu():
    out = silence(0.065)
    rng = random.Random(7)
    for at, pitch, level in [(0.0, 1850, 0.65), (0.011, 760, 1.0)]:
        tick(out, at, level * 0.55, rng)
        bell(out, at, pitch, level, 150)
    return out


# 命中。低い衝撃に、布を叩くような鈍い雑音を重ねる
def hit():
    out = silence(0.18)
    thump(out, 0.0, 0.85)
    rng = random.Random(9)
    noise = 0.0
    for i in range(len(out)):
        noise += 0.22 * (rng.uniform(-1.0, 1.0) - noise)
        out[i] += noise * 2.4 * math.exp(-45 * i / RATE)
    return out


# 被弾。打撃の音程を 2 半音下げ、45ms から余韻を絞る
def hurt():
    out = silence(0.1)
    rng = random.Random(48)
    pitch = 2 ** (-2 / 12)
    low = mid = high = phase = 0.0
    for i in range(len(out)):
        t = i / RATE
        white = rng.uniform(-1, 1)
        low += 0.05 * (white - low)
        mid += 0.30 * (white - mid)
        high += 0.68 * (white - high)
        phase += math.tau * (91 + 177 * math.exp(-78 * t)) * pitch / RATE
        body = 0.95 * math.tanh(1.7 * math.sin(phase) + 0.52 * math.sin(2.13 * phase)) * math.exp(-25 * t)
        snap = math.exp(-230 * t)
        if t > 0.009:
            snap += 0.52 * math.exp(-290 * (t - 0.009))
        grit = 1.44 * (mid - low) * math.exp(-29 * t) + low * 3.8 * math.exp(-42 * t)
        grit += 0.43 * math.sin(math.tau * 365 * pitch * t) * math.exp(-57 * t)
        out[i] = math.tanh(body + 1.155 * (high - mid) * snap + grit) * min(1, t / 0.00035)
    start = int(0.045 * RATE)
    for i in range(start, len(out)):
        out[i] *= 0.5 + 0.5 * math.cos(math.pi * (i - start) / (len(out) - 1 - start))
    return out


def write(name, samples, peak, fade=0.03):
    # 終わりは、ぷつりと切れないように絞る
    tail = int(fade * RATE)
    for i in range(tail):
        samples[-1 - i] *= i / tail
    top = max(abs(v) for v in samples)
    with wave.open(os.path.join(OUT, name), "wb") as file:
        file.setnchannels(1)
        file.setsampwidth(2)
        file.setframerate(RATE)
        file.writeframes(b"".join(struct.pack("<h", int(v / top * peak * 32767)) for v in samples))


rng = random.Random(1)
for count in range(1, 6):
    write(f"kill{count}.wav", kill(count, rng), 0.62 + count * 0.07)
write("menu.wav", menu(), 0.85)
write("hit.wav", hit(), 0.9)
write("hurt.wav", hurt(), 29700 / 32767, fade=0)
