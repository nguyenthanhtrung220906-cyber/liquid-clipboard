# Decisions

- Stage 00 uses a minimal Tauri v2 shell, with no clipboard access or writes to app-data. Dependency pins are declared and remain subject to lockfile resolution and build validation.
- Use the native title bar for the Stage 00 launch check. Glass, drag and resize feasibility belong to Stage 01.
- Package registry access and installation of system prerequisites must be provided through the normal approved environment. No execution or network policy was changed.

- Keep Rust dependency resolution pinned in Cargo.lock. Vite ignores src-tauri because the native CLI owns its watch lifecycle and linked executables can be temporarily locked.
