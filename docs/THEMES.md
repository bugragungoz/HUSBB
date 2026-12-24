# Themes

HUSBB has 33 themes, chosen in *Settings > Appearance* or with Ctrl+K. Figures and exported images
follow the theme of the window, or have one of their own.

The colours come from one gallery that HUSBB shares with its sister programs; `src/ui/themes.rs`
has them as a table. Where two traces of a theme looked too much alike, above all to a colour-blind
reader, they are moved a little apart, so these are not exactly the colours of the originals.

## HUSBB

| Theme | Name for `--set theme=` | |
|---|---|---|
| Bugra | `bugra` | Warm black, one green accent, pill controls. |
| Bugra light | `bugra-light` | Warm paper, dark ink, a white screen for printing. |
| Lab | `lab` | Slate panes on deep blue, channel cards, system font. |
| Hantek | `hantek` | The DSO2D15's own look: black, yellow, green, cyan. |
| Graphite | `graphite` | Neutral greys, a blue accent, square controls. |
| Midnight | `midnight` | Deep navy with a teal accent. |
| Paper | `paper` | Cool white with a blue accent, made for print. |

The gallery calls Hantek `scope`; that name works too.

## With a design

These bring corners, a frame and in part a typeface of their own.

| Theme | Name for `--set theme=` | |
|---|---|---|
| Tonal purple | `tonal-mor` | Material 3 cards: tones in place of lines, large round corners. |
| Tonal light | `tonal-mor-acik` | The same Material 3 cards by day. |
| Tonal green | `tonal-yesil` | Material 3 cards in colours made from the Bugra green. |
| Peach | `seftali` | A black terminal with a peach accent; flat, square, one typeface. |
| Bronze | `tunc` | Gold on midnight blue in a double bronze frame. |
| Synthwave '84 | `synthwave-84` | Purple night, neon pink and cyan; the traces glow a little. |
| Ink | `murekkep` | Black and white; colour only where it tells something. |
| Blueprint | `ozalit` | A drawing copied on cobalt: white lines, a yellow pencil. |

## Well-known

| Theme | Name for `--set theme=` | |
|---|---|---|
| Nord | `nord` | Cold blues of the north, low in saturation. |
| Dracula | `dracula` | Dark purple ground, lively pastels. |
| Catppuccin Mocha | `mocha` | A soft navy ground with a lilac accent. |
| Tokyo Night | `tokyo-night` | Night blue with blue and purple lights. |
| Gruvbox | `gruvbox-dark` | Warm, retro earth tones. |
| Rosé Pine | `rose-pine` | Purple shades with a dusty rose accent. |
| Everforest | `everforest` | Forest green on a ground that is easy on the eyes. |
| Kanagawa | `kanagawa` | The ink blue of Hokusai's wave. |
| One Dark Pro | `one-dark` | The balanced grey known from Atom. |
| Night Owl | `night-owl` | Deep ocean blue, high contrast. |
| Ayu | `ayu-dark` | An almost black ground with an amber accent. |
| Solarized dark | `solarized-dark` | The deep petrol blue night of Solarized. |
| Catppuccin Latte | `latte` | Mocha by day. |
| Gruvbox light | `gruvbox-light` | Earth tones on cream paper. |
| Rosé Pine Dawn | `rose-pine-dawn` | A light page in the colours of dawn. |
| Everforest light | `everforest-light` | The same forest in daylight. |
| Solarized light | `solarized-light` | The well-known cream ground, chosen by measurement. |
| Flexoki | `flexoki` | Printer's inks and burnt orange on warm paper. |

## Where they come from

HUSBB is not connected with any of these projects. No logos, mascots or typefaces of theirs are used.

| Theme | Project (MIT license) | |
|---|---|---|
| Nord | [nordtheme/visual-studio-code](https://github.com/nordtheme/visual-studio-code) | Copyright (c) 2016-present Sven Greb |
| Dracula | [dracula/visual-studio-code](https://github.com/dracula/visual-studio-code) | Copyright (c) 2016 Dracula Theme |
| Catppuccin Mocha, Latte | [catppuccin/vscode](https://github.com/catppuccin/vscode) | Copyright (c) 2021 Catppuccin |
| Tokyo Night | [tokyo-night/tokyo-night-vscode-theme](https://github.com/tokyo-night/tokyo-night-vscode-theme) | Copyright (c) 2018-present Enkia |
| Gruvbox, Gruvbox light | [jdinhify/vscode-theme-gruvbox](https://github.com/jdinhify/vscode-theme-gruvbox) | Copyright © 2017 JD |
| Rosé Pine, Rosé Pine Dawn | [rose-pine/vscode](https://github.com/rose-pine/vscode) | Copyright (c) 2021 Rosé Pine |
| Everforest, Everforest light | [sainnhe/everforest-vscode](https://github.com/sainnhe/everforest-vscode) | Copyright (c) 2020 sainnhe |
| Kanagawa | [paccodes/kanagawa-vscode-theme](https://github.com/paccodes/kanagawa-vscode-theme) | Copyright (c) 2026 Pierre-Alain Castella |
| One Dark Pro | [Binaryify/OneDark-Pro](https://github.com/Binaryify/OneDark-Pro) | Copyright (c) 2013-2022 Binaryify |
| Night Owl | [sdras/night-owl-vscode-theme](https://github.com/sdras/night-owl-vscode-theme) | Copyright (c) 2018 Sarah Drasner |
| Ayu | [ayu-theme/vscode-ayu](https://github.com/ayu-theme/vscode-ayu) | Copyright (c) 2016 Ike Kurghinyan |
| Solarized dark, light (by Ethan Schoonover, as in VS Code) | [microsoft/vscode](https://github.com/microsoft/vscode) | Copyright (c) 2015 - present Microsoft Corporation |
| Synthwave '84 | [robb0wen/synthwave-vscode](https://github.com/robb0wen/synthwave-vscode) | Copyright (c) 2019 Robb Owen |
| Flexoki | Flexoki by Steph Ango | |
| Peach | colours of the default theme of opencode | Copyright (c) 2025 opencode |
| Bronze | gold, bronze and navy of the default look of Hermes Agent; ground, frame and layout are HUSBB's | Nous Research |

Tonal purple and Tonal light use the baseline colours of Google's Material 3; Tonal green was made
from the Bugra green with Google's material-color-utilities. Both are under the
[Apache License 2.0](https://www.apache.org/licenses/LICENSE-2.0). Ink, Blueprint and HUSBB's own
seven were made for these programs.

The MIT license of the projects above:

> Permission is hereby granted, free of charge, to any person obtaining a copy of this software and
> associated documentation files (the "Software"), to deal in the Software without restriction,
> including without limitation the rights to use, copy, modify, merge, publish, distribute,
> sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is
> furnished to do so, subject to the following conditions:
>
> The above copyright notice and this permission notice shall be included in all copies or
> substantial portions of the Software.
>
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT
> NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
> NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
> DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT
> OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
