# VARM

VARM: Verse And Reflain Missions



https://github.com/user-attachments/assets/c0259a85-9172-4cfd-b46c-65ecb3357867



## build & run

### macOS

Required: Rust, Xcode Command Line Tools, Python 3

```bash
./dev.sh
```

### Windows

Required: Rust, Visual Studio C++ Build Tools

```powershell
cargo run --manifest-path crates/tools/Cargo.toml --profile fast --bin run -- warehouse
```

### iOS

```bash
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
./dev.sh ios
```

### Kingy OS

```bash
rustup target add x86_64-unknown-linux-musl i586-unknown-linux-musl
rustup component add llvm-tools
./kingy.sh          # 64bit
./kingy.sh x86      # 32bit
```
32bit:`--arch x86`
Kingy 側で `VARM_DIR=../varm ./dev.sh` を実行してください
