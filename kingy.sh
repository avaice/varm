#!/bin/bash
set -eu
cd "$(dirname "$0")"
arch=${1:-x86_64}
maps=(harbor ruins station_v3 christmas atrium yukibi)
case "$arch" in
    x86) target=i586-unknown-linux-musl ;;
    x86_64) target=x86_64-unknown-linux-musl
        maps+=(hospital_b1 hospital_low hospital_mid hospital_high hospital_opd) ;;
    *) echo "usage: ./kingy.sh [x86|x86_64]" >&2; exit 1 ;;
esac
./dev.sh bake "${maps[@]}"
./dev.sh opening
./dev.sh song
(cd platforms/kingy && cargo build --release --target "$target" -p bomb)
objcopy="$(rustc --print sysroot)/lib/rustlib/$(rustc -vV | sed -n 's/host: //p')/bin/rust-objcopy"
out="build/kingy/$arch"
mkdir -p "$out"
stage=$(mktemp -d "$out/.package.XXXXXXXX")
mkdir "$stage/bomb"
"$objcopy" -O binary "platforms/kingy/target/$target/release/bomb" "$stage/bomb.bin"
for name in "${maps[@]}"; do
    cp "build/fps/$name.bin" "$stage/bomb/$name.map"
    cp "build/fps/$name.wire" "$stage/bomb/"
done
cp build/fps/{models.bin,opening.bin,loading.pcm,loading-christmas.pcm} "$stage/bomb/"
if [ -d "$out/package" ]; then mv "$out/package" "$stage/previous"; fi
mv "$stage" "$out/package"
if [ -d "$out/package/previous" ]; then rm -rf "$out/package/previous"; fi
