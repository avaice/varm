# VARM

ゲーム本体は [crates/varm](crates/varm)、PC 版と素材の生成ツールは [crates/tools](crates/tools)、iOS・Web・Kingy 版は [platforms](platforms) にあります。

## ビルドと起動

リポジトリのルートで実行。

### macOS（wgpu）

Rust、Xcode Command Line Tools、Python 3 が必要。

```bash
./dev.sh
```

### Windows（wgpu）

Rust と Visual Studio の C++ ビルドツールが必要。
初回は Mac で `./dev.sh` を起動し、生成された `build/fps/` を Windows の同じ場所にコピーする。

```powershell
cargo run --manifest-path crates/tools/Cargo.toml --profile fast --bin run -- warehouse
```

### iOS

```bash
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
./dev.sh ios
```

### Web（macOS でビルド）

```bash
rustup target add wasm32-unknown-unknown
./dev.sh web
```

### Kingy OS（CPU 描画）

```bash
rustup target add x86_64-unknown-linux-musl i586-unknown-linux-musl
rustup component add llvm-tools
./kingy.sh          # 64bit
./kingy.sh x86      # 32bit
```

Kingy 側で `VARM_DIR=../varm ./dev.sh` を実行する。32bit は `--arch x86` を付ける。

## テスト（macOS）

```bash
cargo test --manifest-path crates/varm/Cargo.toml
python3 crates/compression/tools/testdata.py
cargo test --release --manifest-path crates/compression/Cargo.toml
./dev.sh bake warehouse
cargo test --manifest-path crates/tools/Cargo.toml
```
