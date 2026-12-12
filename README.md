<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/readme/header-dark.png">
  <img alt="Topify" src="assets/readme/header-light.png" width="440">
</picture>

### YouTube Music, made for your desktop.

Native and light: Rust and Tauri, no Electron, no ads in your music.

**[Download](https://github.com/kreskon/Topify/releases/latest)** &nbsp;·&nbsp; [Website](https://topify.kreskon.com/) &nbsp;·&nbsp; [What's new](https://github.com/kreskon/Topify/releases)

[![Release](https://img.shields.io/github/v/release/kreskon/Topify?style=flat-square&label=release&color=ff54a5)](https://github.com/kreskon/Topify/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/kreskon/Topify/total?style=flat-square&color=2a2730)](https://github.com/kreskon/Topify/releases)
[![Platforms](https://img.shields.io/badge/Windows%20%C2%B7%20Linux%20%C2%B7%20macOS-2a2730?style=flat-square)](#download)
[![License](https://img.shields.io/github/license/kreskon/Topify?style=flat-square&color=2a2730)](LICENSE)

<br>

<img alt="Topify playing a song, with its lyrics synced line by line" src="assets/readme/player.png" width="920">

</div>

<br>

<table>
<tr>
<td width="33%" valign="top">

### Listening

Gapless playback with loudness normalization. Radio and automix keep the queue going.
Music videos, live radio, podcasts, and your own local files. Tempo, pitch and reverb.

</td>
<td width="33%" valign="top">

### Lyrics & karaoke

Synced lyrics from eight sources, word by word where they have it, with translations.
Karaoke takes the vocals out on your own computer.

</td>
<td width="33%" valign="top">

### Your library

Sign in with one account or several. Playlists, likes, albums, artists and uploads,
your history, and listening stats counted on your device.

</td>
</tr>
<tr>
<td valign="top">

### On your desktop

Mini player, fullscreen theater mode, tray icon and media keys. `Ctrl+K` to search,
`Ctrl+H` for every shortcut. Updates itself.

</td>
<td valign="top">

### Make it yours

Nine themes, light and dark, colors from the playing cover or your wallpaper, your own
accent, fonts and app icon. 33 languages.

</td>
<td valign="top">

### Connected

Last.fm and ListenBrainz scrobbling, and Discord Rich Presence with the cover and a
progress bar.

</td>
</tr>
</table>

<div align="center">

<img alt="Search, in light mode" src="assets/readme/search-light.png" width="32%">&nbsp;
<img alt="The nine themes in Settings" src="assets/readme/themes.png" width="32%">&nbsp;
<img alt="The player in the City Pop theme" src="assets/readme/city-pop.png" width="32%">

<sub>Search in light mode &nbsp;·&nbsp; Nine themes &nbsp;·&nbsp; City Pop</sub>

</div>

## Download

| Platform | File | Notes |
|---|---|---|
| Windows | `-setup.exe` | Updates itself |
| Windows | `.msi` | Plain installer, no auto-update |
| Linux | `.AppImage` | Updates itself, libmpv included. Needs glibc 2.39+ (Ubuntu 24.04+, Debian 13+, Fedora 40+) |
| Ubuntu / Debian | `.deb` | Ubuntu 24.04+ or Debian 13+; apt pulls in libmpv and webkit2gtk. No auto-update |
| Fedora / RHEL | `.rpm` | Needs `mpv-libs` (`sudo dnf install mpv-libs`). No auto-update |
| macOS 15+ (Apple Silicon) | `.dmg` | Updates itself. Unsigned: the first launch needs `xattr -dr com.apple.quarantine /Applications/topify.app` |
| macOS (Intel) | — | Build from source, see [docs/BUILD-PLATFORMS.md](docs/BUILD-PLATFORMS.md) |

Every release is listed on the [releases page](https://github.com/kreskon/Topify/releases), numbered by
[Semantic Versioning](docs/VERSIONING.md).

## Themes

Default, Lo-fi, Nocturne, City Pop, Vinyl, Ambient, Acoustic, AMOLED and Material You, each in light
and dark. Pick one in **Settings ▸ Themes**, then change the accent, the background tint, the corner
radius or the fonts on top of it. The interface fonts on offer all cover Cyrillic: Onest (the default),
Inter, Open Sans, Montserrat, Nunito, IBM Plex Sans, Roboto Condensed, Exo 2 and JetBrains Mono.

## Lyrics

Open them with the microphone in the player bar. Eight sources are asked in order: Unison, LyricsPlus,
[Lrc.Red](https://lrc.red), [LRCLIB](https://lrclib.net), YouTube Music's own, then Netease, QQ Music and Kugou.
Synced lyrics beat plain text, and matching goes by the track's exact length, so the right cut of a song
gets the right timing. Reorder the sources or switch them off in **Settings ▸ Playback ▸ Lyrics sources**;
to try another source for one song, click its name under the lyrics.

## Karaoke

Karaoke removes the vocals right on your computer, with models from
[Ultimate Vocal Remover](https://github.com/Anjok07/ultimatevocalremovergui). Nothing is uploaded. Turn it
on with the switch under the lyrics: Topify asks before downloading a model (Light, Balanced or Best), then
prepares the playing song and the next two in the background. Light and Balanced keep up on a processor;
Best wants a graphics card (DirectML on Windows, Vulkan on Linux, CoreML on Apple Silicon). It is still
marked experimental.

## Scrobbling & Discord

- **Last.fm**: click the Last.fm mark in the title bar and approve Topify in your browser. Tracks scrobble
  at the halfway point or after four minutes, Last.fm's own rule.
- **ListenBrainz**: paste your token from [listenbrainz.org/settings](https://listenbrainz.org/settings/)
  in **Settings ▸ Scrobbling**.
- **Discord**: click the Discord mark. Your status shows the track, the cover and a progress bar, and goes
  away when you pause.

## Something not working?

If Device Link, Listen Together or anything else that goes through Topify's own servers stops working,
check [status.kreskon.com](https://status.kreskon.com/) first: it shows whether they are up. The same link
is in **Settings ▸ About ▸ Service status**. If everything there is green, open an issue.

## Build from source

Fedora:

```bash
sudo dnf install mpv-libs mpv-libs-devel webkit2gtk4.1-devel \
  gcc gcc-c++ make openssl-devel librsvg2-devel
cd ui && pnpm install && cd ..
cargo tauri build --no-bundle
```

Windows and macOS: [docs/BUILD-PLATFORMS.md](docs/BUILD-PLATFORMS.md). Last.fm needs your own API key in
`src-tauri/lastfm.keys` (`TOPIFY_LASTFM_API_KEY=…` and `TOPIFY_LASTFM_API_SECRET=…`), or at runtime the same two
names in the environment or in a `lastfm.keys` in the app's config directory; without them the rest builds and runs. Translations live in `ui/src/lib/locales/`, see [CONTRIBUTING.md](CONTRIBUTING.md#translations).

## How it works

- A Rust crate speaks YouTube's InnerTube API as several official clients and falls back between them.
- The obfuscated JavaScript that guards stream URLs runs where it expects to, in a hidden webview, never
  near the interface.
- Audio plays through libmpv: gapless, cached on disk, normalized by YouTube's own loudness data.
- The interface is a SvelteKit app that only talks to the Rust core, never to YouTube.

## License

[GPL-3.0](LICENSE). Topify is based on [Limusic](https://github.com/SimoHypers/limusic) by SimoHypers and
its contributors (GPL-3.0). The karaoke models, ONNX Runtime and DirectML, the icons, the fonts and the
theme palettes come from the projects listed in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

Topify is not affiliated with, endorsed by, or associated with YouTube or Google. All trademarks belong to
their owners.
