# Stage 00 — PASS

- Existing toolchain and frontend dependency install were reused. Both visual reference images were inspected. Supplied project files were preserved.
- Approved execution allowed Vite IPC and crates.io access. Cargo fetch generated src-tauri/Cargo.lock. Locked Cargo check, clippy and the Rust test harness passed. The Rust skeleton has zero unit tests.
- Vite initially failed when it watched the executable being linked. vite.config.js now excludes src-tauri from frontend watching. Frontend lint and build passed after the change. Earlier frontend unit and type checks already passed.
- Windows UI Automation confirmed the actual Tauri window and the WebView heading, then posted WM_CLOSE. The app and Tauri dev command each exited 0. See artifacts/stage00-native-smoke.log.
- Next create a local Git checkpoint, then begin Stage 01 using prompts/01-native-window.md.
