# Kyanbasu (キャンバス)

Kyanbasu is a macOS design tool built with nsh 0.10, TSX and Rust. The scaffold
displays a placeholder supplied by Rust. The [architecture record](docs/architecture.md)
describes the shared editor commands for the UI and agents, and the native wgpu canvas.

## Verify

Run from the repository root with nsh 0.10.0 and Rust 1.100.1.

```sh
cargo test --workspace
cargo test --manifest-path ext/kyanbasu-native/Cargo.toml
nsh check
nsh test
```

## Run and package on macOS

```sh
apple-ship dev                                           # signed development session
apple-ship deploy --platform macos                       # build, sign and install locally
apple-ship ship --platform macos --channel developer-id  # package and notarize
```
