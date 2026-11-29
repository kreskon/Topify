# Baseline: Windows build toolchain and resource usage of upstream Limusic 1.5.0-rc.3

The "before" numbers for Topify. Built from the pristine worktree `C:\files\programing\Topify-baseline`
(detached at `843dda1c chore: bump to 1.5.0-rc.3`); no tracked file was changed there (`git status` clean
at the end). Measured on 2026-11-29.

## Summary

| | Result |
|---|---|
| Build | **Works.** `cargo tauri build` compiles and produces `target\release\limusic-app.exe` and the NSIS installer; the command itself exits 1 because of two bundling problems that have nothing to do with the code: the MSI target rejects the `-rc.3` version, and with NSIS only it then wants an updater signing key. `--no-bundle` is clean. |
| Cold release compile | 13 m 53 s for cargo alone (551 crates), 16 m 08 s for the whole `cargo tauri build` |
| App-crate-only rebuild | 6 to 10 min (thin LTO + `codegen-units = 1` on a 126 MiB binary) |
| Tests | `cargo test --workspace`: **716 passed, 0 failed, 11 ignored**. `pnpm test`: **32/32**. `pnpm check`: **0 errors, 0 warnings** (1302 files) |
| Start (process launch to main window visible), median of 3 | **559 ms** idle, 586 ms with a launch link |
| RAM, idle, whole tree, median of 3 | **158 MiB private working set** (the Task Manager "Memory" number), 328 MiB private bytes (commit), 472 MiB summed working set |
| WebView2 share, idle | **88% of private WS** (139 of 158 MiB), 89% of private bytes. `limusic-app.exe` itself (Rust + libmpv) is about 19 MiB private WS / 36 MiB private bytes |
| Idle CPU, 30 s window, median | **0.06 CPU-s per 30 s = 0.21% of one core** (the Rust process uses 0.000 s of it) |
| Playing (muted), median of 3 | 212 MiB private WS, 382 MiB private bytes, **17% of one core** (range 10 to 64%), mostly the WebView2 GPU process and renderer |

## Machine

- Intel Core i5-14400F (10 cores / 16 threads), 31.8 GB RAM, NVIDIA GeForce RTX 4060, Windows 11 Pro 10.0.26300.
- WebView2 Runtime 158.0.4370.45 (Chromium 158).
- Background load during the measurements: the user's own installed Limusic **1.4.1**
  (`%LOCALAPPDATA%\limusic\limusic-app.exe`) was running the whole time, and another agent was working in
  `C:\files\programing\Topify` (it ran `cargo test` there at least once, right after the measurements). Neither
  is part of the measured process tree, but both compete for CPU.

## Tool versions installed

| Tool | Version | Where |
|---|---|---|
| rustup | 1.29.3 | `%USERPROFILE%\.cargo\bin`, home `%USERPROFILE%\.rustup` |
| rustc / cargo | 1.100.1 (stable-x86_64-pc-windows-msvc, default profile) | same |
| tauri-cli (`cargo tauri`) | 2.11.5 | `%USERPROFILE%\.cargo\bin\cargo-tauri.exe` |
| libmpv | `libmpv-2.dll` from shinchiro's 20260610 build (mpv v0.41.0-744-g304426c39), the one upstream CI pins; see Problem 3 | `C:\dev\libmpv` |

Already present: VS Build Tools 2022 (MSVC 14.44.35207, `lib.exe` 14.44.35230), Node 24.18.0, pnpm 12.23.0,
gh 2.103.3, Windows `tar.exe` (bsdtar 3.8.9, which extracts `.7z`). No 7-Zip was needed.

## Exact commands that worked

All Rust commands use the full path, or `PATH` with `%USERPROFILE%\.cargo\bin` in front. rustup-init added that
directory to the user `Path`, so new shells pick it up.

1. **Rust** (Git Bash):
   ```bash
   curl -fsSL -o rustup-init.exe https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-msvc/rustup-init.exe
   # sha256 checked against rustup-init.exe.sha256: 38027d51d69a5d05493627a0634dbea52d6cd793c8f072d2373d3f4163eec7db
   ./rustup-init.exe -y --default-toolchain stable-msvc --default-host x86_64-pc-windows-msvc
   ```
2. **libmpv**, the CI-pinned DLL (sha256 of the `.7z` checked against `MPV_DEV_SHA256` in `.github/workflows/windows-release.yml`):
   ```bash
   gh release download deps -R SimoHypers/limusic -p 'libmpv-2-x86_64-20260610-git-304426c.7z'
   # af708edcdf6ed12ac7b2bb31b4cbeba0bf7d4eef345a715ef5de782c0ddd6671
   /c/Windows/System32/tar.exe -xf libmpv-2-x86_64-20260610-git-304426c.7z -C 'C:\dev\libmpv'
   # libmpv-2.dll sha256 5c876d79e070529128331591b48f87846fb30557f19c11280df9c6ee9b6dbafa, 117,532,160 bytes
   ```
   Then `mpv.lib`, from Windows PowerShell 5.1, with exactly the doc's commands inside a VS dev shell:
   ```powershell
   $vs = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * -property installationPath
   Import-Module "$vs\Common7\Tools\Microsoft.VisualStudio.DevShell.dll"
   Enter-VsDevShell -VsInstallPath $vs -SkipAutomaticLocation -DevCmdArguments '-arch=x64 -host_arch=x64'
   Set-Location C:\dev\libmpv
   $names = dumpbin /exports libmpv-2.dll |
     Select-String -Pattern '^\s+\d+\s+[0-9A-Fa-f]+\s+[0-9A-Fa-f]+\s+(\w+)' |
     ForEach-Object { $_.Matches[0].Groups[1].Value }
   @("EXPORTS") + ($names | ForEach-Object { "    $_" }) | Set-Content mpv.def -Encoding ascii
   lib /def:mpv.def /name:libmpv-2.dll /out:mpv.lib /machine:x64
   ```
   206 exports. The import check from `windows-release.yml` passes: 44 imports, all part of Windows.
3. **Linker path**: `%USERPROFILE%\.cargo\config.toml` (see "Machine-specific state" below), then
   `cp C:\dev\libmpv\libmpv-2.dll Topify-baseline\src-tauri\` (gitignored).
4. **Tauri CLI**: `cargo install tauri-cli --version "=2.11.5" --locked` (3 m 31 s). Pinned on purpose, see Problem 4.
5. **Build**:
   ```bash
   cd ui && pnpm install --frozen-lockfile && pnpm build     # 1 s (store was warm) + 28 s
   cd .. && cargo tauri build                                # exe + NSIS OK, then the MSI error (Problem 5)
   cargo tauri build --bundles nsis                          # NSIS OK, then the signing error (Problem 6)
   ```
   The binary used for measuring was built with a different identifier, so it could run next to the user's
   Limusic (Problem 8):
   ```bash
   cargo tauri build --no-bundle --config '{"identifier":"com.limusic.baseline","build":{"beforeBuildCommand":""}}'
   cp /c/dev/libmpv/libmpv-2.dll target/release/            # Problem 11
   ```
6. **Import table**: `powershell -ExecutionPolicy Bypass -File scripts\check-windows-imports.ps1 -Exe target\release\limusic-app.exe`
   prints `imports 33 DLLs, exactly the allow-list`.
7. **Tests**:
   ```bash
   PATH="/c/dev/libmpv:$HOME/.cargo/bin:$PATH" cargo test --workspace --no-fail-fast   # test exes load libmpv-2.dll
   cd ui && pnpm test && pnpm check
   ```

## Build time

| Step | Wall time | Notes |
|---|---|---|
| `cargo install tauri-cli =2.11.5 --locked` | 211 s | |
| `pnpm install --frozen-lockfile` | 1 s | `ui/node_modules` was already populated |
| `pnpm build` | 28 s | Vite 8 / rolldown |
| `cargo tauri build` #1, cold | **968 s (16 m 08 s)** | cargo release: **13 m 53 s**, 551 crates; then `beforeBuildCommand`, NSIS and WiX downloads, NSIS bundle; fails at MSI |
| `cargo tauri build --bundles nsis` #2 | 468 s | only `limusic-app` recompiled (5 m 57 s): `pnpm build` rewrites the embedded frontend assets |
| `cargo tauri build --no-bundle --config identifier` #3 | 588 s | only `limusic-app` recompiled (9 m 48 s) |
| `cargo test --workspace`, first run | 221 s | cold dev/test profile compile + run |
| `cargo test --workspace`, re-run | 59 s | `limusic-app` recompiled once (26 s) |

Artifacts: `limusic-app.exe` 132,517,888 bytes (126 MiB, stripped; most of it is V8 and ICU data);
`libmpv-2.dll` 117,532,160 bytes; `limusic_1.5.0-rc.3_x64-setup.exe` 65,801,728 bytes.

Compiler warning (the only one): `src-tauri\src\media.rs:26:12: field '0' is never read` on `Volume(i64)`.

Note for iteration speed: any change to the app crate or to the UI assets costs a 6 to 10 minute release
relink, because of `lto = "thin"` and `codegen-units = 1`. CI cuts this with `rust-lld`
(`-C linker-flavor=lld-link -C linker=<sysroot>\lib\rustlib\x86_64-pc-windows-msvc\bin\rust-lld.exe`); the local
build here used MSVC `link.exe`.

## Test results

- `cargo test --workspace --no-fail-fast`: **716 passed, 0 failed, 11 ignored** (exit 0).
  innertube 218; karaoke 85 (+1 ignored: `real_runtime_download`); `app_lib` (limusic-app) 359 (+10 ignored);
  listen-protocol 7; player 25 (17.4 s, these drive real libmpv); sync-server 22; all doc-tests and integration
  harnesses (`live_smoke`, `coreml_*`, `webgpu_*`) run 0 tests on Windows.
- `ui`: `pnpm test` (`node src/lib/run-checks.mjs`) **32/32 self-checks passed**. `pnpm check`
  (`svelte-kit sync && svelte-check`) **1302 files, 0 errors, 0 warnings**.

## Measurements

### Method

- Binary: `target\release\limusic-app.exe`, release profile, built by the Tauri CLI (static VC runtime, like a
  release), identifier `com.limusic.baseline`. Its profile lives in `%APPDATA%\com.limusic.baseline` and
  `%LOCALAPPDATA%\com.limusic.baseline`. Nothing was signed in: the profile holds only the anonymous visitor
  data and PoToken session the app creates by itself.
- The profile was created by one throwaway first launch, which was force-killed. Then two settings were written
  into its SQLite `settings` table: `close_to_tray=false`, so that WM_CLOSE really quits (`app.exit(0)`), and
  `volume=0`, so that the playback runs were silent. Neither changes what is loaded at startup.
- Per run: `Start-Process`, then poll every 15 ms until a top-level window of class `Tauri Window` is visible,
  not cloaked and at least 100x100. That is the main window, which the UI shows through `show_main` once it has
  mounted. Then wait 30 s and snapshot the whole process tree: the root, plus every process whose
  `ParentProcessId` chain leads to it (`Get-CimInstance Win32_Process`, recursive, with a guard against reused
  PIDs). Per process: Working Set (`WorkingSet64`), Private bytes (`PrivateMemorySize64`, commit) and Private
  Working Set (`Win32_PerfFormattedData_PerfProc_Process.WorkingSetPrivate`, what Task Manager shows). Then
  30 s more and a second snapshot: CPU is the sum of the `TotalProcessorTime` deltas over the tree. Then
  WM_CLOSE to the main window, wait for every PID in the tree to exit, sleep 5 s, next run.
- "MiB" below means 2^20 bytes. **Summed WS overstates RAM** because shared pages (DLLs, the shared-memory
  segments between WebView2 processes) are counted once per process; use Private WS (resident, unshared) or
  Private bytes (committed) to compare.
- Start times are warm: OS file cache hot, profile already present. A true cold boot was not measured.
- Idle = the home screen after launch, empty queue (the idle runs came before any playback in this profile).
- Playing = launched as `limusic-app.exe "https://music.youtube.com/watch?v=JGwWNGJdvx8"`, the documented
  launch-link path (#348), which starts that song's radio with no clicking. Silent (volume 0), but mpv decodes
  normally. See Problem 12: tracks auto-advance after 10 to 40 s, so the playing runs include track changes.
- All 6 runs closed cleanly (exit code 0, no leftover processes).

### Idle

| Run | Window visible (ms) | Procs | Total WS (MiB) | Total Private (MiB) | Total Private WS (MiB) | WebView2 Private (MiB) | WebView2 share of Private | WebView2 Private WS (MiB) | CPU s / window s | % of one core | Clean exit |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | 576 | 7 | 472.1 | 328.2 | 158.2 | 292.2 | 89% | 138.7 | 0.016 / 30.58 | 0.05 | yes (0) |
| 2 | 559 | 7 | 461.9 | 293.6 | 150.7 | 258.8 | 88% | 132.4 | 0.062 / 30.46 | 0.21 | yes (0) |
| 3 | 530 | 7 | 473.1 | 335.0 | 159.5 | 298.4 | 89% | 140.4 | 0.078 / 30.58 | 0.26 | yes (0) |
| **median** | **559** | | **472.1** | **328.2** | **158.2** | **292.2** | **89%** | **138.7** | **0.062** | **0.21** | |

Where the idle CPU went (delta over 30 s): run 1: WebView2 browser 0.016 s, everything else 0. Run 2: browser
0.047, renderer 0.016. Run 3: browser 0.031, renderer 0.031, network service 0.016. `limusic-app.exe`: 0.000 s
in all three.

Per process, idle run 1:

| PID | Parent | Process | Role | WS (MiB) | Private (MiB) | Private WS (MiB) | CPU since start (s) |
|---|---|---|---|---|---|---|---|
| 26248 | 17484 | limusic-app.exe | app (Rust + libmpv) | 64.5 | 36.0 | 19.6 | 0.31 |
| 18544 | 24212 | msedgewebview2.exe | gpu-process | 77.9 | 154.6 | 31.6 | 0.69 |
| 23964 | 24212 | msedgewebview2.exe | renderer | 131.9 | 77.4 | 66.9 | 0.88 |
| 24212 | 26248 | msedgewebview2.exe | browser | 115.6 | 36.1 | 27.3 | 0.66 |
| 20388 | 24212 | msedgewebview2.exe | utility/network.mojom.NetworkService | 43.3 | 13.1 | 7.9 | 0.17 |
| 17472 | 24212 | msedgewebview2.exe | utility/storage.mojom.StorageService | 20.2 | 7.4 | 2.8 | 0.03 |
| 27132 | 24212 | msedgewebview2.exe | crashpad-handler | 18.8 | 3.5 | 2.1 | 0.02 |
| | | **total** | | **472.1** | **328.2** | **158.2** | |

Per process, idle run 2:

| PID | Parent | Process | Role | WS (MiB) | Private (MiB) | Private WS (MiB) | CPU since start (s) |
|---|---|---|---|---|---|---|---|
| 27388 | 17484 | limusic-app.exe | app (Rust + libmpv) | 63.3 | 34.9 | 18.4 | 0.45 |
| 27316 | 19432 | msedgewebview2.exe | gpu-process | 78.9 | 125.3 | 29.6 | 0.61 |
| 23424 | 19432 | msedgewebview2.exe | renderer | 128.5 | 74.9 | 64.5 | 1.00 |
| 19432 | 27388 | msedgewebview2.exe | browser | 113.6 | 35.0 | 25.8 | 0.70 |
| 27268 | 19432 | msedgewebview2.exe | utility/network.mojom.NetworkService | 38.6 | 12.6 | 7.5 | 0.20 |
| 23640 | 19432 | msedgewebview2.exe | utility/storage.mojom.StorageService | 20.2 | 7.5 | 2.8 | 0.05 |
| 22640 | 19432 | msedgewebview2.exe | crashpad-handler | 18.8 | 3.5 | 2.1 | 0.05 |
| | | **total** | | **461.9** | **293.6** | **150.7** | |

Per process, idle run 3:

| PID | Parent | Process | Role | WS (MiB) | Private (MiB) | Private WS (MiB) | CPU since start (s) |
|---|---|---|---|---|---|---|---|
| 19600 | 17484 | limusic-app.exe | app (Rust + libmpv) | 64.1 | 36.6 | 19.1 | 0.36 |
| 23716 | 27640 | msedgewebview2.exe | gpu-process | 77.9 | 158.7 | 31.6 | 0.55 |
| 26452 | 27640 | msedgewebview2.exe | renderer | 133.9 | 79.5 | 69.0 | 0.86 |
| 27640 | 19600 | msedgewebview2.exe | browser | 115.4 | 36.4 | 27.2 | 0.73 |
| 23512 | 27640 | msedgewebview2.exe | utility/network.mojom.NetworkService | 42.8 | 12.9 | 7.7 | 0.17 |
| 26128 | 27640 | msedgewebview2.exe | utility/storage.mojom.StorageService | 20.2 | 7.5 | 2.8 | 0.03 |
| 22920 | 27640 | msedgewebview2.exe | crashpad-handler | 18.8 | 3.5 | 2.0 | 0.02 |
| | | **total** | | **473.1** | **335.0** | **159.5** | |

### Playing (muted, unauthenticated, started by a launch link)

| Run | Window visible (ms) | Procs | Total WS (MiB) | Total Private (MiB) | Total Private WS (MiB) | WebView2 Private (MiB) | WebView2 share of Private | WebView2 Private WS (MiB) | CPU s / window s | % of one core | Clean exit |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | 586 | 8 | 914.7 | 484.7 | 265.9 | 411.6 | 85% | 197.9 | 3.125 / 30.49 | 10.25 | yes (0) |
| 2 | 549 | 7 | 565.1 | 365.3 | 203.7 | 314.4 | 86% | 170.2 | 5.250 / 30.64 | 17.14 | yes (0) |
| 3 | 620 | 7 | 572.4 | 382.3 | 212.1 | 333.7 | 87% | 181.1 | 19.938 / 31.03 | 64.26 | yes (0) |
| **median** | **586** | | **572.4** | **382.3** | **212.1** | **333.7** | **87%** | **181.1** | **5.250** | **17.14** | |

Where the playing CPU went (delta over 30 s):

| Run | limusic-app (Rust + mpv) | gpu-process | main renderer | browser | other | Track change inside the CPU window? |
|---|---|---|---|---|---|---|
| 1 | 0.703 | 1.359 | 0.969 | 0.078 | cipher renderer 0.016 | no (changes at +4 s and +15 s, before the snapshot) |
| 2 | 0.828 | 1.875 | 2.281 | 0.094 | new renderer 0.172 | yes, at about +59 s |
| 3 | 1.250 | 8.234 | 9.828 | 0.203 | new renderer 0.391, network 0.031 | yes, at about +50 s (cipher webview rebuilt, PoToken re-minted) |

The Rust and mpv process costs 2 to 4% of one core while playing. Most of the playing CPU, and all of the
variance, is in WebView2's GPU process and main renderer: the UI repainting during playback and track changes.
The second renderer in some runs is the hidden cipher webview (`limusic-cipher`), created on demand.

Per process, playing run 1 (title at the snapshot: "Attention — Charlie Puth"):

| PID | Parent | Process | Role | WS (MiB) | Private (MiB) | Private WS (MiB) | CPU since start (s) |
|---|---|---|---|---|---|---|---|
| 27116 | 27128 | limusic-app.exe | app (Rust + libmpv) | 371.2 | 73.1 | 68.0 | 1.83 |
| 18640 | 2732 | msedgewebview2.exe | gpu-process | 99.7 | 209.8 | 40.0 | 4.59 |
| 26248 | 2732 | msedgewebview2.exe | renderer | 177.3 | 105.5 | 93.4 | 2.89 |
| 2732 | 27116 | msedgewebview2.exe | browser | 117.7 | 36.4 | 27.0 | 0.81 |
| 8024 | 2732 | msedgewebview2.exe | renderer (cipher webview) | 66.3 | 35.6 | 24.5 | 0.17 |
| 25040 | 2732 | msedgewebview2.exe | utility/network.mojom.NetworkService | 43.5 | 13.4 | 8.1 | 0.33 |
| 22440 | 2732 | msedgewebview2.exe | utility/storage.mojom.StorageService | 20.3 | 7.4 | 2.8 | 0.05 |
| 24004 | 2732 | msedgewebview2.exe | crashpad-handler | 18.8 | 3.4 | 2.0 | 0.00 |
| | | **total** | | **914.7** | **484.7** | **265.9** | |

Per process, playing run 2 (title at the snapshot: "Bad Habits — Ed Sheeran"):

| PID | Parent | Process | Role | WS (MiB) | Private (MiB) | Private WS (MiB) | CPU since start (s) |
|---|---|---|---|---|---|---|---|
| 15152 | 27128 | limusic-app.exe | app (Rust + libmpv) | 91.2 | 50.9 | 33.5 | 0.88 |
| 25736 | 15348 | msedgewebview2.exe | gpu-process | 96.4 | 149.4 | 36.7 | 5.42 |
| 25496 | 15348 | msedgewebview2.exe | renderer | 176.3 | 105.5 | 94.4 | 2.70 |
| 15348 | 15152 | msedgewebview2.exe | browser | 119.3 | 35.6 | 26.3 | 0.84 |
| 6116 | 15348 | msedgewebview2.exe | utility/network.mojom.NetworkService | 42.9 | 12.9 | 7.8 | 0.08 |
| 24476 | 15348 | msedgewebview2.exe | utility/storage.mojom.StorageService | 20.3 | 7.5 | 2.8 | 0.05 |
| 3312 | 15348 | msedgewebview2.exe | crashpad-handler | 18.8 | 3.5 | 2.1 | 0.05 |
| | | **total** | | **565.1** | **365.3** | **203.7** | |

Per process, playing run 3 (title at the snapshot: "Shape of You — Ed Sheeran"):

| PID | Parent | Process | Role | WS (MiB) | Private (MiB) | Private WS (MiB) | CPU since start (s) |
|---|---|---|---|---|---|---|---|
| 12564 | 27128 | limusic-app.exe | app (Rust + libmpv) | 88.5 | 48.6 | 31.0 | 0.80 |
| 11180 | 19976 | msedgewebview2.exe | gpu-process | 98.2 | 159.9 | 39.1 | 6.53 |
| 26412 | 19976 | msedgewebview2.exe | renderer | 189.7 | 113.9 | 103.4 | 3.64 |
| 19976 | 12564 | msedgewebview2.exe | browser | 113.9 | 34.9 | 25.8 | 0.81 |
| 9192 | 19976 | msedgewebview2.exe | utility/network.mojom.NetworkService | 43.0 | 13.1 | 7.9 | 0.17 |
| 15352 | 19976 | msedgewebview2.exe | utility/storage.mojom.StorageService | 20.3 | 8.5 | 2.8 | 0.05 |
| 26452 | 19976 | msedgewebview2.exe | crashpad-handler | 18.8 | 3.5 | 2.0 | 0.03 |
| | | **total** | | **572.4** | **382.3** | **212.1** | |

### What the numbers say

- About **88% of idle RAM is WebView2**: renderer about 65 MiB private WS, browser about 27, GPU process about 31
  (its commit is 125 to 210 MiB, but most of that is not resident), network service about 8. The Rust process
  with libmpv loaded is about 19 MiB private WS, and still only 31 to 68 MiB while playing.
- Idle CPU is effectively zero: no timers firing in Rust, and WebView2 wakes a few times in 30 s.
- While playing, the WebView2 GPU process and renderer cost 3 to 18 CPU-s per 30 s, against about 1 CPU-s for
  the Rust/mpv process. That is the place to look for "no lag / low CPU" wins.
- In playing run 1, `limusic-app.exe` WS reached 371 MiB while its private WS was 68 MiB: those are shared image
  pages (the 126 MiB exe and the 112 MiB libmpv DLL), not leaked memory.

## Problems hit and how they were resolved

1. **The Bash tool collapsed `\\` into `\`** when writing `config.toml` with `printf` and with a quoted heredoc,
   which produced `rustflags = ["-L", "C:\dev\libmpv"]`, an invalid TOML escape. Rewrote the file with an editor
   and checked the bytes with `od -c`.
2. **`Enter-VsDevShell` prints mojibake** (cp866 shown as another code page). Decoded, it reads
   `"vswhere.exe" не является внутренней или внешней командой, исполняемой программой или пакетным файлом.`:
   VsDevCmd cannot find vswhere.exe on PATH. It is harmless: `dumpbin` and `lib` still resolve to
   `...\BuildTools\VC\Tools\MSVC\14.44.35207\bin\HostX64\x64\`.
3. **The newest shinchiro build fails the project's own import check.** `mpv-dev-x86_64-20261111-git-bcde6b93cc.7z`
   (sha256 `273c079b…8452`, verified against the GitHub asset digest) extracted fine, and `mpv.lib` built from it
   (206 exports). But the check from `windows-release.yml` reported `imports: 47; non-Windows: vulkan-1.dll`, which
   CI turns into `libmpv-2.dll imports DLLs that are not part of Windows: vulkan-1.dll` (#436: the app will not
   start on PCs without a GPU driver). Upstream ships the pinned 20260610 shinchiro DLL for exactly this reason,
   so `C:\dev\libmpv` was rebuilt from that pin (SHA-verified, 44 imports, all part of Windows). The baseline
   therefore uses the same libmpv that 1.5.0-rc.3 users run. The 20261111 extract was deleted.
4. **The Tauri CLI was pinned instead of `^2`** (a precaution; the failure was not reproduced).
   `windows-release.yml` pins `@tauri-apps/cli@2.11.5` because `^2` took 2.12.0, which "stopped exporting
   STATIC_VCRUNTIME=true, which the locked tauri-build 2.6.3 needs for the hybrid CRT link, so rquickjs-sys no
   longer linked on Windows". `Cargo.lock` has tauri 2.11.5, so `cargo install tauri-cli --version "=2.11.5" --locked`.
5. **MSI bundling fails on a prerelease version:**
   `Error failed to bundle project: 'optional pre-release identifier in app version must be numeric-only and cannot be greater than 65535 for msi target'`.
   The NSIS installer had already been built. CI builds `--bundles nsis` for RCs.
6. **NSIS only, then updater signing:**
   `Error A public key has been found, but no private key. Make sure to set 'TAURI_SIGNING_PRIVATE_KEY' environment variable.`
   (`createUpdaterArtifacts: true`). The installer is written before this error. For local builds use
   `--no-bundle`, or add `--config '{"bundle":{"createUpdaterArtifacts":false}}'`. No key was created.
7. **The Tauri CLI rewrites `src-tauri/Cargo.toml` with LF endings** on every build. Git shows
   `M src-tauri/Cargo.toml` with an empty diff plus `LF will be replaced by CRLF` (`core.autocrlf=true`).
   Restored with `git checkout -- src-tauri/Cargo.toml`; expect it after every `cargo tauri build`.
8. **The user's own Limusic 1.4.1 was running with the same identifier** (`com.limusic.desktop`). A stock build
   would hand its arguments to that instance through single-instance and exit; with `LIMUSIC_MULTI=1` it would
   open the same SQLite file and share the same WebView2 user-data folder, which would make our renderers
   children of the user's browser process and wreck the numbers. The `lib.rs` hint (pair `LIMUSIC_MULTI` with
   `APPDATA`) **does not work on Windows**: Tauri's paths come from `SHGetKnownFolderPath`, which ignores the
   environment variable. Checked: with `$env:APPDATA` overridden, `[Environment]::GetFolderPath('ApplicationData')`
   in a child process still returns `C:\Users\admin\AppData\Roaming`. Resolved by building the measured exe with
   `--config '{"identifier":"com.limusic.baseline"}'` (no source change, and nothing else in the code references
   the identifier). The user's app was not touched.
9. **`Process.MainWindowHandle` gave a false "visible after 147 ms".** The single-instance window
   (`class=com.limusic.baseline-sic`) and tao's `Tao Thread Event Target` are WS_VISIBLE 16x16 top-level windows
   created at startup. Resolved by enumerating top-level windows (`EnumWindows`) and waiting for the
   `Tauri Window` class.
10. **Closing goes to the tray by default**, so WM_CLOSE only hides the window. Resolved by seeding
    `close_to_tray=false` (plus `volume=0`) into the test profile after a force-killed first launch.
11. **`libmpv-2.dll` is not copied into `target\release`.** It is only a bundle resource, so the bare exe cannot
    start from there. Copied it next to the exe.
12. **Unauthenticated playback auto-advances.** "Shape of You" (4:24) changed to the next radio track after
    about 40 s. The default log has no warning or error, and neither does `RUST_LOG=debug`: only
    `stream url cache hit` and `gapless lookahead primed index=N`. Not investigated (out of scope). Possibly the
    stream is cut short in a signed-out session. The playing numbers therefore include track changes.
13. **One trial playback run was discarded.** The app received `player: seek to=28.0` and `seek to=96.0`, then
    closed with code 0 about 10 s after launch, with nothing from the script. It was almost certainly someone
    using the window, which comes to the foreground on every launch. The 3 reported runs had no such events.
14. **Scratchpad collision with a sibling agent.** The first `cargo test` log also contained
    `Compiling topify-app v1.5.0-rc.3 (C:\files\programing\Topify\src-tauri)`: another agent wrote to the same
    file name in the same session scratchpad. Re-ran into a uniquely named directory; the results above come from
    that clean run, which had only `limusic-app` crates.

## Machine-specific state that later builds depend on

- `C:\dev\libmpv\` holds `libmpv-2.dll` (CI pin 20260610, sha256 `5c876d79…bafa`), `mpv.def`, `mpv.lib`, `mpv.exp`.
- `%USERPROFILE%\.cargo\config.toml`, exactly:
  ```toml
  [build]
  rustflags = ["-L", "C:\\dev\\libmpv"]
  ```
  It applies to every cargo build on this machine and is ignored whenever `RUSTFLAGS` is set in the environment.
  If you set `RUSTFLAGS` (for rust-lld, say), include `-L native=C:\dev\libmpv` in it.
- `%USERPROFILE%\.cargo\bin` (rustup, cargo, rustc, cargo-tauri 2.11.5) is on the user `Path`, added by rustup-init.
- `libmpv-2.dll` copied into `Topify-baseline\src-tauri\` (gitignored, needed by the bundler) and
  `Topify-baseline\target\release\` (needed to run the bare exe). Topify needs the same two copies.
- Rust tests on Windows need `C:\dev\libmpv` on `PATH`, because the test exes import `libmpv-2.dll` at load.
- `dumpbin` and `lib` come from `C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools` (vswhere + `Enter-VsDevShell`).
- **`Topify-baseline\target\release\limusic-app.exe` is the `com.limusic.baseline` build**, not the stock
  identifier. `target\release\bundle\nsis\limusic_1.5.0-rc.3_x64-setup.exe` is the stock `com.limusic.desktop`
  build. Do not run that installer on this machine: it would upgrade the user's installed Limusic 1.4.1.
- The measurement profile is `%APPDATA%\com.limusic.baseline` and `%LOCALAPPDATA%\com.limusic.baseline`
  (`close_to_tray=false`, `volume=0`, a radio queue from the playing runs). Keep it to repeat the protocol, or
  delete it to start from scratch.
- To compare like with like, measure Topify with its own identifier (no clash with the user's Limusic), the same
  libmpv, and the script below.

## Appendix: measurement scripts

The scripts lived in the session scratchpad, which is temporary, so they are copied here verbatim. Put both
files in one directory, and dot-source `Win32Windows.ps1` from `measure.ps1`. Usage:
`powershell -NoProfile -ExecutionPolicy Bypass -File measure.ps1 -Exe <exe> -Runs 3 -Label idle -OutJson idle.json`
and `... -Label playing -Link "https://music.youtube.com/watch?v=JGwWNGJdvx8"`. For Topify, change
`com.limusic.baseline` in the log-copy line to Topify's identifier.

<details><summary><code>Win32Windows.ps1</code></summary>

```powershell
if (-not ([System.Management.Automation.PSTypeName]'WinEnum').Type) {
Add-Type @"
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class WinEnum {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr h, uint cmd);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr h, int attr, out int v, int size);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  public static List<string> List(uint target) {
    var res = new List<string>();
    EnumWindows((h, l) => {
      uint pid; GetWindowThreadProcessId(h, out pid);
      if (pid != target) return true;
      var t = new StringBuilder(256); GetWindowText(h, t, 256);
      var c = new StringBuilder(256); GetClassName(h, c, 256);
      RECT r; GetWindowRect(h, out r);
      int cloaked = 0; DwmGetWindowAttribute(h, 14, out cloaked, 4);
      res.Add(String.Format("{0} vis={1} cloaked={2} owner={3} class={4} title='{5}' rect={6}x{7}",
        h, IsWindowVisible(h), cloaked, GetWindow(h, 4), c, t, r.R - r.L, r.B - r.T));
      return true;
    }, IntPtr.Zero);
    return res;
  }
}
"@
}
```

</details>

<details><summary><code>measure.ps1</code></summary>

```powershell
param(
  [Parameter(Mandatory = $true)][string]$Exe,
  [int]$Runs = 3,
  [string]$Label = "idle",
  [string]$Link = "",
  [int]$SettleSec = 30,
  [int]$CpuSec = 30,
  [string]$OutJson = "",
  [string]$LogCopyDir = ""
)
$ErrorActionPreference = "Stop"
$cores = [Environment]::ProcessorCount
. (Join-Path $PSScriptRoot 'Win32Windows.ps1')

function Get-Tree([int]$RootPid) {
  $all = Get-CimInstance Win32_Process
  $byParent = @{}
  foreach ($p in $all) {
    $k = [int]$p.ParentProcessId
    if (-not $byParent.ContainsKey($k)) { $byParent[$k] = @() }
    $byParent[$k] += $p
  }
  $root = $all | Where-Object { $_.ProcessId -eq $RootPid }
  if (-not $root) { return @() }
  $out = @($root)
  $queue = New-Object System.Collections.Queue
  $queue.Enqueue($root)
  while ($queue.Count -gt 0) {
    $cur = $queue.Dequeue()
    foreach ($c in @($byParent[[int]$cur.ProcessId])) {
      if ($null -eq $c) { continue }
      # guard against PID reuse: a child cannot predate its parent
      if ($c.CreationDate -lt $cur.CreationDate) { continue }
      $out += $c
      $queue.Enqueue($c)
    }
  }
  return $out
}

function Get-Snapshot([int]$RootPid) {
  $tree = Get-Tree $RootPid
  $ids = $tree | ForEach-Object { [int]$_.ProcessId }
  $pws = @{}
  if ($ids.Count -gt 0) {
    $filter = ($ids | ForEach-Object { "IDProcess=$_" }) -join " OR "
    Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Filter $filter |
      ForEach-Object { $pws[[int]$_.IDProcess] = [int64]$_.WorkingSetPrivate }
  }
  $rows = foreach ($t in $tree) {
    $gp = Get-Process -Id $t.ProcessId -ErrorAction SilentlyContinue
    if (-not $gp) { continue }
    $role = ""
    if ($t.CommandLine -match '--type=([\w-]+)') { $role = $Matches[1] }
    if ($t.CommandLine -match '--utility-sub-type=([\w.]+)') { $role = "$role/$($Matches[1])" }
    [pscustomobject]@{
      Pid        = [int]$t.ProcessId
      Parent     = [int]$t.ParentProcessId
      Name       = $t.Name
      Role       = $role
      WS         = [int64]$gp.WorkingSet64
      Private    = [int64]$gp.PrivateMemorySize64
      PrivateWS  = $pws[[int]$t.ProcessId]
      CpuSec     = $gp.TotalProcessorTime.TotalSeconds
    }
  }
  return @($rows)
}

function Get-MainTitle([int]$ProcId, [int64]$Handle) {
  $line = [WinEnum]::List([uint32]$ProcId) | Where-Object { $_ -like "$Handle *" } | Select-Object -First 1
  if ($line -match "title='(.*)' rect=") { return $Matches[1] }
  return ""
}

$exePath = (Resolve-Path $Exe).Path
$results = @()
for ($i = 1; $i -le $Runs; $i++) {
  $running = Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -eq $exePath }
  if ($running) { throw "app already running (pid $($running.ProcessId)); refusing to start another" }

  $sw = [System.Diagnostics.Stopwatch]::StartNew()
  if ($Link) { $p = Start-Process -FilePath $exePath -ArgumentList "`"$Link`"" -PassThru }
  else { $p = Start-Process -FilePath $exePath -PassThru }
  $visibleMs = $null
  $hMain = $null
  while ($sw.Elapsed.TotalSeconds -lt 90) {
    $p.Refresh()
    if ($p.HasExited) { throw "app exited during startup with code $($p.ExitCode)" }
    # Process.MainWindowHandle is not usable: the single-instance (*-sic) and tao event-target
    # helper windows are WS_VISIBLE 16x16 windows created at startup. Wait for the real main
    # "Tauri Window" (shown by show_main after the UI mounts).
    $main = @([WinEnum]::List([uint32]$p.Id) | Where-Object { $_ -match 'vis=True cloaked=0 owner=0 class=Tauri Window ' -and $_ -match 'rect=\d{3,}x\d{3,}' })
    if ($main.Count -gt 0) { $visibleMs = $sw.ElapsedMilliseconds; $hMain = [int64]($main[0] -split ' ')[0]; break }
    Start-Sleep -Milliseconds 15
  }
  if ($null -eq $visibleMs) { throw "main window not visible after 90 s" }

  Start-Sleep -Seconds $SettleSec
  $p.Refresh()
  $title = Get-MainTitle $p.Id $hMain
  $snap1 = Get-Snapshot $p.Id
  $t1 = Get-Date
  Start-Sleep -Seconds $CpuSec
  $snap2 = Get-Snapshot $p.Id
  $elapsed = ((Get-Date) - $t1).TotalSeconds

  $prev = @{}; foreach ($r in $snap1) { $prev[$r.Pid] = $r.CpuSec }
  $cpuDelta = 0.0
  $perPid = @()
  foreach ($r in $snap2) {
    if ($prev.ContainsKey($r.Pid)) { $d = $r.CpuSec - $prev[$r.Pid] } else { $d = $r.CpuSec }
    $cpuDelta += $d
    $perPid += ("{0}:{1}={2:N3}s" -f $r.Pid, $r.Role, $d)
  }
  Write-Host ("  cpu deltas: " + ($perPid -join '  '))
  $p.Refresh()
  $title2 = Get-MainTitle $p.Id $hMain

  # clean close: WM_CLOSE to the main window (close_to_tray=false in this profile => app.exit(0))
  $treeIds = $snap2 | ForEach-Object { $_.Pid }
  [void][WinEnum]::PostMessage([IntPtr]$hMain, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
  $closed = $p.WaitForExit(30000)
  $deadline = (Get-Date).AddSeconds(30)
  do {
    $left = @($treeIds | Where-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue })
    if ($left.Count -eq 0) { break }
    Start-Sleep -Milliseconds 250
  } while ((Get-Date) -lt $deadline)
  $exitCode = $null
  if ($closed) { $exitCode = $p.ExitCode }
  else { Stop-Process -Id $p.Id -Force }

  $res = [pscustomobject]@{
    Run          = $i
    Label        = $Label
    VisibleMs    = $visibleMs
    TitleAtMem   = $title
    TitleAtEnd   = $title2
    Procs        = $snap1
    TotalWS      = ($snap1 | Measure-Object WS -Sum).Sum
    TotalPrivate = ($snap1 | Measure-Object Private -Sum).Sum
    TotalPrivWS  = ($snap1 | Measure-Object PrivateWS -Sum).Sum
    WvWS         = ($snap1 | Where-Object Name -eq 'msedgewebview2.exe' | Measure-Object WS -Sum).Sum
    WvPrivate    = ($snap1 | Where-Object Name -eq 'msedgewebview2.exe' | Measure-Object Private -Sum).Sum
    WvPrivWS     = ($snap1 | Where-Object Name -eq 'msedgewebview2.exe' | Measure-Object PrivateWS -Sum).Sum
    ProcCount    = $snap1.Count
    ProcCount2   = $snap2.Count
    CpuSecDelta  = [math]::Round($cpuDelta, 3)
    CpuWindowSec = [math]::Round($elapsed, 2)
    CpuPctOneCore = [math]::Round(100 * $cpuDelta / $elapsed, 2)
    CpuPctMachine = [math]::Round(100 * $cpuDelta / $elapsed / $cores, 3)
    CleanExit    = $closed
    ExitCode     = $exitCode
    LeftoverPids = $left.Count
  }
  $results += $res
  if ($LogCopyDir) {
    Copy-Item "$env:APPDATA\com.limusic.baseline\limusic.log" (Join-Path $LogCopyDir "limusic-$Label-$i.log") -ErrorAction SilentlyContinue
  }
  $mb = 1MB
  Write-Host ("[{0} run {1}] visible={2}ms procs={3} WS={4:N1}MB Private={5:N1}MB PrivWS={6:N1}MB (webview WS={7:N1} Priv={8:N1} PrivWS={9:N1}) CPU={10}s/{11}s ({12}% of 1 core) cleanExit={13} code={14} leftover={15} title='{16}'" -f `
      $Label, $i, $visibleMs, $res.ProcCount, ($res.TotalWS / $mb), ($res.TotalPrivate / $mb), ($res.TotalPrivWS / $mb), ($res.WvWS / $mb), ($res.WvPrivate / $mb), ($res.WvPrivWS / $mb), $res.CpuSecDelta, $res.CpuWindowSec, $res.CpuPctOneCore, $closed, $exitCode, $left.Count, $title2)
  $snap1 | Sort-Object Name, Pid | Format-Table Pid, Parent, Name, Role, @{n='WS_MB';e={[math]::Round($_.WS/$mb,1)}}, @{n='Priv_MB';e={[math]::Round($_.Private/$mb,1)}}, @{n='PrivWS_MB';e={[math]::Round($_.PrivateWS/$mb,1)}}, @{n='CPU_s';e={[math]::Round($_.CpuSec,2)}} -AutoSize | Out-String -Width 200 | Write-Host
  Start-Sleep -Seconds 5
}
if ($OutJson) { $results | ConvertTo-Json -Depth 5 | Set-Content -Path $OutJson -Encoding utf8 }
```

</details>

The profile seeding, run once after the first launch had created `limusic.sqlite` (Python's `sqlite3`):

```python
import sqlite3, sys
conn = sqlite3.connect(sys.argv[1], timeout=10)   # %APPDATA%\<identifier>\limusic.sqlite
with conn:
    for key, value in (("close_to_tray", "false"), ("volume", "0")):
        conn.execute("INSERT INTO settings(key, value) VALUES(?, ?) "
                     "ON CONFLICT(key) DO UPDATE SET value = excluded.value", (key, value))
```
