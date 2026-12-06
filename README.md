# Liquid Clipboard

Windows x64 clipboard manager in development. See [project status](docs/CHECKPOINT.md).

## Development

Install Node.js, Rust via rustup with the Windows MSVC toolchain, and Visual Studio Build Tools with Desktop development with C++ and a Windows SDK. Tauri also requires the WebView2 Runtime. See [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

Run from the project root in PowerShell:

```powershell
npm.cmd install
npm.cmd run lint
npm.cmd run typecheck
npm.cmd test
npm.cmd run build
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo check --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
npm.cmd run tauri -- dev
```

The Stage 00 shell displays only the product heading and does not access the system clipboard.
