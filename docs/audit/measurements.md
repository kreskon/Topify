# Measurements: Topify resource usage after each phase

Each section is measured with the method and scripts of [baseline.md](baseline.md) (upstream Limusic
1.5.0-rc.3), on the same machine, so the numbers compare directly with its medians.

## After phase 0

Phase 0 ("independence") removed the original author's lyrics service, contribution features and device link,
switched Listen Together off and moved the updater to Topify's own key. None of that runs at idle or while
playing, so no change was expected. **Result: no measurable change.** Every difference below is inside the
run-to-run spread of either measurement.

Measured on 2026-11-29, from `feat/phase0-independence` at `a7c702fc`.

### Against the baseline (medians of 3 runs)

| | Baseline idle | Phase 0 idle | Baseline playing | Phase 0 playing |
|---|---|---|---|---|
| Start, launch to main window visible (warm) | 559 ms | 529 ms | 586 ms | 538 ms |
| Private WS, whole tree (Task Manager "Memory") | 158.2 MiB | 156.5 MiB | 212.1 MiB | 213.2 MiB |
| Private bytes, whole tree (commit) | 328.2 MiB | 327.6 MiB | 382.3 MiB | 365.0 MiB |
| WebView2 share of private WS | 88% (138.7 MiB) | 88% (138.3 MiB) | 85% (181.1 MiB) | 86% (184.3 MiB) |
| WebView2 share of private bytes | 89% | 89% | 87% | 87% |
| CPU, 30 s window, % of one core | 0.21% (0.062 CPU-s) | 0.36% (0.109 CPU-s) | 17.1% (5.25 CPU-s) | 15.5% (4.73 CPU-s) |
| CPU range over the 3 runs | 0.05 to 0.26% | 0.05 to 11.4% | 10 to 64% | 15 to 19% |
| `*-app.exe` alone (Rust + libmpv), private WS | 19.1 MiB | 18.4 MiB | 33.5 MiB | 29.0 MiB |
| `*-app.exe` alone, CPU-s per 30 s | 0.000 | 0.000 | 0.70 / 0.83 / 1.25 | 0.11 / 0.05 / 0.38 |

Two things differ from the baseline, and neither comes from Phase 0's code:

- **Idle run 1 was busy.** Its renderer and GPU process spent 3.4 CPU-s in the 30 s window (11.4% of one core)
  and its renderer held 121 MiB private WS instead of 62 to 67. Runs 2 and 3 were back at baseline (0.36% and
  0.05%). The log of run 1 is line for line the same as the other two, so the cause is in the page, not in Rust.
  It was the first launch after the profile was created, and the likeliest explanation is the Home feed
  loading its images for the first time (a cold HTTP cache) and repainting while it did. That is a guess: it
  was not observed directly. The median is unaffected.
- **No track changed during the playing runs.** In the baseline, playback auto-advanced after 10 to 40 s
  (baseline.md, Problem 12), so its playing numbers include track changes, stream resolving and in run 3 a
  rebuilt cipher webview and a new PoToken. Here "Shape of You" played through every run (window title the
  same at the memory snapshot and at the end, about 60 s after launch), and in the smoke run the position
  advanced in real time (0:30 in the first screenshot, 1:24 at 88 s of uptime, same track). That is why the Rust process and the CPU spread are lower.
  This run did not establish why the auto-advance stopped: one of the cherry-picked player fixes, or a change
  on YouTube's side, are both possible.

### Conditions

- Binary: `target\release\topify-app.exe` from `cargo tauri build --no-bundle` (release profile, static VC
  runtime), 130,328,576 bytes (baseline 132,517,888). Built with the stock config: Topify's identifier
  `com.kreskon.topify` already differs from the user's installed Limusic, so no `--config` override was needed.
  `libmpv-2.dll` is the same CI pin as the baseline (sha256 `5c876d79…bafa`), copied next to the exe.
- Machine and WebView2 Runtime unchanged (158.0.4370.45). The user's own Limusic 1.4.1 was running the whole
  time, as in the baseline; it is not part of the measured tree and was not touched.
- Scripts: `Win32Windows.ps1` and `measure.ps1` copied verbatim from the baseline appendix, kept outside the
  repo. The one change is the line the appendix says to change: the log copy now reads
  `%APPDATA%\com.kreskon.topify\topify.log`.
- Profile: created fresh by one throwaway launch. While it was running, `close_to_tray=false` and `volume=0`
  were written into `topify.sqlite` with the baseline's seeding snippet, and it was then closed with WM_CLOSE
  (exit 0). The baseline force-killed its first launch instead; this changes nothing that is measured. The
  idle runs came before any playback in this profile (empty queue), then the playing runs, launched as
  `topify-app.exe "https://music.youtube.com/watch?v=JGwWNGJdvx8"`, muted, signed out.
- All 6 runs closed cleanly: exit code 0, no leftover processes. Each run's log has one `ERROR`, from the
  updater: `update endpoint did not respond with a successful status code`. Expected: Topify has no app release
  yet, so `releases/latest/download/latest.json` on `kreskon/Topify` returns 404.

### Idle

| Run | Window visible (ms) | Procs | Total WS (MiB) | Total Private (MiB) | Total Private WS (MiB) | WebView2 Private (MiB) | WebView2 share of Private | WebView2 Private WS (MiB) | WebView2 share of Private WS | CPU s / window s | % of one core | Clean exit |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | 540 | 7 | 576.9 | 439.6 | 230.1 | 402.7 | 92% | 210.8 | 92% | 3.469 / 30.50 | 11.37 | yes (0) |
| 2 | 521 | 7 | 486.7 | 327.6 | 156.5 | 292.8 | 89% | 138.3 | 88% | 0.109 / 30.48 | 0.36 | yes (0) |
| 3 | 529 | 7 | 478.9 | 321.0 | 151.1 | 286.1 | 89% | 132.7 | 88% | 0.016 / 30.48 | 0.05 | yes (0) |
| **median** | **529** | | **486.7** | **327.6** | **156.5** | **292.8** | **89%** | **138.3** | **88%** | **0.109** | **0.36** | |

Where the idle CPU went (delta over 30 s): run 1: renderer 1.984 s, GPU process 1.406, browser 0.078. Run 2:
browser 0.078, renderer 0.016, network service 0.016. Run 3: browser 0.016, everything else 0. `topify-app.exe`:
0.000 s in all three.

### Playing (muted, unauthenticated, started by a launch link)

| Run | Window visible (ms) | Procs | Total WS (MiB) | Total Private (MiB) | Total Private WS (MiB) | WebView2 Private (MiB) | WebView2 share of Private | WebView2 Private WS (MiB) | WebView2 share of Private WS | CPU s / window s | % of one core | Clean exit |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | 544 | 8 | 692.3 | 429.4 | 255.6 | 354.5 | 83% | 199.5 | 78% | 5.891 / 30.55 | 19.28 | yes (0) |
| 2 | 529 | 7 | 581.9 | 365.0 | 213.2 | 318.9 | 87% | 184.3 | 86% | 4.656 / 30.51 | 15.26 | yes (0) |
| 3 | 538 | 7 | 559.8 | 349.8 | 194.6 | 304.8 | 87% | 166.6 | 86% | 4.734 / 30.55 | 15.50 | yes (0) |
| **median** | **538** | | **581.9** | **365.0** | **213.2** | **318.9** | **87%** | **184.3** | **86%** | **4.734** | **15.50** | |

Title at the snapshot and at the end, all three runs: "Shape of You — Ed Sheeran". Run 1 resolved the streams
fresh and built the hidden cipher webview (the 8th process); runs 2 and 3 hit the stream URL cache and did not
need it.

| Run | topify-app (Rust + mpv) | gpu-process | main renderer | browser | other | Track change inside the CPU window? |
|---|---|---|---|---|---|---|
| 1 | 0.109 | 2.781 | 2.844 | 0.141 | network 0.016, cipher renderer 0.000 | no |
| 2 | 0.047 | 2.250 | 2.219 | 0.094 | network 0.016, storage 0.031 | no |
| 3 | 0.375 | 2.266 | 2.000 | 0.078 | network 0.016 | no |

As in the baseline, nearly all of the playing CPU is WebView2's GPU process and main renderer repainting the
UI. Without track changes it is a steady 2 + 2 CPU-s per 30 s.

<details><summary>Per process, every run</summary>

Idle run 1:

| PID | Parent | Process | Role | WS (MiB) | Private (MiB) | Private WS (MiB) | CPU since start (s) |
|---|---|---|---|---|---|---|---|
| 27052 | 28576 | topify-app.exe | app (Rust + libmpv) | 64.1 | 36.9 | 19.3 | 0.42 |
| 30292 | 29280 | msedgewebview2.exe | renderer | 195.1 | 132.6 | 121.4 | 5.08 |
| 31436 | 29280 | msedgewebview2.exe | gpu-process | 106.5 | 209.9 | 49.7 | 6.44 |
| 29280 | 27052 | msedgewebview2.exe | browser | 120.5 | 36.3 | 27.1 | 1.09 |
| 30608 | 29280 | msedgewebview2.exe | utility/network.mojom.NetworkService | 45.8 | 12.9 | 7.7 | 0.23 |
| 24868 | 29280 | msedgewebview2.exe | utility/storage.mojom.StorageService | 23.2 | 7.4 | 2.8 | 0.05 |
| 29188 | 29280 | msedgewebview2.exe | crashpad-handler | 21.7 | 3.5 | 2.1 | 0.00 |

Idle run 2:

| PID | Parent | Process | Role | WS (MiB) | Private (MiB) | Private WS (MiB) | CPU since start (s) |
|---|---|---|---|---|---|---|---|
| 5984 | 28576 | topify-app.exe | app (Rust + libmpv) | 62.7 | 34.8 | 18.2 | 0.11 |
| 23892 | 19528 | msedgewebview2.exe | renderer | 133.4 | 77.3 | 67.2 | 1.11 |
| 26784 | 19528 | msedgewebview2.exe | gpu-process | 88.6 | 157.6 | 33.5 | 0.94 |
| 19528 | 5984 | msedgewebview2.exe | browser | 115.7 | 34.5 | 25.3 | 0.59 |
| 25684 | 19528 | msedgewebview2.exe | utility/network.mojom.NetworkService | 41.5 | 12.6 | 7.5 | 0.16 |
| 6728 | 19528 | msedgewebview2.exe | utility/storage.mojom.StorageService | 23.1 | 7.4 | 2.8 | 0.05 |
| 25348 | 19528 | msedgewebview2.exe | crashpad-handler | 21.6 | 3.5 | 2.0 | 0.02 |

Idle run 3:

| PID | Parent | Process | Role | WS (MiB) | Private (MiB) | Private WS (MiB) | CPU since start (s) |
|---|---|---|---|---|---|---|---|
| 20116 | 28576 | topify-app.exe | app (Rust + libmpv) | 63.0 | 34.9 | 18.4 | 0.30 |
| 24128 | 29792 | msedgewebview2.exe | renderer | 127.2 | 71.2 | 61.9 | 0.88 |
| 27820 | 29792 | msedgewebview2.exe | gpu-process | 82.3 | 155.5 | 32.7 | 0.81 |
| 29792 | 20116 | msedgewebview2.exe | browser | 116.1 | 34.6 | 25.4 | 0.58 |
| 6012 | 29792 | msedgewebview2.exe | utility/network.mojom.NetworkService | 45.6 | 13.0 | 7.8 | 0.19 |
| 27912 | 29792 | msedgewebview2.exe | utility/storage.mojom.StorageService | 23.1 | 8.5 | 2.8 | 0.06 |
| 28196 | 29792 | msedgewebview2.exe | crashpad-handler | 21.6 | 3.5 | 2.0 | 0.02 |

Playing run 1:

| PID | Parent | Process | Role | WS (MiB) | Private (MiB) | Private WS (MiB) | CPU since start (s) |
|---|---|---|---|---|---|---|---|
| 26960 | 24896 | topify-app.exe | app (Rust + libmpv) | 127.3 | 74.9 | 56.1 | 1.19 |
| 27496 | 27528 | msedgewebview2.exe | renderer | 180.0 | 107.1 | 96.1 | 3.59 |
| 31088 | 27528 | msedgewebview2.exe | gpu-process | 105.1 | 152.3 | 41.0 | 5.45 |
| 27528 | 26960 | msedgewebview2.exe | browser | 123.1 | 37.8 | 28.3 | 1.06 |
| 29472 | 27528 | msedgewebview2.exe | renderer (cipher webview) | 65.4 | 31.8 | 21.0 | 0.19 |
| 2748 | 27528 | msedgewebview2.exe | utility/network.mojom.NetworkService | 46.6 | 13.5 | 8.2 | 0.22 |
| 28752 | 27528 | msedgewebview2.exe | utility/storage.mojom.StorageService | 23.2 | 8.4 | 2.8 | 0.03 |
| 7800 | 27528 | msedgewebview2.exe | crashpad-handler | 21.6 | 3.5 | 2.0 | 0.03 |

Playing run 2:

| PID | Parent | Process | Role | WS (MiB) | Private (MiB) | Private WS (MiB) | CPU since start (s) |
|---|---|---|---|---|---|---|---|
| 27052 | 24896 | topify-app.exe | app (Rust + libmpv) | 86.2 | 46.1 | 29.0 | 0.56 |
| 3172 | 25272 | msedgewebview2.exe | renderer | 186.9 | 115.8 | 105.5 | 2.62 |
| 20680 | 25272 | msedgewebview2.exe | gpu-process | 99.9 | 143.6 | 39.9 | 3.00 |
| 25272 | 27052 | msedgewebview2.exe | browser | 116.8 | 35.3 | 26.2 | 0.73 |
| 23380 | 25272 | msedgewebview2.exe | utility/network.mojom.NetworkService | 47.4 | 13.0 | 7.8 | 0.19 |
| 29924 | 25272 | msedgewebview2.exe | utility/storage.mojom.StorageService | 23.1 | 7.5 | 2.8 | 0.06 |
| 25716 | 25272 | msedgewebview2.exe | crashpad-handler | 21.7 | 3.5 | 2.1 | 0.03 |

Playing run 3:

| PID | Parent | Process | Role | WS (MiB) | Private (MiB) | Private WS (MiB) | CPU since start (s) |
|---|---|---|---|---|---|---|---|
| 20664 | 24896 | topify-app.exe | app (Rust + libmpv) | 85.2 | 45.0 | 28.0 | 0.66 |
| 30288 | 29908 | msedgewebview2.exe | renderer | 166.8 | 94.8 | 86.5 | 3.05 |
| 2372 | 29908 | msedgewebview2.exe | gpu-process | 98.3 | 150.8 | 41.1 | 3.44 |
| 29908 | 20664 | msedgewebview2.exe | browser | 119.0 | 35.5 | 26.4 | 0.78 |
| 29440 | 29908 | msedgewebview2.exe | utility/network.mojom.NetworkService | 45.7 | 12.8 | 7.7 | 0.30 |
| 22252 | 29908 | msedgewebview2.exe | utility/storage.mojom.StorageService | 23.1 | 7.4 | 2.8 | 0.05 |
| 19524 | 29908 | msedgewebview2.exe | crashpad-handler | 21.7 | 3.5 | 2.1 | 0.00 |

</details>

## Lucide icons

The UI moved from HugeIcons (`@hugeicons/svelte` 1.1.4 + `@hugeicons/core-free-icons` 4.3.5) to Lucide
(`@lucide/svelte` 1.83.0), and the two HugeIcons packages were removed. **Result: `ui/build` is 98.1 KiB
smaller (−1.8%), all of it JavaScript (−2.5%, −30.0 KiB gzipped).** The root layout (`nodes/0`, loaded on
every page) lost 54.6 KiB (−8.5%); `/library` lost a fifth of its code. CSS, fonts and the number of routes are
unchanged.

Measured on 2026-11-29: "before" is `2ebb237a` (master, HugeIcons), "after" is `feat/lucide-icons` with this
section's commit, which also removes the packages.

### `ui/build`, whole directory

| | Before (HugeIcons) | After (Lucide) | Change |
|---|---|---|---|
| Total | 5,642,623 B (165 files) | 5,542,149 B (167 files) | −100,474 B (−1.8%) |
| JavaScript | 3,979,053 B (104 files) | 3,878,614 B (106 files) | −100,439 B (−2.5%) |
| JavaScript, gzipped | 1,220,694 B | 1,189,924 B | −30,770 B (−2.5%) |
| CSS | 238,729 B (17 files) | 238,765 B (17 files) | +36 B |
| Fonts (woff2/woff) | 1,421,148 B (41 files) | 1,421,148 B (41 files) | 0 |
| Other (`index.html` etc.) | 3,693 B (3 files) | 3,622 B (3 files) | −71 B |

### Largest JS chunks

Paired by what they are: chunk hashes change between the builds, route nodes keep their index.

| Chunk | Before | After | Change | Gzipped before → after |
|---|---|---|---|---|
| Largest shared chunk (`chunks/CeRhWMY8.js` → `C3gU9CMI.js`; holds, among others, the translations of every language) | 2,151,929 B | 2,140,535 B | −11,394 B (−0.5%) | 646,045 → 642,073 B |
| Root layout (`nodes/0`) | 659,850 B | 603,902 B | −55,948 B (−8.5%) | 178,378 → 161,328 B |
| `/stats` (`nodes/10`) | 207,366 B | 203,996 B | −3,370 B (−1.6%) | 59,186 → 58,208 B |
| Shared chunk `chunks/VptggtGY.js` (same hash in both) | 64,744 B | 64,744 B | 0 | 24,431 → 24,431 B |
| `/library` (`nodes/6`) | 59,216 B | 47,075 B | −12,141 B (−20.5%) | 16,944 → 12,918 B |
| `/playlist/[id]` (`nodes/8`) | 51,881 B | 48,151 B | −3,730 B (−7.2%) | 16,562 → 15,583 B |
| `/` (`nodes/2`) | 46,668 B | 42,206 B | −4,462 B (−9.6%) | 15,157 → 13,587 B |

All route nodes together went from 1,076,702 to 994,934 B (−81,768 B), the shared chunks from 2,895,771 B
in 91 files to 2,877,026 B in 93 (−18,745 B); the entry files grew by 74 B.

### Conditions

- `pnpm build` (Vite 8.1.3, Svelte 5.57.1, adapter-static) in `ui/`. "Before" was built in a temporary
  `git worktree` of `2ebb237a` outside the repo with `pnpm install --frozen-lockfile`, then removed. The two
  lockfiles differ only in the icon packages, so the toolchain is the same.
- Removing the packages changes nothing in the build by itself: nothing imported them since the switch
  (`e3bfc285`). A build of `e3bfc285` came to 5,541,906 B; the 243 B more in "after" are this branch's later
  accessibility fix to the two 15-second skip icons.
- Sizes are bytes on disk of every file in `ui/build`. Gzipped is Node's zlib at level 9, file by file and
  summed, for comparison only: the app serves these files from its executable, not over HTTP.
