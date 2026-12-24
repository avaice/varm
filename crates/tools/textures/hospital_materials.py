#!/usr/bin/env python3
# HOSPITAL の部屋ごとの模様の設定（textures/hospital_*.materials.json）を materials.json に書き足す。リポジトリ直下で実行する
#   python3 crates/tools/textures/hospital_materials.py
# 断片の名前は materials.json の 1 行 1 つの書き方のまま並べ、同じ名前があれば、断片にある項目だけを置き換える
import glob
import json
import os

HERE = os.path.dirname(os.path.abspath(__file__))
path = os.path.join(HERE, "materials.json")
lines = open(path).read().rstrip().split("\n")
assert lines[-1] == "}"
body = [l for l in lines[1:-1] if l.strip()]
names = {json.loads("{" + l.rstrip(",") + "}").popitem()[0]: i for i, l in enumerate(body)}
for frag in sorted(glob.glob(os.path.join(HERE, "hospital_*.materials.json"))):
    for name, value in json.load(open(frag)).items():
        if name in names:  # 手で足した項目（光る強さなど）は残す
            value = json.loads("{" + body[names[name]].rstrip(",") + "}")[name] | value
        line = f'  "{name}": {json.dumps(value, separators=(",", ":"))}'
        if name in names:
            body[names[name]] = line
        else:
            names[name] = len(body)
            body.append(line)
text = "{\n" + ",\n".join(l.rstrip(",") for l in body) + "\n}\n"
json.loads(text)
open(path, "w").write(text)
