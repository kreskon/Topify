# Third-party notices: karaoke

Topify itself is GPL-3.0 ([LICENSE](LICENSE)). The karaoke feature (vocal removal) uses the
components below. The models, ONNX Runtime and DirectML are not part of the app’s executable or installer:
they are downloaded only when the user agrees, on every platform. The only files of this feature in the
Windows installer are the Microsoft Visual C++ runtime DLLs described at the end. Their
full licence and notice texts are stored with them: on Windows in `<app data dir>\runtime\onnxruntime-1.24.4\licenses\`,
on Linux/macOS next to the library in `<app data dir>/runtime/onnxruntime-1.24.4/`.

## UVR MDX-Net models (vocal removal)

- Three models from the same source, selectable in Settings → Karaoke: **UVR-MDX-NET-Inst_HQ_3**
  (Best), **UVR-MDX-NET-Inst_Main** (Balanced) and **UVR_MDXNET_3_9662** (Light).
- From [Ultimate Vocal Remover](https://github.com/Anjok07/ultimatevocalremovergui) by Anjok07 and
  aufr33. UVR is MIT-licensed; its README asks developers who use its models to "honor the MIT
  license by providing credit to UVR and its developers", which this notice, the download dialog
  and Settings → Karaoke do.
- Each model is downloaded from its official source, the `all_public_uvr_models` release of
  [TRvlvr/model_repo](https://github.com/TRvlvr/model_repo), only when the user asks for it, and
  checked against a pinned size and SHA-256 (`crates/karaoke/src/models.rs`).

## ONNX Runtime 1.24.4

- © Microsoft Corporation, MIT License. On Windows, `onnxruntime.dll` from the NuGet package
  `Microsoft.ML.OnnxRuntime.DirectML` 1.24.4, downloaded from the official NuGet feed (pinned size and SHA-256),
  unmodified. On Linux and macOS, downloaded on first use from the official Microsoft release archive
  (pinned size and SHA-256), extracting the unmodified shared library alongside its LICENSE, ThirdPartyNotices.txt,
  and Privacy.md. The [`ort`](https://github.com/pykeio/ort) crate (MIT OR Apache-2.0) is used only as
  the Rust binding.
- Licence and third-party notices: on Windows, `licenses\onnxruntime-LICENSE.txt` and
  `licenses\onnxruntime-ThirdPartyNotices.txt`. On Linux and macOS, stored as LICENSE and ThirdPartyNotices.txt
  in `<app data dir>/runtime/onnxruntime-1.24.4/`.

## Microsoft DirectML 1.15.4 (Windows)

- `DirectML.dll` from the NuGet package `Microsoft.AI.DirectML` 1.15.4, unmodified (pinned SHA-256),
  downloaded on the user's computer from the official NuGet feed at the user's request (only that one
  file is fetched from the package, using HTTP Range requests), under the Microsoft Software License
  Terms for DirectML (`licenses\DirectML-LICENSE.txt`, `licenses\DirectML-LICENSE-CODE.txt`,
  `licenses\DirectML-ThirdPartyNotices.txt`).
- Those terms state: "The software may collect information about you and your use of the software,
  and send that to Microsoft." DirectML is only loaded when karaoke runs on a graphics card; the
  download dialog says so.

## ONNX Runtime WebGPU execution provider (Linux)

- The package `onnxruntime-ep-webgpu` 0.5.0 (the same binary as NuGet `Microsoft.ML.OnnxRuntime.EP.WebGpu` 0.5.0), MIT license, downloaded on the user's computer from files.pythonhosted.org with a pinned size and SHA-256, unmodified.
- Loaded only when karaoke runs on the graphics card.

## Microsoft Visual C++ Redistributable (Windows)

- Topify ships four Microsoft Visual C++ runtime DLLs in the Windows installer, in the `vcruntime` folder next to the app: vcruntime140.dll, vcruntime140_1.dll, msvcp140.dll and msvcp140_1.dll (under 1 MB in total, version 14.44 or newer), unmodified, copied from the Visual Studio redistributable folder that Microsoft's licence terms allow applications to redistribute. `onnxruntime.dll` needs them. They are only loaded when karaoke is turned on; the loader refuses a copy older than 14.44, and if the folder is missing it uses the system's copy instead (the Microsoft Visual C++ Redistributable 14.44 or newer), showing a message with Microsoft's download link when that is missing or older.

# Third-party notices: icons

The UI's icons are part of its web assets, which are built into the app's executable.

## Lucide

- Nearly every icon in the UI comes from [Lucide](https://lucide.dev), the npm package `@lucide/svelte` 1.83.0,
  under the ISC License. The Lucide icons derived from Feather are also under Feather's MIT License, © 2013-present
  Cole Bemis. The app's own `DynamicShuffle` and `Suggested` (`ui/src/lib/icons/local/`) are built from the path
  data of Lucide's Shuffle and Sparkle.
- The package's LICENSE, verbatim:

```text
ISC License

Copyright (c) 2026 Lucide Icons and Contributors

Permission to use, copy, modify, and/or distribute this software for any
purpose with or without fee is hereby granted, provided that the above
copyright notice and this permission notice appear in all copies.

THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR
ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN
ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF
OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.

---

The following Lucide icons are derived from the Feather project:

airplay, alert-circle, alert-octagon, alert-triangle, aperture, arrow-down-circle, arrow-down-left, arrow-down-right, arrow-down, arrow-left-circle, arrow-left, arrow-right-circle, arrow-right, arrow-up-circle, arrow-up-left, arrow-up-right, arrow-up, at-sign, calendar, cast, check, chevron-down, chevron-left, chevron-right, chevron-up, chevrons-down, chevrons-left, chevrons-right, chevrons-up, circle, clipboard, clock, code, columns, command, compass, corner-down-left, corner-down-right, corner-left-down, corner-left-up, corner-right-down, corner-right-up, corner-up-left, corner-up-right, crosshair, database, divide-circle, divide-square, dollar-sign, download, external-link, feather, frown, hash, headphones, help-circle, info, italic, key, layout, life-buoy, link-2, link, loader, lock, log-in, log-out, maximize, meh, minimize, minimize-2, minus-circle, minus-square, minus, monitor, moon, more-horizontal, more-vertical, move, music, navigation-2, navigation, octagon, pause-circle, percent, plus-circle, plus-square, plus, power, radio, rss, search, server, share, shopping-bag, sidebar, smartphone, smile, square, table-2, tablet, target, terminal, trash-2, trash, triangle, tv, type, upload, x-circle, x-octagon, x-square, x, zoom-in, zoom-out

The MIT License (MIT) (for the icons listed above)

Copyright (c) 2013-present Cole Bemis

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Hugeicons free icons (three icons)

- The two 15-second skip icons, `ui/src/lib/icons/local/GoBackward15.svelte` and `GoForward15.svelte`, and the
  follow icon on an artist card, `ui/src/lib/icons/local/UserLove.svelte`, use the path data of
  `GoBackward15SecIcon`, `GoForward15SecIcon` and `UserLove02Icon` from the npm package `@hugeicons/core-free-icons`
  4.3.5 ([Hugeicons](https://github.com/hugeicons/hugeicons)), under the MIT License. No other Hugeicons icon or
  code is in the app.
- The package's LICENSE.md, verbatim:

```text
MIT License

Copyright (c) 2025 Hugeicons

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Simple Icons

- The Discord, Last.fm, Spotify and YouTube logos (`ui/src/lib/icons/brands/`) use path data from [Simple Icons](https://github.com/simple-icons/simple-icons) 16.39.0, under CC0 1.0, which asks for no notice; the logos themselves are their owners' trademarks.

# Third-party notices: fonts and colour themes

## Fonts

- The interface fonts bundled with the app, unmodified, from the [Fontsource](https://fontsource.org)
  packages: Onest, Inter, Open Sans, Montserrat, Nunito, IBM Plex Sans, Roboto Condensed, Exo 2,
  JetBrains Mono, Google Sans and Syne. Each is under the
  [SIL Open Font License 1.1](https://openfontlicense.org), © its authors as named in the font files.

## Colour themes

- The Lo-fi, Nocturne, City Pop, Vinyl, Ambient and Acoustic themes take their colours from open
  palettes. Some in-between shades are mixed from them, and some accent and text colours are darkened
  in light mode for contrast (`ui/src/routes/layout.css`).
  - Lo-fi: [Catppuccin](https://github.com/catppuccin/catppuccin) Latte and Mocha, MIT.
  - Nocturne: [Dracula](https://github.com/dracula/dracula-theme) and its light Alucard, MIT.
  - City Pop: [Tokyo Night](https://github.com/enkia/tokyo-night-vscode-theme), MIT; the light
    variant from the Day style of [tokyonight.nvim](https://github.com/folke/tokyonight.nvim), Apache-2.0.
  - Vinyl: [Gruvbox](https://github.com/morhetz/gruvbox), MIT/X11.
  - Ambient: [Nord](https://github.com/nordtheme/nord), MIT.
  - Acoustic: [Everforest](https://github.com/sainnhe/everforest), MIT.
