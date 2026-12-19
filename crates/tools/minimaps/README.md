# ミニマップ

`<マップ>.json` に、上から見たマップを四角の組み合わせで書く。`./dev.sh` が焼いたマップの末尾に絵として付け、HUD が使う。ないマップは、BOT の歩く網の目から描く。

```json
{
  "views": [-1000, 2.5],
  "levels": [
    { "view": 0, "floor": [[-22.5, -20.5, 22.5, 18]], "cut": [[-10, 3, -6, 13]], "boxes": [[19.3, -2.2, 21.3, 1.5]] }
  ],
  "stairs": [{ "rect": [-18, 18, -14, 24], "up": "-z", "views": [0, 1] }]
}
```

| 項目 | 意味 |
|---|---|
| `views` | 絵ごとの、見せ始める足元の高さ。上下に重なる階は別の絵にする |
| `levels` | 階。`view` は絵の番号、`floor` は床、`cut` は床から抜く壁や柱、`boxes` は低い物 |
| `stairs` | 階段。`up` は上る向き、`views` は描く絵 |

四角は `[x0, z0, x1, z1]`（m）。サイトはマップの `sites` から描く。

```bash
crates/tools/target/release/minimap draft crates/tools/maps/<マップ>.json build/fps/<マップ>.bin > crates/tools/minimaps/<マップ>.json
crates/tools/target/release/minimap preview crates/tools/minimaps/<マップ>.json crates/tools/maps/<マップ>.json out.png
```

`draft` はマップの箱から下書きを起こす。回した箱と小さな物は入らない。
