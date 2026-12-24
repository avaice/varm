#!/bin/bash
set -eu
cd "$(dirname "$0")"
arch=${1:-x86_64}
maps=(harbor ruins station_v3 christmas atrium yukibi)
case "$arch" in
    x86) ;;
    x86_64)
        maps+=(hospital_b1 hospital_low hospital_mid hospital_high hospital_opd) ;;
    *) echo "usage: ./kingy.sh [x86|x86_64]" >&2; exit 1 ;;
esac
./dev.sh bake "${maps[@]}"
./dev.sh opening
./dev.sh song
# kingy-sdk は、Cargo.lock が固定した Kingy と同じコミットのものを使う
rev=$(sed -n 's|^source = "git+https://github.com/avaice/kingy?branch=main#\(.*\)"$|\1|p' platforms/kingy/Cargo.lock)
cargo install --quiet --git https://github.com/avaice/kingy --rev "$rev" --root build/kingy-sdk kingy-sdk
out="build/kingy/$arch"
mkdir -p "$out"
stage=$(mktemp -d "$out/.package.XXXXXXXX")
mkdir "$stage/varm"
(cd platforms/kingy && ../../build/kingy-sdk/bin/kingy-sdk build --arch "$arch" --out "../../$stage" >/dev/null)
for name in "${maps[@]}"; do
    cp "build/fps/$name.bin" "$stage/varm/$name.map"
    cp "build/fps/$name.wire" "$stage/varm/"
done
cp build/fps/{models.bin,opening.bin,loading.pcm,loading-christmas.pcm} "$stage/varm/"
if [ -d "$out/package" ]; then mv "$out/package" "$stage/previous"; fi
mv "$stage" "$out/package"
if [ -d "$out/package/previous" ]; then rm -rf "$out/package/previous"; fi
build/kingy-sdk/bin/kingy-sdk package "$out/package/bomb.bin" --name varm --data "$out/package/varm" --out "$out/varm.kpkg" >/dev/null
