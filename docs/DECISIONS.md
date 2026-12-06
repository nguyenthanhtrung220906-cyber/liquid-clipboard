# Decisions

- Stage 00 uses a minimal Tauri v2 shell, with no clipboard access or writes to app-data. Dependency pins are declared and remain subject to lockfile resolution and build validation.
- Use the native title bar for the Stage 00 launch check. Glass, drag and resize feasibility belong to Stage 01.
- Package registry access and installation of system prerequisites must be provided through the normal approved environment. No execution or network policy was changed.

- Keep Rust dependency resolution pinned in Cargo.lock. Vite ignores src-tauri because the native CLI owns its watch lifecycle and linked executables can be temporarily locked.

- Stage 01 prefers native Windows acrylic, falls back to native blur on an acrylic error, and exposes a solid option. The application uses Windows MOD_NOREPEAT via global-hotkey and ignores sampled release events. This fixed dropped rapid presses found during native testing.
- Window placement stores logical size and work-area-relative offsets keyed by monitor name. Restore clamps absolute bounds to the selected monitor work area. The debug probe uses a separate window-test.json preferences file in the application configuration directory.
