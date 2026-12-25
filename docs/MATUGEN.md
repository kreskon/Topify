# Wallpaper palettes: Matugen, wallust and pywal

> **Not in Topify 2.0 yet.** Wallpaper palettes worked in 1.x; the new app does not read the file. It is
> on the list in [`native/PARITY.md`](../native/PARITY.md) (Appearance: matugen). The rest of this page
> describes 1.x, and the templates stay here for when it is back.

Wallpaper palette support is **opt-in**. Topify never reads or watches the palette file unless
the **Wallpaper palette** switch under Settings ▸ Appearance is on.

## What it does

While enabled, Topify injects the CSS in `matugen.css` as a stylesheet and adds the
`matugen-theme` class to `<html>`. The palette then owns the application's color tokens, accent
included: the accent picker and "Adapt colors to artwork" are switched off while it's on. When
your tool regenerates `matugen.css` after a wallpaper change, Topify reloads it live.

Topify doesn't care what wrote the file. Templates for three tools ship in this folder:

| Tool | Template | Light and dark |
|---|---|---|
| [Matugen](https://github.com/InioX/matugen) | [`matugen-template.css`](matugen-template.css) | Both schemes, follows Topify's mode |
| [wallust](https://codeberg.org/explosion-mental/wallust) | [`wallust-template.css`](wallust-template.css) | One palette, used in both modes |
| [pywal16](https://github.com/eylles/pywal16) | [`pywal-template.css`](pywal-template.css) | One palette, used in both modes |

wallust and pywal make one palette, dark or light. Keep Topify's own light/dark setting the same
as the palette's: a few controls (button hovers, inputs) take their tint from Topify's mode, not
from the palette, and look slightly off when the two disagree.

## Expected CSS path

Topify reads `topify/matugen.css` from the system config directory:

- Linux: `~/.config/topify/matugen.css`
- Windows: `%APPDATA%\topify\matugen.css`
- macOS: `~/Library/Application Support/topify/matugen.css`

The file keeps the name `matugen.css` whichever tool writes it.

## Configure Matugen

1. Copy [`matugen-template.css`](matugen-template.css) into your Matugen templates directory
   as `topify.css`.
2. Add a template entry to your Matugen config, for example:

```toml
[templates.topify]
input_path = "~/.config/matugen/templates/topify.css"
output_path = "~/.config/topify/matugen.css"
```

Adjust `input_path` to match your setup; `output_path` must be the path above for your system.

3. Run Matugen against an image:

```sh
matugen image /path/to/wallpaper.png
```

Or otherwise regenerate after changing wallpaper.

## Configure wallust

1. Copy [`wallust-template.css`](wallust-template.css) into `~/.config/wallust/templates/` as
   `topify.css`.
2. Add it to the `[templates]` table in `~/.config/wallust/wallust.toml`:

```toml
[templates]
topify = { template = "topify.css", target = "~/.config/topify/matugen.css" }
```

3. Run wallust against an image: `wallust run /path/to/wallpaper.png`.

The template picks `color12` as the accent on dark palettes and `color4` on light ones. If the
accent still comes out too dark to read, turn on `check_contrast = true` in `wallust.toml`.

## Configure pywal

The template is written for [pywal16](https://github.com/eylles/pywal16), the maintained fork.

1. Copy [`pywal-template.css`](pywal-template.css) into `~/.config/wal/templates/` as
   `topify.css`.
2. Run pywal once (`wal -i /path/to/wallpaper.png`), which writes `~/.cache/wal/topify.css`.
3. pywal writes its templates into its cache directory, so link Topify's path to that file:

```sh
mkdir -p ~/.config/topify
ln -sf ~/.cache/wal/topify.css ~/.config/topify/matugen.css
```

Topify follows the link, so every later `wal` run reloads the palette live. Create the link
before turning the switch on, or turn it off and on again afterwards.

pywal's light schemes (`wal -l`) keep the wallpaper's colors as they are, so on a pale wallpaper
the accent can be hard to read. That is the same palette your terminal gets; a darker wallpaper
or a dark scheme avoids it.

## Enable in Topify

Open Settings ▸ Appearance and turn **Wallpaper palette** on. Topify starts its file watcher and loads
the generated palette. With the switch off (the default), no watcher starts and the
`topify/matugen.css` file is not read or created.

## Disable

Turn **Wallpaper palette** off. Topify stops the watcher, removes the injected stylesheet and restores
the normal theme, including your own accent. Your template and generated CSS file are not
deleted.

## Troubleshooting

- **No colors change:** verify your tool wrote `matugen.css` at the expected path (for pywal,
  that the link points at `~/.cache/wal/topify.css`), and that the file contains
  `html.matugen-theme` selectors.
- **Invalid template syntax:** run the tool by hand (`matugen image <file>`, `wallust run <file>`
  or `wal -i <file>`) and read its errors.
- **Watcher not updating:** make sure the tool writes (not just prints) the file, then turn
  **Wallpaper palette** off and on again.
