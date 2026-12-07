# Manual tests

## Stage 00 � Dependency resolution and native launch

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

## Stage 01 — PASS (completed checklist)

The native test window and synthetic three-column backdrop (light, dark, busy) are already open. If the Clipboard window is hidden, press Alt+V. Use no real clipboard data.

1. Drag Liquid Clipboard across the three columns. In glass mode, the real colors and pattern behind the window should be visible and blurred, with readable window controls. Open **Settings**, select **Use solid background**, and confirm the backdrop no longer shows through. Restore glass mode.
2. Resize the window down to its minimum and up toward the monitor work area. Confirm controls stay usable and note any visible flicker or lag. Automated testing already verified that all eight resize points work.
3. Right-click the Liquid Clipboard tray icon (look under hidden icons if needed). Choose **Open / Hide** twice to hide and show the same window, then choose **Exit**. Confirm the window and tray icon disappear. The synthetic backdrop closes automatically after the application exits.

Report the three results and any specific failures. Close the synthetic backdrop via its own Windows close button only if you need to end the test early.

Stage 01 completed. The user directly confirmed glass, resize smoothness and system tray PASS.

## Stage 02 — PASS

Browser and native fixture checks completed. The normal application starts with empty history. No user action is pending.

## Stage 03 — PASS (completed checklist)

The isolated Windows clipboard test stopped before clipboard access due to window-station permission. No user terminal commands are required. Only after the user explicitly approves replacing current clipboard contents, the agent can run the marker-guarded synthetic test. Existing clipboard contents will not be read or restored. The test leaves synthetic text in the clipboard, uses a temporary SQLite database, and exercises Unicode, image and file drop, exclusion markers, secrets, pause, restart, contention and rapid clipboard changes.

The user authorized synthetic clipboard replacement for stages 03–07. Stage 03 passed. The fixture now clears its own clipboard payload only while its marker remains present.

## Stage 07 — Installed Windows x64 smoke

Completed on 2026-12-07 with the user's permission on the current account using isolated synthetic app-data folders. The steps below are available for future manual verification.

Use an interactive Windows x64 test account or VM with WebView2 and no existing Liquid Clipboard installation or data. Use only synthetic clipboard contents in that session.

1. Verify the installer SHA-256 against [the release report](RELEASE_REPORT.md). Run `src-tauri\target\release\bundle\nsis\Liquid Clipboard_0.1.0_x64-setup.exe` as the test user. Confirm **Liquid Clipboard 0.1.0** appears in Windows Installed apps.
2. Launch **Liquid Clipboard** from Start. Confirm the packaged UI and first-run consent appear. Press **Alt+V** twice and confirm the window hides and returns.
3. Select **Enable capture**. In Notepad copy `Liquid Clipboard Stage 07 synthetic fixture`. Search for the item in Liquid Clipboard, select its **Copy** button and paste into Notepad. Confirm the exact fixture text.
4. Choose **Exit** from the Liquid Clipboard tray. Verify the process exits. Launch again from Start and confirm the fixture persists. Verify **Start with Windows** defaults to off. If enabled as part of testing, disable it again before uninstall.
5. Choose tray **Exit** again. Uninstall from Windows Installed apps, leaving the option to delete app data unchecked. Confirm the Installed apps entry and installed executable are removed. Confirm `%LOCALAPPDATA%\local.liquid-clipboard.desktop\history.sqlite3` still exists. For an end-to-end retention check, reinstall with the same test user, verify the fixture remains readable, then exit and uninstall again with the same option unchecked.
6. Record the Windows build, installer hash and result for each step. Keep screenshots or logs under `artifacts/` and use only the synthetic profile and fixture in evidence.
