# STATION Ver.3 — 駿府駅

静岡県の架空の駅。マップ名は `station_v3`。

![駿府駅の各階](../../../docs/station-layout-v3.svg)

## 起動と撮影

リポジトリのルートで実行する。初回は照明の計算に時間がかかる。通常品質は `--draft` を外す。

```sh
./dev.sh --draft station_v3
./dev.sh --draft station_v3 shot build/fps/central.png -3.2 0 5 145 2
./dev.sh --draft station_v3 shot build/fps/platform1.png -20 5 9 162 -4
./dev.sh --draft station_v3 shot build/fps/platform2.png 19 5 -11 14 0
```

## 階ごとの構成

座標はメートル単位。x の正が東、z の正が北、y は高さ。

| 階 | 床の y | 目印 |
|---|---:|---|
| B1F | −3.6 | 北口地下街。西・中央・東の階段は x が −16、0、16。中央階段の隣に固定式エスカレーターがある |
| 1F | 0 | 南北自由通路と店舗。改札は両ホームの北・中央・南。南口改札前に券売機が並ぶ |
| 2F | 5 | 1番ホーム（A）は西側、2番ホーム（B）は東側。両ホームとも北と南に階段がある |

ホーム間の移動は1階を経由する。駅員室や店舗、トイレ、エレベーター、列車は外観のみ。屋根の採光部は開口として表現している。

## 名称を差し替えるとき

[マップ定義](station_v3.json) の `material` と同名の PNG が [textures](../textures/) にある。Ver.2 と共用の画像を更新すると両方に反映される。Ver.3 専用にする場合は別名で [materials.json](../textures/materials.json) に登録し、対象の立体だけ材質名を変更する。

| 表示 | 材質 |
|---|---|
| 北口地下街、南口改札、KINGMALL | `sv3_north`、`sv3_south`、`sv3_mall` |
| 茶房 葵、竹取書房、麦三昧、花 かおる | `sv3_cafe`、`sv3_books`、`sv3_bread`、`sv3_flower` |
| ハッピーユーティル、総合案内 | `sv3_kiosk`、`sv3_info` |
| 駅名標、発車案内、運賃表 | `sv3_name`、`sv3_time`、`sv3_fare` |
| 1・2番のホーム上の表示 | `sv3_one`、`sv3_two` |
| 浜松方面・沼津方面の乗り場案内 | `sv3_west`、`sv3_east` |
| 1 ← 改札口 → 2 | `sv3_way` |
| 店舗入口、窓口、売店、花屋 | `st_shopdoor`、`st_counter`、`st_market`、`st_bouquet` |
| 駿河の旅・茶畑・駿河湾 | `sv3_fuji`、`sv3_tea`、`sv3_bay` |

発車時刻と運賃はゲーム用の架空設定。


## Ver.3 専用の案内板とポスター

[東京メトロのサインシステム改正事例](https://www.tokyometro.jp/corporate/newsletter/metroNews20150317_54.pdf)、
[駅構内の観光キャンペーン掲出写真](https://dentsu-ho.com/articles/7509)を参照。
既存の行先・番線・色を保ち、駅名、発車標、運賃表と観光ポスターの文字組みを分けた。
広告はこの駅用のオリジナルの絵で、実在の写真やロゴは使用していない。

店の看板（灯りの入ったアクリルの箱、木の板に彫った字、金属の切り文字）と観光ポスターは、
実物の作りに合わせて [../textures/kanban.py](../textures/kanban.py) で描く。`.glow.png` の白い所が、マップの中で光る。

通常のベイクは同梱の絵のみで動く。案内板を再生成する場合は Pillow と Noto CJK の
TTC（日本語が先頭のもの）を用意し、フォントのディレクトリを STATION_FONTS で指定して
`python3 crates/tools/textures/station_v3.py` を実行する。
