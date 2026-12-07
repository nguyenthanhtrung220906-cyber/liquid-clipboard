# Stage 06 — PASS

- Stage 05 committed as e02ed8e.
- Bounded in-memory search indexing and a shorter debounce reduced native debug p95 search from 843.7 to 111.2 ms. Release p95 search was 60.2 ms and Alt+V HWND visibility 16.03 ms.
- Four 60-second debug idle samples, four short release samples, and an empty release memory probe are documented in docs/PERFORMANCE.md. Aggregate WebView2 working set exceeds the 150 MiB target even with an empty release. No persistent busy wait or severe UI stall was observed.
- Passed frontend checks and 14 Edge tests, Rust Clippy and eight unit tests, and native two-app workflows, privacy/settings, and marker-guarded clipboard roundtrips. Test-generated clipboard and isolated stores were cleaned.
- Next: build and verify the Windows x64 installer.

# Stage 07 — PASS

- Built the Windows x64 release and per-user NSIS installer with the original multi-resolution ICO. Reverified both SHA-256 values against docs/RELEASE_REPORT.md on 2026-12-07. No rebuild was needed.
- Final frontend checks and 14 Edge tests, Rust format/Clippy and eight unit tests, package inspection and native smoke of the extracted executable are recorded in docs/RELEASE_REPORT.md and artifacts/stage07-*.log.
- Installed smoke passed on Windows x64 build 26100 using the authorized current user and a separate synthetic app-data profile. Verified launch from Start, consent, Alt+V, clipboard roundtrip, restart persistence, tray Exit and uninstall retaining history.
- Evidence is in artifacts/stage07-installed-smoke.log and artifacts/stage07-installed-final.log. The original app-data folders were restored, the history/configuration/Startup shortcut hashes matched, and the isolated synthetic app-data folders were removed.
- Release deliverable: `src-tauri\target\release\bundle\nsis\Liquid Clipboard_0.1.0_x64-setup.exe`. See docs/RELEASE_REPORT.md for SHA-256 and remaining limitations. All gates passed. Work ends at v0.1.0.
