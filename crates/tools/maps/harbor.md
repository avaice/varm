# HARBOR — 潮見埠頭

架空の漁港。町側の通りから攻め、岸壁から守る。A は屋外のコンテナヤード、B は赤れんがの冷凍倉庫の中。

![平面図](../../../docs/harbor-layout.svg)

## 作り方

[harbor.json](harbor.json) と平面図は [harbor.py](harbor.py) が書く。`hb_` で始まる模様は、[harbor.swift](../textures/harbor.swift) が看板、字、小物を描き、[relief.py](../textures/relief.py) がれんが、コンテナ、町の建物の壁、海を、凹凸から描く。直すときはこれらを直して、下の順に作り直す。

```bash
python3 crates/tools/maps/harbor.py
```

```bash
swiftc -O crates/tools/textures/harbor.swift -o build/fps/harbor-textures && build/fps/harbor-textures crates/tools/textures
```

```bash
python3 crates/tools/textures/relief.py
```

## 道

東が +x、北が +z。左右はほぼ対称で、どちらの場所にも入口が 3 つある。

| 入口 | A（第一ヤード） | B（第三冷凍倉庫） |
|---|---|---|
| ロング | 西の道 → 前庭 → 門 | 東の道 → 前庭 → シャッター |
| 中央から | A ショート。階段を上がり、荷さばきの台（高さ 1.2 m）に出る | B ショート。屋内の廊下 |
| 岸壁から | 北の門 | 北のシャッター |

- 中央は互い違いに置いたコンテナで、通りから岸壁までの見通しを切っている
- 攻撃側は、路地（西）と魚市場（東）で、中央とロングを行き来できる
- A の台へは、場所の東の木箱（0.6 m → 1.2 m）から跳んでも上がれる
- B の北東に中 2 階（高さ 2.8 m）。東の壁沿いの階段で上がる

## 所要時間

歩く速さ 4.2 m/s で、BOT の道を測ったもの。

| 行き先 | 攻撃側 | 防御側 |
|---|---:|---:|
| A の中心 | 13.2 秒 | 7.7 秒 |
| B の中心 | 13.3 秒 | 7.4 秒 |
| A ロングの出口 | 8.8 秒 | 12.4 秒 |
| B ロングの出口 | 9.2 秒 | 11.3 秒 |
| A ショートの上 | 10.5 秒 | 5.7 秒 |
| B ショート | 10.1 秒 | 4.7 秒 |
| 中央の北（z = 6） | 8.2 秒 | 4.7 秒 |
| 中央のコンテナ | 5.3 秒 | 7.8 秒 |

A と B の間は、岸壁を通って 11.1 秒。

## 座標

| 場所 | x | z | 高さ |
|---|---:|---:|---:|
| 攻撃側 5 人 | −4.4 ～ 4.4 | −27.3 | 0 |
| 防御側 5 人 | −7.5 ～ 7.5 | 24.6 | 0 |
| A | −26 ～ −19.5 | 7 ～ 13.5 | 0 |
| B | 18 ～ 24.5 | 8 ～ 14.5 | 0 |
| 荷さばきの台 | −17 ～ −13 | 4 ～ 19 | 1.2 |
| 中 2 階 | 24.5 ～ 29 | 14.5 ～ 19 | 2.8 |

```sh
./dev.sh --draft harbor shot build/fps/harbor/asite.png -24 0 5 30 8
./dev.sh --draft harbor shot build/fps/harbor/bsite.png 24 0 5 -30 8
./dev.sh --draft harbor shot build/fps/harbor/mid.png 0 0 3 0 3
```

## 表記の資料

- 扉の番号と重量は鋼板に載せ、錠棒に文字が重ならないようにした。[BICの表記例](https://www.bic-code.org/marking-of-containers/)と[桁の検証方法](https://www.bic-code.org/check-digit-calculator/)を参考に、架空の番号の検査桁も合わせた。
- 冷蔵倉庫の社章と和文だけに切り文字の小口と影を加えた。[冷蔵会社の外観例](https://sizcari.jp/portal/company/574/main)を参照。元の書体と英字は残している。
- 魚市場の屋号、側面の船社ロゴ、A/Bの案内板は元のまま。実写は観察にのみ使用。
