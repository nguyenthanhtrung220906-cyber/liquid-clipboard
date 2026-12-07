# Liquid Clipboard

A local clipboard manager for Windows 10/11 x64. It captures Unicode text, Windows bitmaps and file-drop metadata after consent. History is encrypted for the current Windows user.

## Install and run

Run `src-tauri/target/release/bundle/nsis/Liquid Clipboard_0.1.0_x64-setup.exe` and open **Liquid Clipboard** from Start. The NSIS installer installs per user. If WebView2 is missing, the installer can download the Microsoft runtime. The application itself uses local assets and does not transmit clipboard contents. [Tauri Windows installer documentation](https://v2.tauri.app/distribute/windows-installer/)

The current release is unsigned, so Windows may show an unknown publisher or SmartScreen prompt. Verify the local SHA-256 against [the release report](docs/RELEASE_REPORT.md) before using the artifact. The standalone release executable is `src-tauri/target/release/liquid-clipboard.exe`.

## Use

- Press **Alt+V** to show or hide the window. A conflicted shortcut is reported in the window, with a replacement available in Settings. The tray stays available.
- Press **Ctrl+F** to search, **↑/↓** to select, **Enter** to copy, and **Delete** to open a delete confirmation. Click an item’s preview text to view the retained contents. The item menu offers category override, pin and plain-text copy where supported.
- Drag the title, resize from the edges or corners, and use the pin-shaped **Always on top** control. The close control hides the window. Choose **Exit** in the tray to stop the application.
- In **Settings**, change the theme, tint, solid fallback, shortcut, startup, retention and excluded applications. **Start with Windows** is opt-in and starts hidden.

## Data and privacy

- The first launch requires **Enable capture**. **Pause capture** stops reading new items. **Private mode** also hides history. Windows session lock suspends capture and hides existing history until unlock.
- The app stores the encrypted history, consent and retention settings in `%LOCALAPPDATA%\local.liquid-clipboard.desktop`. Window placement and appearance settings are in `%APPDATA%\local.liquid-clipboard.desktop`.
- Windows DPAPI protects history against access from other Windows accounts. Software acting as the same signed-in user can access the account’s DPAPI context. The Windows clipboard itself remains shared. Exclusion markers and heuristic secret detection reduce collection but cannot detect all sensitive content. Source names may be unknown.
- File-drop history stores paths. It does not copy the original files. HTML and RTF use the text representation when Windows supplies one. Automatic paste into another application is outside this release.
- **Clear history** supports preserving pins. Deletion is logical and does not guarantee forensic erasure. There is no export or cross-user restore workflow. A consistent copy of the closed app’s database stays tied to its original Windows DPAPI context.

## Troubleshooting and uninstall

- If Alt+V conflicts, open the tray and choose **Window Settings** to change the shortcut.
- If the window is off-screen or glass is hard to read, use **Reset window position and size** or **Use solid background** in Settings. Windows native glass varies with the desktop and system settings.
- Disable **Start with Windows** before uninstalling if enabled. Uninstall **Liquid Clipboard** in Windows Installed apps. If Windows offers an option to delete app data, leave it unchecked to keep history. To remove local data explicitly, exit the app first, then remove only the two Liquid Clipboard data folders listed above. If a Startup shortcut remains, remove the **Liquid Clipboard** shortcut from the current user’s Startup folder.

## Development

Install Node.js, Rust with the Windows MSVC target, Visual Studio Build Tools with C++, a Windows SDK and WebView2. [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/)

Run from the project root in PowerShell:

```powershell
npm.cmd ci
npm.cmd run tauri -- dev
npm.cmd run lint
npm.cmd run typecheck
npm.cmd test
npm.cmd run test:browser
cargo test --locked --manifest-path src-tauri/Cargo.toml
npm.cmd run tauri -- build --bundles nsis -- --locked
```

The browser fixture at `/tests/fixture/` is served only in development. Release uses `dist` and starts with an empty history. See [performance measurements](docs/PERFORMANCE.md) and [project status](docs/CHECKPOINT.md).
