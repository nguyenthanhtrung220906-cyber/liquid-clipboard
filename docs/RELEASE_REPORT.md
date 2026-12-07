# Liquid Clipboard 0.1.0 Windows release report

Stage 07 passed. The Windows x64 release build, per-user NSIS installer and installed application were verified on Windows build 26100.

## Local artifacts

| Artifact | Path | SHA-256 |
| --- | --- | --- |
| Per-user NSIS setup, unsigned | `src-tauri/target/release/bundle/nsis/Liquid Clipboard_0.1.0_x64-setup.exe` | `F466409647F02A3D18D9CA8B8741FFCB7C04F982ACBE57A39A8707BC993EB46C` |
| Standalone x64 application | `src-tauri/target/release/liquid-clipboard.exe` | `D62ABE46AD86E5C3749FA0C378C45C5A0E9AEC3E43DDBAB404595D2BA07C28C4` |

Installer size: 3,055,035 bytes. Windows reported the installer as `NotSigned`; SmartScreen may show an unknown publisher. Bundling used the original multi-resolution clipboard icon. Tauri emitted an updater bundle-type patch warning. This release has no updater.

Both SHA-256 values were reverified against the existing files on 2026-12-07.

## Checks performed

- Final frontend lint, TypeScript, unit and build passed. Edge Playwright passed all 14 tests.
- Final locked Rust formatting, Clippy and eight unit tests passed. Separate native regression runs covered synthetic clipboard roundtrips, real two-app capture and copy, settings, tray handler and locked-session behavior.
- The NSIS archive listed only the application, uninstaller and installer support files. The production Vite output contained its entry point and bundled JS/CSS. The extracted application matched the standalone executable SHA-256 and the PE machine field was `0x8664`.
- Windows UI Automation verified the extracted release loaded packaged assets, showed first-run consent with capture disabled, and hid/reopened the same native window using Alt+V. Existing window placement was preserved and the empty smoke database was removed.
- Stage 06 release benchmarks measured search p95 60.2 ms and warm Alt+V visibility p95 16.03 ms. Measured aggregate WebView2 working set exceeded the 150 MiB target. See [performance data](PERFORMANCE.md).

## Installed acceptance on 2026-12-07

- The real NSIS setup exited 0, registered version 0.1.0 for the current user, installed the matching x64 payload and created Start menu and desktop shortcuts. The Start shortcut launched the installed application. Native checks verified first-launch consent, Alt+V hide/show on the same window, and capture and exact copy of synthetic text.
- A native tray menu probe verified two clean exits with code 0. Synthetic history remained readable after restart. Silent uninstall exited 0, removed the installed executable, registration and both installer shortcuts, and left the synthetic SQLite file byte-for-byte intact.
- Existing data was isolated by same-volume rename and restored after the test. The original history and settings file hashes and Startup shortcut hash matched preflight. Only the isolated synthetic app-data folders were removed. The application source and release binaries were unchanged during installed acceptance.
- Evidence: `artifacts/stage07-installed-smoke.log` records the first-launch and clipboard passes before a tray UI Automation lookup failed. `artifacts/stage07-installed-final.log` records the successful native menu probe, restart, uninstall and restoration.

## Scope

Windows acrylic and blur use native composition and include a solid fallback. Additional DPI/monitor combinations and exclusive fullscreen were not tested. Automatic paste is deferred. User-scoped DPAPI is limited to the local Windows user, and clearing history is logical deletion. See the [run, privacy and uninstall instructions](../README.md).
