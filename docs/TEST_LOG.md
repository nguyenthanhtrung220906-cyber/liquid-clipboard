# Test log

| Date | Stage | Check | Outcome | Evidence / notes |
| --- | --- | --- | --- | --- |
| 2026-12-06 | 00 | Root and kit inventory, two WebP images inspected | PASS | Root and supplied files confirmed. Reference SHA-256 values in artifacts/stage00-checks.log. |
| 2026-12-06 | 00 | Windows x64, Node, npm, Git and WebView2 inventory | PASS | artifacts/stage00-preflight.log and CHECKPOINT.md. |
| 2026-12-06 | 00 | Rust, Cargo, MSVC C++ and SDK availability | FAIL | Commands absent, vswhere returned no match, no SDK include directory. |
| 2026-12-06 | 00 | npm.cmd install --no-audit --no-fund --fetch-retries=0 | FAIL | Exit 1, ENOTCACHED. artifacts/stage00-checks.log. |
| 2026-12-06 | 00 | npm.cmd run lint / typecheck / test / build | FAIL | All exit 1. Missing dependencies. Initial test also hit spawn EPERM. In-process retry reached ERR_MODULE_NOT_FOUND for Vite. artifacts/stage00-checks.log. |
| 2026-12-06 | 00 | node --check and scaffold JSON parsing | PASS | Syntax and JSON parsing only. artifacts/stage00-checks.log. |
| 2026-12-06 | 00 | Rust fmt/check/clippy/test | NOT_RUN | Cargo unavailable. |
| 2026-12-06 | 00 | npm.cmd run tauri -- dev and native launch/exit | FAIL | Command exit 1, Tauri CLI missing. GUI check NOT_RUN. artifacts/stage00-checks.log. |
| 2026-12-06 | 00 | Resume toolchain inventory | PASS | Rust/Cargo x64 MSVC, MSVC 14.44, SDK 10.0.26100.0 and WebView2 verified. artifacts/stage00-resume.log. |
| 2026-12-06 | 00 | winget --version | FAIL | Alias present, signed exit -1978335231. Not needed for current prerequisites. |
| 2026-12-06 | 00 | npm install / npm ls / lint / typecheck / unit test | PASS | Exit 0. Unit test passed after replacing Vite startup with direct TSX transformation. artifacts/stage00-frontend-resume.log. |
| 2026-12-06 | 00 | npm run build / npm run tauri -- dev | FAIL | Exit 1. Both hit esbuild spawn EPERM. Tauri CLI version parse error did not recur after manifest fix. Native window NOT_RUN. artifacts/stage00-frontend-resume.log. |
| 2026-12-06 | 00 | cargo fmt --check | PASS | Exit 0. artifacts/stage00-rust-resume.log. |
| 2026-12-06 | 00 | cargo fetch/check/clippy/test | FAIL | Exit 101 before compilation, missing tauri in offline registry. Escalation rejected by approval policy. artifacts/stage00-rust-resume.log. |
| 2026-12-06 | 00 | npm.cmd run build | PASS | Tool output | Windows, approved execution | Vite built 27 modules; restricted run reproduced spawn EPERM. |
| 2026-12-06 | 00 | cargo fetch | PASS | Exit 0; artifacts/stage00-cargo-fetch.log. |
| 2026-12-06 | 00 | Locked Cargo check and clippy | PASS | Exit 0; artifacts/stage00-rust-check.log and artifacts/stage00-rust-clippy.log; Windows MSVC. |
| 2026-12-06 | 00 | Locked Cargo test | PASS | Exit 0; zero tests in skeleton; artifacts/stage00-rust-test.log; Windows MSVC. |
| 2026-12-06 | 00 | First approved native development launch | FAIL | Vite watcher hit EBUSY on the executable being linked under src-tauri/target. artifacts/stage00-dev-stderr.log (preserved as stage00-dev-first-stderr.log). |
| 2026-12-06 | 00 | Native dev launch and exit | PASS | Windows UI Automation confirmed the native title and WebView text. WM_CLOSE, app exit 0, Tauri dev exit 0. artifacts/stage00-native-smoke.log. |
| 2026-12-06 | 00 | npm.cmd run lint and build after Vite watcher fix | PASS | Exit 0, approved Windows execution. |
| 2026-12-06 | 01 | Frontend lint, unit, production build; locked Rust fmt, clippy, test | PASS | Windows MSVC; one frontend and one Rust test passed after integration fixes. |
| 2026-12-06 | 01 | Initial native probe | FAIL | Native UI, material controls, topmost, and minimized restore passed. Next Alt+V cycle failed. artifacts/stage01-native-probe.log (preserved as stage01-native-probe-before-hotkey-fix.log). |
| 2026-12-06 | 01 | Native Alt+V and window lifecycle probe | PASS | Windows HWND observations confirmed 20 cycles, held key, unfocused hide/show, minimized restore, Topmost ON/OFF, WM_CLOSE hide and second instance reopen. artifacts/stage01-native-probe-lifecycle.log. |
| 2026-12-06 | 01 | Native Stage 01 probe (final) | PASS | Windows 24H2 build 26100; artifacts/stage01-native-probe.log. Verified tray-independent lifecycle, conflict, saved bounds, reset, drag and eight resize points. |
| 2026-12-06 | 01 | Optical glass, live resize at extremes, tray menu; additional DPI/monitor combinations | NOT_RUN | WAITING_FOR_UAT for target desktop; hardware extensions unverified. Isolated test app and synthetic backdrop launched; artifacts/stage01-uat-status.log. |
| 2026-12-06 | 01 | Manual Windows UAT: glass, resize and tray | PASS | User directly confirmed all three passed with no additional notes. |
| 2026-12-06 | 02 | Frontend lint, unit, typecheck/build, Edge Playwright 13 tests | PASS | Windows; artifacts/stage02-frontend.log, stage02-playwright.log and screenshot grid. |
| 2026-12-06 | 02 | Locked Rust fmt/clippy/test/build and native WebView2 responsive checks | PASS | Windows build 26100; artifacts/stage02-native.log and stage02-native-*.png; distinct synthetic light/dark pixel samples, no desktop screenshots. |
| 2026-12-06 | 03 | Frontend and Rust regression | PASS | npm lint/unit/build; 13 Edge tests; locked Rust clippy/test/build; six Rust unit tests. artifacts/stage03-rust-test.log and stage03-playwright.log. |
| 2026-12-06 | 03 | Native initial consent | PASS | Windows UI Automation and isolated profile; capture never enabled. artifacts/stage03-consent-smoke.log. |
| 2026-12-06 | 03 | Native clipboard integration on isolated station | FAIL | Win32 station creation rejected with 183 then 5; clipboard untouched. artifacts/stage03-station-name-conflict.log and stage03-isolated-clipboard.log. |
| 2026-12-06 | 03 | Marker-guarded interactive clipboard integration | NOT_RUN | Explicit user authorization pending because current clipboard contents would be replaced. |
| 2026-12-06 | 03 | Authorized Windows clipboard integration | PASS | Synthetic fixtures, temporary SQLite, marker-guarded reads and cleanup. artifacts/stage03-interactive-clipboard.log. |
| 2026-12-06 | 04 | Native roundtrip and two-app workflow | PASS | Unicode/DIB/HDROP roundtrips, separate Windows Forms read of the full marked text, query/preview/category/pin/delete, no duplicate. artifacts/stage04-native-workflow.log. |
| 2026-12-06 | 04 | Frontend and Rust regression | PASS | Lint, typecheck, unit, build, Edge 13, Rust Clippy/unit and encrypted pagination. |
| 2026-12-06 | 05 | Native settings, lock notification, tray handler, startup | PASS | Windows debug synthetic profile; artifacts/stage05-native.log. Real Startup untouched; direct shell-overflow automation unavailable. |
| 2026-12-06 | 05 | Frontend/Rust regression and npm production audit | PASS | 13 Edge and 8 Rust tests; npm production audit zero reported advisories; cargo-audit unavailable. |
| 2026-12-06 | 06 | Native debug and release benchmarks | PASS | Job completed; memory target missed and investigated. Search, warm HWND visibility, four debug 60-second samples, release spot checks in docs/PERFORMANCE.md. |
| 2026-12-06 | 06 | Full browser, Rust and native regressions | PASS | 14 Edge tests, eight Rust unit tests, clipboard roundtrip, settings and workflow logs in artifacts/stage06-regression-*.log. |
