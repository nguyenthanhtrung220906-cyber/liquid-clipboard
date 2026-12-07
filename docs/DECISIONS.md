# Decisions

- Stage 00 uses a minimal Tauri v2 shell, with no clipboard access or writes to app-data. Dependency pins are declared and remain subject to lockfile resolution and build validation.
- Use the native title bar for the Stage 00 launch check. Glass, drag and resize feasibility belong to Stage 01.
- Package registry access and installation of system prerequisites must be provided through the normal approved environment. No execution or network policy was changed.

- Keep Rust dependency resolution pinned in Cargo.lock. Vite ignores src-tauri because the native CLI owns its watch lifecycle and linked executables can be temporarily locked.

- Stage 01 prefers native Windows acrylic, falls back to native blur on an acrylic error, and exposes a solid option. The application uses Windows MOD_NOREPEAT via global-hotkey and ignores sampled release events. This fixed dropped rapid presses found during native testing.
- Window placement stores logical size and work-area-relative offsets keyed by monitor name. Restore clamps absolute bounds to the selected monitor work area. The debug probe uses a separate window-test.json preferences file in the application configuration directory.

- Stage 03 uses user-scoped Windows DPAPI for the whole serialized item and per-store random BLAKE3 key. SQLite retains timestamps, pin bits and keyed fingerprints outside the encrypted record. No plaintext index or logs. The 256 MiB ciphertext budget leaves space below a 272 MiB SQLite main-file page cap. WAL checkpoints run automatically; the WAL can transiently grow during large writes. Logical deletion and DPAPI do not protect against another process able to act as the same Windows user.
- Capture copies supported formats while the clipboard is open on a worker. OS exclusion formats and excluded-source checks precede clipboard payload reads. Size and secret heuristics precede all persistent item writes. Unavailable or unknown source metadata does not disable the other checks.

- Optional paste automation is deferred. The clipboard manager copies on an explicit action and does not send keystrokes to another app.

- Start with Windows uses the supported Shell COM link in the current user Startup folder so the app does not edit the registry. Startup is opt-in, and launch uses --autostart. Tests use a temporary Startup folder.
- Stage 05 security review: production IPC is limited to typed app commands and main-window events; CSP allows only packaged content, local IPC, and local image data URLs. Clipboard data stays local. No raw HTML rendering, external paste automation, plaintext history, remote preview, telemetry or cloud synchronization. Source can be unknown, secret detection is heuristic, Windows clipboard is OS-shared, and deletion is logical.
- Stage 07 used the current user's standard per-user NSIS install and silent uninstall with a synthetic profile. Existing app-data folders were set aside by same-volume rename, restored and checked against preflight hashes. The uninstaller's default history retention was verified against synthetic SQLite bytes.
