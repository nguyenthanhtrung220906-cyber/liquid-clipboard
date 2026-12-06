# Manual tests

## Stage 00 — Dependency resolution and native launch

Rust, MSVC, Windows SDK, WebView2 and npm deps have been detected. No reinstall is needed. Open a fresh Windows PowerShell from the Start menu as your normal user. Use an environment with normal access to crates.io and permission to launch Vite child processes. From PowerShell run:

```powershell
# Run from the project root.
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    $env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
}
cargo fetch --manifest-path src-tauri/Cargo.toml
cargo check --locked --manifest-path src-tauri/Cargo.toml
cargo clippy --locked --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --locked --manifest-path src-tauri/Cargo.toml
npm.cmd run build
npm.cmd run tauri -- dev
```

If any command fails, stop and record the command and error. After a successful launch, confirm the native window shows the **Liquid Clipboard** heading, then close it using the Windows close button and confirm the dev command exits. This shell does not access the clipboard. Record the launch and exit result.

Stage 00 passed through Windows UI Automation. No user action is pending for this stage.
