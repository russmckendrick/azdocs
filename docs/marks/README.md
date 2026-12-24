# azdocs marks

The azdocs mark is three sheets leaning into a capital **A**. The front sheet is
the newest snapshot of an estate, the two behind it are older ones, and the warm
dot is the finding they share.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/azdocs-lockup-reversed.svg">
  <img src="assets/azdocs-lockup-primary.svg" alt="azdocs mark and wordmark" width="560">
</picture>

The marks also appear on the [design sheet](../development/design.html), which is
generated from this folder's manifest, so a renamed file fails the build and does
not leave a broken picture.

## Asset index

Every SVG is made of plain paths and gradients. There are no filters, bitmaps or
live text, so a file looks the same in a browser, a PDF, Word and the desktop app.

| Asset | Intended use |
|---|---|
| [`azdocs-mark-primary.svg`](assets/azdocs-mark-primary.svg) | Standalone mark on light surfaces |
| [`azdocs-mark-reversed.svg`](assets/azdocs-mark-reversed.svg) | Standalone mark on dark surfaces |
| [`azdocs-mark-small-primary.svg`](assets/azdocs-mark-small-primary.svg) | Two-sheet mark under 28px, light surfaces |
| [`azdocs-mark-small-reversed.svg`](assets/azdocs-mark-small-reversed.svg) | Two-sheet mark under 28px, dark surfaces |
| [`azdocs-mark-mono-ink.svg`](assets/azdocs-mark-mono-ink.svg) | One dark ink |
| [`azdocs-mark-mono-paper.svg`](assets/azdocs-mark-mono-paper.svg) | White only, on dark or strongly coloured surfaces |
| [`azdocs-app-icon-light.svg`](assets/azdocs-app-icon-light.svg) | The application icon |
| [`azdocs-app-icon-dark.svg`](assets/azdocs-app-icon-dark.svg) | Application icon for dark surfaces |
| [`azdocs-favicon.svg`](assets/azdocs-favicon.svg) | Browser tabs, and small tiles in the app |
| [`azdocs-lockup-primary.svg`](assets/azdocs-lockup-primary.svg) | Mark and name on light surfaces |
| [`azdocs-lockup-reversed.svg`](assets/azdocs-lockup-reversed.svg) | Mark and name on dark surfaces |
| [`azdocs-background-light.svg`](assets/azdocs-background-light.svg) | Light slide, document or page background |
| [`azdocs-background-dark.svg`](assets/azdocs-background-dark.svg) | Dark slide, document or page background |

Matching PNGs are in [`png/`](png/): marks and icons at 2048×2048, lockups at
2560×1024 and backgrounds at 3840×2160. All but the backgrounds are transparent.

## App icons

<p>
  <img src="assets/azdocs-app-icon-light.svg" alt="azdocs app icon" width="200">
  <img src="assets/azdocs-app-icon-dark.svg" alt="azdocs app icon for dark surfaces" width="200">
  <img src="assets/azdocs-favicon.svg" alt="azdocs favicon" width="64">
</p>

The tile follows the macOS icon grid: 824 of 1024 pixels, with a clear margin.
The favicon has no margin and uses the two-sheet mark.

## Background motif

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/azdocs-background-dark.svg">
  <img src="assets/azdocs-background-light.svg" alt="azdocs background motif" width="840">
</picture>

## Rebuilding

The drawing is written down once, as numbers, in
[`tools/build_vector_assets.py`](tools/build_vector_assets.py). Change it there,
never in an SVG. Only Python 3 is needed. From the repository root:

```sh
python3 docs/marks/tools/build_vector_assets.py
AZDOCS_MARK_PREVIEW_DIR=docs/marks/png AZDOCS_MARK_PREVIEW_SCALE=1 \
  cargo test --test marks_assets_test
python3 docs/marks/tools/build_icons.py    # packaging/, on macOS
INSTA_UPDATE=always cargo test --test diagram_golden_test
python3 docs/development/tools/build_design_sheet.py
```

The draw.io golden files hold the mark, so they change with it.

## Design history

- [`azdocs-options.png`](concepts/azdocs-options.png) and
  [`azdocs-selected-hybrid.png`](concepts/azdocs-selected-hybrid.png) are boards
  for the first mark, a blue triangle holding a three-node graph. It was replaced
  in December 2026.
- [PROMPTS.md](PROMPTS.md) records how each mark came about.

See the [usage guide](USAGE.md) for sizes, colour and placement.
[`manifest.json`](manifest.json) lists the same files and colours for programs.
