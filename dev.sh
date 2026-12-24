#!/bin/bash
# VARM を Mac の窓で動かす
#   ./dev.sh [--draft] [マップ]                        タイトルを開く。マップは最初に選んでおくもの
#   ./dev.sh [--draft] --device <機種> [マップ] [play ...]   窓か play の画面を、iOS 版のその機種に合わせる（iphone・se・ipad・duo）
#   ./dev.sh [--draft] [マップ] shot|play|bench|sim|tdm ... 画面を PNG に書く、手順どおりに操作する、速さを計る、BOT だけで試合をする（bin/run.rs）
#   ./dev.sh [--draft] [マップ] gpu-bench [枚数] [PNG]   GPU で BOT 戦を計測し、最後の画面を保存する
#   ./dev.sh [--draft] <マップ> check                 マップを機械で調べる（bin/check.rs）
#   ./dev.sh [--draft] bake [マップ ...]              焼き直すだけ。なければ全部（./kingy.sh も使う）
#   ./dev.sh art                                      武器の絵、兵士の形、字だけを作る（./kingy.sh も使う）
#   ./dev.sh [--draft] web                            ブラウザで動かす。置くファイルは build/fps/web にできる
#   ./dev.sh ios                                      iPhone・iPad 版の素材を作り、Xcode のプロジェクトを開く（platforms/ios）
#   ./dev.sh song                                     読み込みの間に流す曲を build/fps に作る（./kingy.sh も使う）
#   ./dev.sh opening                                  タイトルで流すオープニングを build/fps/opening.bin に作る（./kingy.sh も使う）
# マップは crates/tools/maps/<マップ>.json（なければ warehouse）。--draft は光を粗く焼く。変わっていれば焼き直す
set -e

cd "$(dirname "$0")"

samples=48
draft=
if [ "$1" = "--draft" ]; then
    samples=12
    draft=-draft
    shift
fi
device=
if [ "$1" = "--device" ]; then
    device="-device $2"
    shift 2
fi
bake=
if [ "$1" = "bake" ]; then
    bake=1
    shift
fi

# 必要になった道具だけ、起動中に一度ずつビルドする
built=
build_bin() {
    local bin="$1" profile="${2:-release}" log
    case " $built " in
        *" $profile/$bin "*) return 0 ;;
    esac
    local features=--no-default-features
    [ "$bin" = run ] && features=
    if ! log="$(cd crates/tools && cargo build --profile "$profile" --bin "$bin" $features 2>&1)"; then
        echo "$log" >&2
        exit 1
    fi
    built="$built $profile/$bin"
}

# $1 のマップを焼く元のうち、$2 より新しいもの。模様は、マップが使うものだけを見る
changed() {
    find "$1" crates/tools/textures/materials.json crates/tools/src crates/varm/src/{scene,light,baked,squash,dome,air,sight,nav,player}.rs -type f -newer "$2" ! -name run.rs ! -name check.rs ! -name gun.rs ! -name models.rs ! -name minimap.rs ! -path '*/bin/models/*' ! -name threads.rs ! -name opening.rs ! -name font.rs ! -name song.rs ! -name 'speaker*.rs' ! -path '*/src/gpu/*' ! -path '*/src/arms/*' ! -name lods.rs ! -name sky.rs ! -name wire.rs
    find crates/tools/textures -maxdepth 1 \( -name '*.png' -o -name '*.jpg' \) -newer "$2" | while read -r image; do
        local name="$(basename "${image%.*}")"
        name="${name%.glow}"
        # 枝先の絵の名前は、マップではなく materials.json にある
        { [[ "$name" != *_twig ]] && ! grep -q "\"$name\"" "$1"; } || echo "$image"
    done
}

bake() {
    local source="crates/tools/maps/$1.json"
    out="build/fps/$1$draft.bin"
    if [ ! -f "$source" ]; then
        echo "error: $source がありません" >&2
        exit 1
    fi
    local fresh= minimap="crates/tools/minimaps/$1.json"
    if [ ! -f "$out" ] || [ -n "$(changed "$source" "$out")" ]; then
        build_bin bake
        crates/tools/target/release/bake "$source" "$out" --samples "$samples"
        fresh=1
    fi
    # 手書きのミニマップを絵にして、末尾に付ける
    if [ -f "$minimap" ] && { [ -n "$fresh" ] || [ -n "$(find "$minimap" crates/tools/src/bin/minimap.rs crates/varm/src/minimap.rs -newer "$out")" ]; }; then
        build_bin minimap
        crates/tools/target/release/minimap "$minimap" "$source" "$out"
    fi
    # 読み込み画面で回す線（Kingy 版が読む）
    local wire="build/fps/$1.wire"
    if [ ! -f "$wire" ] || [ -n "$(find "$source" crates/tools/textures/materials.json crates/tools/src/wire.rs crates/tools/src/map.rs -newer "$wire")" ]; then
        build_bin wire
        crates/tools/target/release/wire "$source" crates/tools/textures/materials.json "$wire"
    fi
}

# 手に持つ武器の絵、兵士の形、字（platforms/kingy に入れる）。武器の <名前>-fine.bin は縦横 2 倍の細かさで、GPU で描く版が使う
mkdir -p build/fps
stale() { [ ! -f "$1" ] || [ -n "$(find "${@:2}" -newer "$1")" ]; }
# 武器の絵は、作るのに 1 つで何分もかかるので、できあがりを crates/tools/arms に入れてある。元が変わったときだけ作り直して、そこも置き換える
arms=crates/tools/arms
sum="$(cat crates/tools/src/bin/gun.rs crates/tools/src/arms/*.rs crates/varm/src/sprite.rs | cksum)"
for weapon in rifle sniper pistol turntable scratch; do
    held="$weapon"
    [ "$weapon" = rifle ] && held=gun
    if [ "$(cat "$arms/$held.sum" 2>/dev/null)" != "$sum" ]; then
        build_bin gun
        echo "武器の絵を作っています（$weapon）" >&2
        crates/tools/target/release/gun "$arms/$held.bin" --weapon "$weapon" --samples 200 --fine "$arms/$held-fine.bin" >&2
        echo "$sum" > "$arms/$held.sum"
    fi
    for name in "$held" "$held-fine"; do
        cmp -s "$arms/$name.bin" "build/fps/$name.bin" || cp "$arms/$name.bin" "build/fps/$name.bin"
    done
done
if stale build/fps/models.bin crates/tools/src/{bin/models.rs,bin/models,arms} crates/tools/cast/*.kpc crates/varm/src/{body,cast,model}.rs; then
    build_bin models
    crates/tools/target/release/models build/fps/models.bin >&2
fi
font=tools/fonts/NotoSansJP.ttf
if stale build/fps/font.ttf crates/tools/src/bin/font.rs crates/varm/src/{app,chat,hud,people,radio}.rs platforms/kingy/src/main.rs crates/tools/src/bin/{run,bake}.rs crates/tools/src/trace.rs "$font"; then
    build_bin font
    crates/tools/target/release/font "$font" build/fps/font.ttf crates/varm/src/{app,chat,hud,people,radio}.rs platforms/kingy/src/main.rs crates/tools/src/bin/{run,bake}.rs crates/tools/src/trace.rs dev.sh >&2
fi

if [ "${1:-}" = "art" ]; then
    exit 0
fi

if [ -n "$bake" ]; then
    if [ $# -eq 0 ]; then
        for source in crates/tools/maps/*.json; do
            bake "$(basename "$source" .json)"
        done
    else
        for name in "$@"; do
            bake "$name"
        done
    fi
    exit 0
fi

# 読み込みの間に流す曲
song() {
    local out source
    while IFS=: read -r out source; do
        if stale "build/fps/$out.wav" "crates/varm/music/$source.mp3"; then
            build_bin song
            crates/tools/target/release/song "crates/varm/music/$source.mp3" "build/fps/$out.wav"
        fi
        # Kingy 版は、頭の 60 秒だけを音だけの形で読む
        if stale "build/fps/$out.pcm" "build/fps/$out.wav"; then
            python3 -B - "build/fps/$out.wav" "build/fps/$out.pcm" <<'PY'
import struct, sys
data = open(sys.argv[1], "rb").read()
at = 12
while data[at:at + 4] != b"data":
    at += 8 + struct.unpack_from("<I", data, at + 4)[0]
open(sys.argv[2], "wb").write(data[at + 8:at + 8 + 60 * 48000 * 4])
PY
        fi
    done <<'END'
loading:afternoon_chocolate
loading-christmas:magical_snowy_evening
END
}

# タイトルで流すオープニング。台本と曲は crates/tools/opening にある
opening() {
    local file=build/fps/opening.bin
    if stale "$file" crates/tools/opening crates/tools/src/{bin/opening.rs,bin/models,arms} crates/varm/src/{opening,model}.rs; then
        python3 -B crates/tools/opening/timeline.py > build/fps/opening.txt
        build_bin opening
        crates/tools/target/release/opening "$file" build/fps/opening.txt crates/tools/opening/music.m4a >&2
    fi
}

if [ "${1:-}" = "song" ]; then
    song
    exit 0
fi

if [ "${1:-}" = "opening" ]; then
    opening
    exit 0
fi

if [ "${1:-}" = "ios" ]; then
    opening
    song
    # カスタム専用のマップ（app.rs の CUSTOM_MAPS と病院）は入れない。platforms/ios/build.sh も同じ
    for source in crates/tools/maps/*.json; do
        name="$(basename "$source" .json)"
        case "$name" in warehouse|hospital_*) continue ;; esac
        bake "$name"
    done
    open platforms/ios/VARM.xcodeproj
    exit 0
fi

if [ "${1:-}" = "web" ]; then
    (cd platforms/web && cargo build --release)
    web=build/fps/web
    maps="harbor ruins station_v3"
    mkdir -p "$web/maps"
    cp platforms/web/www/* "$web/"
    cp platforms/web/target/wasm32-unknown-unknown/release/varm_web.wasm "$web/fps.wasm"
    printf '%s\n' $maps > "$web/maps.txt"
    for name in $maps; do
        bake "$name"
        # 途中で止めても、壊れたファイルを残さない
        gzip -9c "$out" > "$web/maps/$name.tmp"
        mv "$web/maps/$name.tmp" "$web/maps/$name.pack"
    done
    echo "http://localhost:8930/"
    exec python3 -m http.server 8930 --bind 127.0.0.1 --directory "$web"
fi

map=warehouse
case "${1:-}" in
    ''|shot|play|bench|gpu-bench|sim|tdm) ;;
    *) map="$1"; shift ;;
esac
# 窓で開くときは、選んだマップを run が焼く
if [ $# -gt 0 ]; then
    bake "$map"
    if [ "$1" = check ]; then
        build_bin check
        exec crates/tools/target/release/check "$map" $draft
    fi
else
    opening
    song
    bake ruins
    build_bin run fast
    exec crates/tools/target/fast/run "$map" $draft $device
fi
build_bin run
exec crates/tools/target/release/run "$map" $draft $device "$@"
