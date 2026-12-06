# Performance measurements

Target desktop: Windows build 26100, Intel Core i5-12450HX, 96 DPI. The fixture stored 1,000 DPAPI-protected items in a disposable database, including approximately 576 KiB of text and a 512 × 512 DIB. Every recorded data item was synthetic.

| Debug native measurement | Baseline p50 / p95 | After optimization p50 / p95 |
| --- | --- | --- |
| Input change to visible filtered row, 20 samples | 834.0 / 843.7 ms | 109.3 / 111.2 ms |
| Warm Alt+V to native HWND visible, 30 samples | 15.03 / 31.07 ms | 14.60 / 15.24 ms |
| Glass resize, Win32 SetWindowPos, 24 calls | 5.29 / 7.54 ms | 5.36 / 10.75 ms |
| Solid resize, Win32 SetWindowPos, 24 calls | 4.77 / 6.93 ms | 5.59 / 7.62 ms |

The visibility measurement ends when Windows reports the window visible. It excludes compositor presentation. The search measurement includes the input/debounce/IPC path and automation observation. Both native preview checks passed. Resize timings measure native calls. Browser size, focus, contrast and reduced-motion checks independently passed.

The optimized query indexes a bounded set of recently decoded text in memory. It keeps binary payloads out of the index, decrypts long records on demand, and clears the index on lock and capture mode changes. SQLite still stores encrypted payloads and keyed fingerprints. The index is capped and is never written to disk.

Raw evidence: `artifacts/stage06-baseline.log` and `artifacts/stage06-perf.log`.

## Debug idle measurements

Each sample spans 60 seconds. CPU is normalized to one logical processor, and memory sums the main process and descendant WebView2 processes identified by parent PID. Shared pages can appear in several working sets. Private bytes describe private commit rather than resident memory. Vite and test drivers are excluded.

| Mode | CPU, % of one logical processor | Combined working set | Combined private bytes |
| --- | ---: | ---: | ---: |
| Glass visible | 1.406% | 450.6 MiB | 223.4 MiB |
| Glass hidden | 0.339% | 457.3 MiB | 245.3 MiB |
| Solid visible | 0.963% | 463.6 MiB | 229.9 MiB |
| Solid hidden | 0.026% | 464.0 MiB | 250.5 MiB |

The debug process ran Vite development assets. Seven attributable processes were present in all four samples and no new process appeared during any sample. The debug search p95 slightly missed 100 ms and aggregate memory missed 150 MiB. The HWND-visible p95 was within the 200 ms target. The SQLite fixture was 2,043,904 bytes after seeding. A release-mode spot check follows.

## Release spot check

The release used packaged Vite assets and an isolated, paused synthetic profile. Filtering was observed on animation frames, so this result is a separate spot check from the looser debug locator polling.

- Search p50/p95: 54.2/60.2 ms across 20 inputs. Warm Alt+V to HWND-visible p50/p95: 14.63/16.03 ms across 30 cycles.
- SetWindowPos p95 across 24 calls: 8.62 ms acrylic and 5.90 ms solid.
- Four 10-second release samples: glass visible 1.249% CPU, 472.9 MiB working set, 387.6 MiB private; glass hidden 1.405%, 479.4 MiB, 389.2 MiB; solid visible 1.874%, 464.1 MiB, 323.6 MiB; solid hidden 0%, 464.2 MiB, 324.0 MiB. CPU is normalized to one logical processor on a 12-logical-processor machine.
- A fresh release with no history, capture off and DevTools off used 357.6 MiB summed working set and 171.6 MiB private commit. The app process was 30.3 MiB working set and 6.8 MiB private. Most of the baseline came from six attributable WebView2 processes. This remains above the 150 MiB combined working-set target. The shared-page caveat applies.
- Foreground, hidden, repeated resize/toggle, large text and bitmap, and the native capture/settings regressions completed without a crash or persistent busy clipboard polling. Exclusive fullscreen and extra monitor/DPI hardware were not tested; Windows focus/desktop behavior remains in effect.

Release evidence: artifacts/stage06-release-perf.log and artifacts/stage06-release-empty-memory.log.
