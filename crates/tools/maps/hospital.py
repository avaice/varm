#!/usr/bin/env python3
# HOSPITAL（旧 蒼野市立病院）のマップを作る。リポジトリ直下で実行する
#   python3 crates/tools/maps/hospital.py [b1 low mid high opd]         地図を書く（省くと全部）
#   python3 crates/tools/maps/hospital.py preview <地図> <階> [名前]  1 つの階だけを build/fps/<名前>.json に書く
#   python3 crates/tools/maps/hospital.py budget <地図>          部屋ごとの面の数
# 1 つの地図は 32767 面まで。病院は 5 つに分ける
#   b1:   病棟と中央診療棟の地下 1 階
#   low:  病棟の 1〜2 階と、中央廊下
#   mid:  病棟の 3〜4 階（小児科、産科）
#   high: 病棟の 5〜6 階と屋上
#   opd:  外来棟と中央診療棟、中央廊下、伝染病棟、敷地
# 座標は平面図（hospital_plan.py）と同じ。東が +x、北が +z、上が +y
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

from hospital_kit import lib, seams, shell, outside, layout as L  # noqa: E402
from hospital_kit import rooms  # noqa: E402,F401  部屋の作り方を登録する

MAPS = {
    "b1": {"floors": ["B1F"], "buildings": ["WARD", "CEN"],
           "spawn": ([39.0, -4.0, 8.0], 90), "seed": 4},
    "low": {"floors": ["1F", "2F"], "buildings": ["WARD", "LINK"],
            "spawn": ([35.0, 0.0, 8.0], 90), "seed": 1},
    "mid": {"floors": ["3F", "4F"], "buildings": ["WARD"],
            "spawn": ([39.0, 7.8, 8.0], 90), "seed": 2},
    "high": {"floors": ["5F", "6F", "RF"], "buildings": ["WARD"],
             "spawn": ([39.0, 15.0, 8.0], 90), "seed": 5},
    "opd": {"floors": ["1F", "2F"], "buildings": ["OPD", "CEN", "LINK", "ISO"],
            "spawn": ([39.0, 0.0, -47.0], 0), "seed": 3},
}
# 春の午後 4 時ごろ。西南西の低い日差し
SUN = {"direction": [-0.72, 0.4, -0.5], "color": [8.0, 6.4, 4.4]}
SKY = {"horizon": [1.35, 1.4, 1.45], "zenith": [0.55, 0.72, 1.1], "glow": [1.0, 0.7, 0.4]}


def core(name, only=None):
    # つなぎ目を足す前の、地図 1 つ分の立体と空間
    spec = MAPS[name]
    lib.reset(spec["seed"])
    shell.BUILT[name] = spec
    for floor in spec["floors"]:
        if only and floor != only:
            continue
        if floor == "RF":
            outside.roof(name)
            continue
        shell.Floor(name, floor, spec["buildings"]).build()
    outside.build(name, spec)
    return list(lib.solids), list(lib.areas)


def build(name, only=None):
    spec = MAPS[name]
    if not only:
        with open(os.path.join(HERE, "../textures/materials.json")) as f:
            fitted = {k for k, v in json.load(f).items() if not v.get("meters")}
        cores = {source: core(source) for source in {s for _, _, s, _ in seams.STUBS[name]}}
    core(name, only)
    if not only:
        seams.stitch(name, spec, cores, fitted)
    at, yaw = spec["spawn"]
    if only and only != "RF" and abs(L.LEVELS[only] - at[1]) > 1e-6:
        # 1 つの階だけのときは、その階の中廊下から始める
        at = [39.0, L.LEVELS[only], -24.0 if name == "opd" else 8.0]
    return {
        "sun": SUN, "sky": SKY, "wear": 0.7, "areas": lib.areas,
        "spawns": {"attack": [{"at": at, "yaw": yaw}], "defend": [{"at": at, "yaw": yaw}]},
        "links": [] if only else seams.links(name),
        "solids": lib.solids,
    }


def write(level, path):
    with open(path, "w") as f:
        json.dump(level, f, ensure_ascii=False, separators=(",", ":"))
    print(f"{os.path.relpath(path)}: {len(level['solids'])} 立体、見える面はおよそ {lib.visible()}（上限 32767）")


def budget(name):
    # 部屋ごとの、作り込みの面の数（骨組みを除く）
    shell.STATS.clear()
    level = build(name)
    rows = [(lib.visible(lib.solids[a:b]), floor, r, fn) for m, floor, r, fn, a, b in shell.STATS]
    for n, floor, r, fn in sorted(rows, key=lambda t: (t[1], t[2].building, t[2].z0, t[2].x0)):
        print(f"{n:6d}  {floor} {r.building} {r.number or ''} {r.name or r.special} x{r.x0:g}-{r.x1:g} z{r.z0:g}-{r.z1:g}  {fn}")
    total = lib.visible()
    print(f"作り込み {sum(t[0] for t in rows)}、骨組みと外 {total - sum(t[0] for t in rows)}、計 {total}（上限 32767）")


def main(args):
    if args[:1] == ["budget"]:
        budget(args[1])
        return
    if args[:1] == ["preview"]:
        name, floor = args[1], args[2]
        out = os.path.join(HERE, f"../../../build/fps/{args[3] if len(args) > 3 else 'hospital_preview'}.json")
        os.makedirs(os.path.dirname(out), exist_ok=True)
        write(build(name, floor), out)
        return
    for name in args or list(MAPS):
        write(build(name), os.path.join(HERE, f"hospital_{name}.json"))


if __name__ == "__main__":
    main(sys.argv[1:])
