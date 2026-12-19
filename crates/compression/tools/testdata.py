# 圧縮・展開テスト用のデータをローカルで作る
from pathlib import Path
import binascii, os, random, struct, subprocess, zlib

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "target/testdata"


def write(path, data):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as f:
        f.write(data)


rnd = random.Random(42)
maps = b"".join(p.read_bytes() for p in sorted((ROOT.parent / "tools/maps").glob("*.json")))
sources = {
    "empty": b"",
    "maps": maps[: 3 << 20],
    "ja": ("駿府駅の地下通路" * 1000).encode(),
    "one": b"a",
    "short": b"hello, hello, hello, hello!\n",
    "zeros": bytes(1 << 20),
    "random": rnd.randbytes(100_000),
    # 遠い一致（32KB ちょうど手前）と短い繰り返しを混ぜる
    "mixed": b"".join(
        rnd.choice([maps[i * 997 % 100_000 :][: rnd.randrange(1, 400)], rnd.randbytes(rnd.randrange(1, 64)), b"ab" * rnd.randrange(1, 200)])
        for i in range(4000)
    ),
}


def deflate(data, level, wbits, strategy=zlib.Z_DEFAULT_STRATEGY, flush_every=0):
    c = zlib.compressobj(level, zlib.DEFLATED, wbits, 9, strategy)
    out = b""
    if flush_every:
        for i in range(0, len(data), flush_every):
            out += c.compress(data[i : i + flush_every]) + c.flush(zlib.Z_SYNC_FLUSH if i // flush_every % 2 else zlib.Z_FULL_FLUSH)
    else:
        out += c.compress(data)
    return out + c.flush()


for name, data in sources.items():
    d = f"{OUT}/inflate"
    write(f"{d}/{name}.bin", data)
    for level in (0, 1, 6, 9):
        write(f"{d}/{name}.l{level}.gz", deflate(data, level, 31))
        write(f"{d}/{name}.l{level}.zz", deflate(data, level, 15))
        write(f"{d}/{name}.l{level}.df", deflate(data, level, -15))
    write(f"{d}/{name}.fixed.gz", deflate(data, 6, 31, zlib.Z_FIXED))
    write(f"{d}/{name}.huffman.zz", deflate(data, 6, 15, zlib.Z_HUFFMAN_ONLY))
    write(f"{d}/{name}.rle.df", deflate(data, 6, -15, zlib.Z_RLE))
    write(f"{d}/{name}.w9.zz", deflate(data, 9, 9))
    write(f"{d}/{name}.flush.gz", deflate(data, 6, 31, flush_every=4096))
    # 付加情報をすべて持つ gzip ヘッダ（FEXTRA, FNAME, FCOMMENT, FHCRC）
    head = b"\x1f\x8b\x08\x1e\0\0\0\0\0\x03" + struct.pack("<H", 5) + b"extra" + b"name\0" + b"comment\0"
    head += struct.pack("<H", binascii.crc32(head) & 0xFFFF)
    tail = struct.pack("<II", binascii.crc32(data), len(data) & 0xFFFFFFFF)
    write(f"{d}/{name}.header.gz", head + deflate(data, 6, -15) + tail)
    # Mac の gzip コマンド
    for level in (1, 9):
        write(f"{d}/{name}.cli{level}.gz", subprocess.run(["gzip", f"-{level}", "-c"], input=data, capture_output=True, check=True).stdout)
