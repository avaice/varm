#!/bin/bash
# Xcode のビルドから呼ばれる。Rust の部分をビルドし、素材をアプリに入れる
set -e
cd "$(dirname "$0")"
export PATH="$HOME/.cargo/bin:$PATH"
# Xcode が iOS 用に決めた値は、Mac で動かすビルドスクリプトを壊す
unset SDKROOT LIBRARY_PATH

target=aarch64-apple-ios
[ "$PLATFORM_NAME" = iphonesimulator ] && target=aarch64-apple-ios-sim
cargo build --release --target "$target"
# 変わったときだけ置き換えて、Xcode にリンクし直させる
cmp -s "target/$target/release/libvarm_ios.a" "$BUILT_PRODUCTS_DIR/libvarm_ios.a" || cp "target/$target/release/libvarm_ios.a" "$BUILT_PRODUCTS_DIR/"

build=../../build/fps
for file in {gun,sniper,pistol,turntable,scratch}-fine.bin models.bin font.ttf opening.bin loading.wav loading-christmas.wav ruins.bin; do
    if [ ! -f "$build/$file" ]; then
        echo "error: build/fps/$file がありません。./dev.sh ios を実行してください" >&2
        exit 1
    fi
done

out="$TARGET_BUILD_DIR/$UNLOCALIZED_RESOURCES_FOLDER_PATH/fps"
mkdir -p "$out/maps"
rsync -a "$build"/{gun,sniper,pistol,turntable,scratch}-fine.bin "$build"/{models.bin,font.ttf,opening.bin,loading.wav,loading-christmas.wav} ../../crates/tools/textures/materials.json "$out/"
# カスタム専用のマップ（app.rs の CUSTOM_MAPS と病院）は入れない。dev.sh の ios も同じ
rm -f "$out"/maps/*
for json in ../../crates/tools/maps/*.json; do
    name="$(basename "$json" .json)"
    case "$name" in warehouse|hospital_*) continue ;; esac
    if [ ! -f "$build/$name.bin" ]; then
        echo "error: build/fps/$name.bin がありません。./dev.sh ios を実行してください" >&2
        exit 1
    fi
    rsync -a "$build/$name.bin" "$json" "$out/maps/"
done
exit 0
