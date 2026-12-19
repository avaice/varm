#!/bin/bash
# VARM の中でキャラを撮る。cast/*.kpc が変わっていれば、先に models.bin を作り直す
#   crates/tools/cast/look.sh <人物 0〜4> <出力フォルダ>
#   人物は cast.rs の Character の順（Nana Ruri Yuki Shiori Mia）
# 撮るもの: 4 方向（1.3 m）、表情 6 つ（0.7 m）、段階ごと（1.6 / 2.4 / 5 m）
set -e
cd "$(dirname "$0")/../../.."
who=$1
out=$2
[ -n "$who" ] && [ -n "$out" ] || { echo "look.sh <人物 0〜4> <出力フォルダ>" >&2; exit 1; }
mkdir -p "$out"
./dev.sh art >/dev/null
run=crates/tools/target/release/run
for yaw in 40 90 180 -90; do $run warehouse look "$out/turn_$yaw.png" 1.3 0 $yaw 0 "$who"; done
for face in 0 1 2 3 4 5; do $run warehouse look "$out/face_$face.png" 0.7 0 0 $face "$who"; done
for dist in 1.6 2.4 5; do $run warehouse look "$out/far_$dist.png" $dist 0 30 0 "$who"; done
ls "$out"
