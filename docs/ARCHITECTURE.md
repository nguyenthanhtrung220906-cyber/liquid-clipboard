# Architecture

Tauri hosts a local React and TypeScript frontend in WebView2. Rust owns native window lifecycle, tray and global shortcut registration. The frontend will use typed IPC for narrowly scoped history and settings operations. Vite is a development/build dependency. Production assets are bundled locally.

Clipboard capture will use Windows clipboard change notifications with bounded retry and worker processing. Apply consent, pause/private mode, exclusion markers, source rules, secret heuristics and size checks before writes. Use a per-user application-data directory and a migrated transactional SQLite store. Encrypt payloads and sensitive metadata with user-scoped DPAPI or DPAPI-wrapped authenticated encryption. Keep search in bounded memory. The native capture and storage design must be verified with isolated synthetic fixtures.

Clipboard content can be hostile or sensitive. Render text as text, bound binary parsing and never execute content or fetch link previews. Exclude remote content and unnecessary IPC permissions. DPAPI is scoped to the Windows user and does not defend against software running as that user. The OS clipboard remains shared. Logical deletion does not guarantee forensic erasure. Unknown sources and heuristic misses remain possible.

Stage 01 will measure native glass with a transparent WebView2 and verify resize hit-testing and fallback. CSS can style cards inside the window. Native composition controls whether the actual desktop is visible. Optional explicit paste depends on verifying the external target and foreground focus under Windows UIPI. Failed verification must retain a copied-only outcome.
