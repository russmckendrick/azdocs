#!/usr/bin/env python3
"""Render docs/development/design.html from the desktop token layer.

The sheet exists because Markdown cannot show a colour: `design.md` describes
the language, this shows it. But a hand-maintained copy of every hex value is a
third place for them to live (after `desktop/gpui/assets/tokens.css` and the app
itself), and the one guaranteed to rot first.

So the values come from `tokens.css` and only the editorial text — the role each
token plays, the type scale captions, the component anatomy — lives here.

    python3 docs/development/tools/build_design_sheet.py
    python3 docs/development/tools/build_design_sheet.py --check   # CI-style

`--check` rebuilds in memory and fails if the checked-in file differs, so a
token edit that was never re-rendered is visible.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
STYLES = ROOT / "desktop" / "gpui" / "assets" / "tokens.css"
MARKS = ROOT / "docs" / "marks" / "manifest.json"
TARGET = ROOT / "docs" / "development" / "design.html"

# (css custom property, name shown on the sheet, light role, dark role)
PALETTE = [
    ("az-canvas", "canvas", "ground for cards, panels and maps", "the darkest ground"),
    ("az-sheet", "sheet", "ground for the toolbar and lists", "ground for the toolbar and lists"),
    ("az-surface-1", "surface-1", "cards and grouped panels", "cards and grouped panels"),
    ("az-popover", "popover", "menus, dialogs, Find anything", "menus, dialogs, Find anything"),
    ("az-surface-3", "surface-3", "quiet buttons, fields, tracks, code", "quiet buttons, fields, tracks, code"),
    ("az-hover", "hover", "rows under the pointer", "rows under the pointer"),
    ("az-selected", "selected", "the open place, pressed buttons", "the open place, pressed buttons"),
    ("az-segment", "segment", "the chosen segment", "the chosen segment"),
    ("az-text-primary", "text-primary", "headings, values, running text", "headings, values, running text"),
    ("az-text-secondary", "text-secondary", "supporting copy, icons, captions", "supporting copy, icons, captions"),
    ("az-edge", "edge", "the ring round a card", "the ring round a card"),
    ("az-border", "border", "controls that take text", "controls that take text"),
    ("az-border-subtle", "border-subtle", "row separators", "row separators"),
    ("az-primary", "primary", "links and icons that act", "brighter so it does not sink"),
    ("az-primary-hover", "primary-hover", "a link under the pointer", "a link under the pointer"),
    ("az-selection", "selection", "the selected row, with white text", "the selected row, with white text"),
    ("az-success", "success", "healthy, complete", "healthy, complete"),
    ("az-warning", "warning", "medium severity, partial, a gap", "medium severity, partial, a gap"),
    ("az-danger", "danger", "high severity, failed", "high severity, failed"),
    ("az-info", "info", "low severity, informational", "low severity, informational"),
    ("az-neutral", "neutral", "info severity, quiet signals", "info severity, quiet signals"),
    ("az-success-text", "success-text", "success as a word", "success as a word"),
    ("az-warning-text", "warning-text", "warning as a word", "warning as a word"),
    ("az-danger-text", "danger-text", "danger as a word", "danger as a word"),
]

# The sidebar follows the mode. The first two are tints over the desktop.
SIDEBAR = [
    ("az-sidebar-glass", "tint over Liquid Glass"),
    ("az-sidebar", "tint over a blur or Mica"),
    ("az-sidebar-plain", "where there is no blur"),
]

# Series and accents that carry no signal. Orange is never one of them.
ACCENTS = [
    ("az-primary-fill", "action", "the one filled button, filters that are on"),
    ("az-resource", "resource", "resource counts and shares"),
    ("az-findings", "findings", "finding counts over time"),
    ("az-governance", "governance", "regions in use"),
    ("az-relationship", "relationship", "stored connections"),
]

# The fixed category order, mirroring `category_color()` in src/diagram/icons.rs.
CATEGORIES = [
    ("cat-compute", "compute"),
    ("cat-networking", "network"),
    ("cat-storage", "storage*"),
    ("cat-databases", "database"),
    ("cat-appservices", "app svc"),
    ("cat-other", "other"),
]

# (manifest key, caption, the field it is shown on, minimum size from
# docs/marks/USAGE.md). The paths come from docs/marks/manifest.json so a
# renamed asset fails here rather than rendering a broken image.
MARK_ASSETS = [
    ("markPrimary", "Mark", "canvas", "28px tall"),
    ("markReversed", "Reversed", "dark", "28px tall"),
    ("markMonoInk", "Mono ink", "canvas", "one colour"),
    ("appIconLight", "App icon", "surface", "48px square"),
]
LOCKUP_ASSETS = [
    ("lockupPrimary", "Lockup", "canvas", "140px wide"),
    ("lockupReversed", "Lockup reversed", "dark", "140px wide"),
]

SEVERITIES = [
    ("severity-high", "High", "danger · always with the word and an icon, never colour alone"),
    ("severity-medium", "Medium", "warning"),
    ("severity-low", "Low", "info"),
    ("severity-info", "Info", "neutral"),
]

# (size, weight, sample, caption, extra sample style)
TYPE_SCALE = [
    (48, 700, "32,768", "Overview figure 36 to 48", " font-variant-numeric: tabular-nums;"),
    (20, 700, "Pane or record title 20", "one on each pane", ""),
    (15, 600, "Card heading 15", "toolbar title and card headings", ""),
    (13, 600, "Selected segment 13", "chosen segments and names", ""),
    (13, 400, "Body 13 — running text, buttons, rows and fields.", "the working size", ""),
    (11, 600, "Group heading 11", "above a grouped panel, table heads", ""),
    (11, 400, "Secondary 11 — captions and second lines", "the floor", ""),
]


def block(css: str, selector: str) -> dict[str, str]:
    """Custom properties declared in the first rule matching `selector`."""
    start = css.index(selector)
    depth, i = 0, css.index("{", start)
    opened = i
    while True:
        if css[i] == "{":
            depth += 1
        elif css[i] == "}":
            depth -= 1
            if depth == 0:
                break
        i += 1
    body = css[opened : i + 1]
    return {name: value.strip() for name, value in re.findall(r"--([\w-]+):\s*([^;]+);", body)}


def load_tokens() -> tuple[dict[str, str], dict[str, str]]:
    css = STYLES.read_text(encoding="utf-8")
    light = block(css, ":root {")
    toggled = block(css, ':root[data-theme="dark"]')
    system = block(css, "@media (prefers-color-scheme: dark)")

    # AGENTS.md: dark is one re-tuning of the same roles, and the toggle must
    # win in both directions — which only holds if both dark blocks agree.
    drift = {
        name: (system.get(name), toggled.get(name))
        for name in set(system) | set(toggled)
        if system.get(name) != toggled.get(name)
    }
    if drift:
        lines = "\n".join(
            f"  --{name}: media={pair[0]!r} toggle={pair[1]!r}"
            for name, pair in sorted(drift.items())
        )
        raise SystemExit(
            "tokens.css dark blocks disagree; the media query and the "
            f"[data-theme=\"dark\"] rule must define the same values:\n{lines}"
        )
    return light, toggled


def load_marks() -> dict[str, str]:
    """Asset paths from the mark manifest, relative to docs/development/."""
    manifest = json.loads(MARKS.read_text(encoding="utf-8"))
    svg = manifest.get("svg", {})
    wanted = [key for key, *_ in MARK_ASSETS + LOCKUP_ASSETS]
    missing = [key for key in wanted if key not in svg]
    if missing:
        raise SystemExit(
            f"docs/marks/manifest.json has no svg entry for: {', '.join(missing)}. "
            "Rename it back, or update build_design_sheet.py."
        )
    paths = {}
    for key in wanted:
        asset = ROOT / "docs" / "marks" / svg[key]
        if not asset.exists():
            raise SystemExit(f"{svg[key]} is in the manifest but missing on disk.")
        paths[key] = f"../marks/{svg[key]}"
    return paths


def resolve(tokens: dict[str, str], name: str) -> str:
    """A token's literal value, following `var(--other)` aliases."""
    value = tokens[name]
    seen = {name}
    while True:
        alias = re.fullmatch(r"var\(--([\w-]+)\)", value)
        if not alias:
            return value
        target = alias.group(1)
        if target in seen or target not in tokens:
            raise SystemExit(f"--{name} aliases --{target}, which tokens.css does not define.")
        seen.add(target)
        value = tokens[target]


def check_tokens(tokens: dict[str, str], mode: str) -> None:
    wanted = [name for name, *_ in PALETTE + SIDEBAR + ACCENTS + SEVERITIES]
    if mode == "light":
        wanted += [name for name, _ in CATEGORIES] + ["az-on-primary", "az-sidebar-muted"]
    missing = [name for name in wanted if name not in tokens]
    if missing:
        raise SystemExit(
            f"tokens.css has no {mode} value for: {', '.join(sorted(set(missing)))}. "
            "Add it, or drop it from build_design_sheet.py."
        )


def swatch_rows(values: dict[str, str], mode: str) -> str:
    out = []
    for index, (token, label, light_role, dark_role) in enumerate(PALETTE):
        role = light_role if mode == "light" else dark_role
        last = ' style="border-bottom: none"' if index == len(PALETTE) - 1 else ""
        out.append(
            f'          <div class="swatch-row"{last}>'
            f'<span class="swatch" style="background: {resolve(values, token)}"></span>'
            f'<span class="sw-name">{label}</span>'
            f'<span class="sw-hex">{resolve(values, token)}</span>'
            f'<span class="sw-role">{role}</span></div>'
        )
    return "\n".join(out)


def sidebar_tiles(values: dict[str, str]) -> str:
    text = resolve(values, "az-text-primary")
    muted = resolve(values, "az-sidebar-muted")
    return "\n".join(
        f'<div style="min-height: 46px; padding: 8px 10px; border-radius: 9px; background: {resolve(values, token)}; '
        f'border: 1px solid {resolve(values, "az-edge")}; '
        f'color: {text}; display: flex; flex-direction: column; justify-content: end; gap: 2px">'
        f'<span style="font-size: 11px; font-weight: 600">{label}</span>'
        f'<span class="mono" style="font-size: 11px; color: {muted}">{resolve(values, token)}</span></div>'
        for token, label in SIDEBAR
    )


def accent_tiles(values: dict[str, str]) -> str:
    return "\n".join(
        f'<div style="display: flex; align-items: center; gap: 8px; font-size: 12px">'
        f'<span style="width: 28px; height: 28px; border-radius: 8px; background: color-mix(in srgb, {resolve(values, token)} 14%, {resolve(values, "az-surface-1")}); '
        f'display: grid; place-items: center"><span style="width: 10px; height: 10px; border-radius: 3px; background: {resolve(values, token)}"></span></span>'
        f'<span style="font-weight: 600; width: 84px">{label}</span>'
        f'<span class="anno">{resolve(values, token)} · {note}</span></div>'
        for token, label, note in ACCENTS
    )


def render() -> str:
    light, dark_only = load_tokens()
    check_tokens(light, "light")
    # Dark only re-tunes what changes; aliases and mode-independent values
    # fall through from light.
    dark = {**light, **dark_only}
    check_tokens(dark, "dark")
    marks = load_marks()

    fields = {
        "canvas": (resolve(light, "az-canvas"), resolve(light, "az-border")),
        "sidebar": (resolve(light, "az-sidebar-plain"), resolve(light, "az-edge")),
        "surface": (resolve(light, "az-surface-3"), resolve(light, "az-border")),
        # The reversed artwork is for dark surfaces, so show it on dark mode's.
        "dark": (resolve(dark, "az-canvas"), resolve(dark, "az-canvas")),
    }

    def mark_tile(key: str, caption: str, field: str, note: str, height: int) -> str:
        background, border = fields[field]
        return (
            '        <div style="display: flex; flex-direction: column; gap: 6px">'
            f'<div style="display: flex; align-items: center; justify-content: center; '
            f'height: {height + 28}px; background: {background}; border: 1px solid {border}; '
            f'border-radius: 10px; padding: 14px">'
            f'<img src="{marks[key]}" alt="{caption}" style="height: {height}px">'
            "</div>"
            f'<div style="display: flex; align-items: baseline; gap: 8px">'
            f'<span style="font-size: 12px; font-weight: 600">{caption}</span>'
            f'<span class="anno">{note}</span></div></div>'
        )

    mark_tiles = "\n".join(
        mark_tile(key, caption, field, note, 40) for key, caption, field, note in MARK_ASSETS
    )
    lockup_tiles = "\n".join(
        mark_tile(key, caption, field, note, 30) for key, caption, field, note in LOCKUP_ASSETS
    )

    cat_bars = "\n".join(
        f'            <div style="flex: 1; height: 26px; background: {resolve(light, token)}; border-radius: 5px"></div>'
        for token, _ in CATEGORIES
    )
    cat_labels = "".join(f'<span style="flex: 1">{label}</span>' for _, label in CATEGORIES)
    dark_storage = resolve(dark, "cat-storage")

    severity_rows = "\n".join(
        f'            <div style="display: flex; align-items: center; gap: 8px; font-size: 12px">'
        f'<span style="width: 10px; height: 10px; border-radius: 2px; background: {resolve(light, token)}"></span>'
        f'<span style="font-weight: 600; width: 58px">{label}</span>'
        f'<span class="anno">{note}</span></div>'
        for token, label, note in SEVERITIES
    )

    scale_rows = []
    for index, (size, weight, sample, note, extra) in enumerate(TYPE_SCALE):
        border = "" if index == len(TYPE_SCALE) - 1 else f" border-bottom: 1px solid {resolve(light, 'az-border-subtle')};"
        colour = resolve(light, "az-text-secondary") if size <= 11 else resolve(light, "az-text-primary")
        scale_rows.append(
            f'        <div style="display: flex; align-items: baseline; gap: 16px; padding: 7px 0;{border}">'
            f'<span style="font-size: {size}px; font-weight: {weight}; color: {colour};{extra}">{sample}</span>'
            f'<span class="anno" style="margin-left: auto; flex-shrink: 0">{note}</span></div>'
        )
    mono_row = (
        f'        <div style="display: flex; align-items: baseline; gap: 16px; padding: 7px 0">'
        f'<span class="mono" style="font-size: 11px; color: {resolve(light, "az-text-primary")}">/subscriptions/…/rg-prod-data · a7f21f53</span>'
        f'<span class="anno" style="margin-left: auto; flex-shrink: 0">Mono 11 · platform monospace, ARM ids, hashes, raw values</span></div>'
    )
    scale = "\n".join(scale_rows) + "\n" + mono_row

    L = lambda name: resolve(light, name)  # noqa: E731
    D = lambda name: resolve(dark, name)  # noqa: E731

    def components(v, mode: str) -> str:
        fill = resolve(v, "az-surface-3")
        pill = "display: inline-flex; align-items: center; height: 28px; font-size: 13px; padding: 0 12px; border-radius: 99px"
        return f"""        <div style="padding: 14px 16px; background: {resolve(v, 'az-sheet')}; display: flex; align-items: center; gap: 12px; flex-wrap: wrap; color: {resolve(v, 'az-text-primary')}">
          <span style="{pill}; font-weight: 500; color: {resolve(v, 'az-on-primary')}; background: {resolve(v, 'az-primary-fill')}">Collect snapshot</span>
          <span style="{pill}; font-weight: 500; background: {fill}">Open data</span>
          <span style="font-size: 13px; font-weight: 500; color: {resolve(v, 'az-primary')}">Review all findings</span>
          <span style="{pill}; background: {fill}; gap: 24px; color: {resolve(v, 'az-text-secondary')}">Find anything <span style="font-size: 11px">⌘K</span></span>
          <span style="display: inline-flex; padding: 2px; border-radius: 99px; background: {fill}; font-size: 13px"><span style="padding: 3px 12px; border-radius: 99px; font-weight: 600; background: {resolve(v, 'az-segment')}">List</span><span style="padding: 3px 12px">Map</span><span style="padding: 3px 12px">Regions</span></span>
          <span style="display: inline-flex; align-items: center; padding: 8px 12px; border-radius: 9px; background: {resolve(v, 'az-selection')}; color: {resolve(v, 'az-on-primary')}; font-size: 13px">selected row</span>
          <span class="mono" style="font-size: 11px; background: {fill}; padding: 4px 10px; border-radius: 99px">environment=prod</span>
          <span style="display: inline-flex; align-items: center; gap: 6px; font-size: 13px; color: {resolve(v, 'az-danger-text')}"><span style="width: 8px; height: 8px; border-radius: 99px; background: {resolve(v, 'severity-high')}"></span>High · 93</span>
        </div>"""

    return f"""<!doctype html>
<!-- @generated by docs/development/tools/build_design_sheet.py — do not edit by
     hand. Colour values come from desktop/gpui/assets/tokens.css; the prose lives in
     the generator. Re-run it after changing either. -->
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <title>azdocs · Design language</title>
  <style>
    body {{ margin: 0; font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Inter, system-ui, sans-serif; color: {L('az-text-primary')}; background: {L('az-canvas')}; }}
    .page {{ max-width: 1440px; margin: 0 auto; padding: 28px 56px 40px; box-sizing: border-box; display: flex; flex-direction: column; gap: 20px; }}
    a {{ color: {L('az-primary')}; }} a:hover {{ color: {L('az-primary-hover')}; }}
    .mono {{ font-family: ui-monospace, "SF Mono", "Cascadia Code", Menlo, Consolas, monospace; }}
    .sec-title {{ font-size: 18px; font-weight: 650; letter-spacing: -0.01em; margin: 0; }}
    .sec-note {{ font-size: 12.5px; color: {L('az-text-secondary')}; }}
    .swatch-row {{ display: flex; align-items: center; gap: 10px; padding: 5px 0; border-bottom: 1px solid {L('az-border-subtle')}; }}
    .swatch {{ width: 30px; height: 20px; border-radius: 5px; border: 1px solid {L('az-border')}; flex-shrink: 0; }}
    .sw-name {{ font-size: 12px; font-weight: 600; width: 112px; }}
    .sw-hex {{ font-family: ui-monospace, "SF Mono", Menlo, monospace; font-size: 11px; color: {L('az-text-secondary')}; width: 78px; }}
    .sw-role {{ font-size: 11.5px; color: {L('az-text-secondary')}; flex: 1; }}
    .dk .swatch-row {{ border-bottom: 1px solid {D('az-border-subtle')}; }}
    .dk .swatch {{ border: 1px solid {D('az-border')}; }}
    .dk .sw-name {{ color: {D('az-text-primary')}; }}
    .dk .sw-hex {{ color: {D('az-text-secondary')}; }}
    .dk .sw-role {{ color: {D('az-text-secondary')}; }}
    .anno {{ font-family: ui-monospace, "SF Mono", Menlo, monospace; font-size: 10.5px; color: {L('az-text-secondary')}; }}
    .comp-label {{ font-size: 11px; font-weight: 600; color: {L('az-text-secondary')}; }}
    .card {{ border: 1px solid {L('az-edge')}; border-radius: 12px; background: {L('az-surface-1')}; box-shadow: {L('az-shadow-card')}; overflow: hidden; }}
    .columns {{ display: grid; grid-template-columns: 1.1fr 1fr; gap: 44px; }}
    @media (max-width: 1100px) {{ .columns {{ grid-template-columns: 1fr; }} }}
  </style>
</head>
<body>
<div class="page">

  <header style="display: flex; align-items: baseline; gap: 18px; border-bottom: 1px solid {L('az-border')}; padding-bottom: 14px; flex-wrap: wrap">
    <span style="font-size: 26px; font-weight: 650; letter-spacing: -0.02em">azdocs · Design language</span>
    <span style="flex: 1"></span>
    <span style="font-size: 12.5px; color: {L('az-text-secondary')}">See-through sidebar, one toolbar, the system typeface, neutral greys, grouped panels and solid selection. Colour is for actions, selection and data. Tokens: <span class="mono" style="font-size: 11px">desktop/gpui/assets/tokens.css</span> · prose: <a href="design.md">design.md</a></span>
  </header>

  <div class="columns">

    <!-- LEFT: palette -->
    <div style="display: flex; flex-direction: column; gap: 14px">
      <div style="display: flex; align-items: baseline; gap: 12px"><h2 class="sec-title">Palette</h2><span class="sec-note">one set of roles, two modes — dark re-tunes the relationships rather than inverting them</span></div>
      <div class="card" style="display: grid; grid-template-columns: 1fr 1fr; gap: 0">
        <div style="padding: 14px 18px; background: {L('az-surface-1')}">
          <div class="comp-label" style="margin-bottom: 8px">Light · default</div>
{swatch_rows(light, "light")}
        </div>
        <div class="dk" style="padding: 14px 18px; background: {D('az-canvas')}">
          <div class="comp-label" style="margin-bottom: 8px; color: {D('az-text-secondary')}">Dark · matte, layered, quiet</div>
{swatch_rows(dark, "dark")}
        </div>
      </div>

      <div>
        <div class="comp-label" style="margin-bottom: 8px">Sidebar · follows the mode, and lets the desktop through on macOS and Windows 11</div>
        <div style="display: grid; grid-template-columns: 1fr 1fr; gap: 14px">
          <div style="display: grid; grid-template-columns: repeat(2, 1fr); gap: 7px; padding: 8px; border-radius: 10px; background: linear-gradient(120deg, #9db4c8, #e8d9c5)">
{sidebar_tiles(light)}
          </div>
          <div style="display: grid; grid-template-columns: repeat(2, 1fr); gap: 7px; padding: 8px; border-radius: 10px; background: linear-gradient(120deg, #22384a, #5a4a38)">
{sidebar_tiles(dark)}
          </div>
        </div>
      </div>

      <div style="display: grid; grid-template-columns: 1fr 1fr; gap: 24px">
        <div>
          <div class="comp-label" style="margin-bottom: 8px">Accents and series · one meaning each</div>
          <div style="display: flex; flex-direction: column; gap: 6px">
{accent_tiles(light)}
          </div>
          <div class="sec-note" style="margin-top: 8px">None of these is orange, which always means medium severity, a warning or a gap.</div>
        </div>
        <div>
          <div class="comp-label" style="margin-bottom: 8px">Severity · always with its word</div>
          <div style="display: flex; flex-direction: column; gap: 5px">
{severity_rows}
          </div>
          <div class="sec-note" style="margin-top: 8px">Counts always exist in text beside a chart. These colours are for dots, meters and rings; words take the <span class="mono" style="font-size: 11px">-text</span> tones, which meet AA on every surface.</div>
        </div>
      </div>

      <div>
        <div class="comp-label" style="margin-bottom: 8px">Chart categories · fixed order, CVD-validated both modes</div>
        <div style="display: flex; gap: 6px; margin-bottom: 6px">
{cat_bars}
        </div>
        <div style="display: flex; gap: 6px" class="anno">
          {cat_labels}
        </div>
        <div class="sec-note" style="margin-top: 6px">The top slots of the app's <span class="mono" style="font-size: 11px">category_color()</span> set, never cycled. Charts fold the tail into Other; bars are always direct-labelled. *storage deepens to <span class="mono" style="font-size: 11px">{dark_storage}</span> in dark.</div>
      </div>

      <div style="display: flex; align-items: baseline; gap: 12px; margin-top: 4px"><h2 class="sec-title">Mark</h2><span class="sec-note">three sheets leaning into an A: snapshots over time, and the finding they share</span></div>
      <div style="display: grid; grid-template-columns: repeat(4, 1fr); gap: 14px">
{mark_tiles}
      </div>
      <div style="display: grid; grid-template-columns: 1fr 1fr; gap: 14px">
{lockup_tiles}
      </div>
      <div class="sec-note">The reversed mark is for dark surfaces. Under 28px, use the two-sheet marks. The dot's diameter is the clear-space unit <span class="mono" style="font-size: 11px">x</span> — keep at least one <span class="mono" style="font-size: 11px">x</span> clear on every side, never crop the mark. Full rules: <a href="../marks/USAGE.md">marks/USAGE.md</a>. Native app icons in packaging/ are derived from the light app icon, not drawn by hand.</div>
    </div>

    <!-- RIGHT: type + structure -->
    <div style="display: flex; flex-direction: column; gap: 14px; border-left: 1px solid {L('az-border')}; padding-left: 44px">
      <div style="display: flex; align-items: baseline; gap: 12px"><h2 class="sec-title">Type</h2><span class="sec-note">the system typeface; Inter on Linux</span></div>
      <div style="display: flex; flex-direction: column">
{scale}
      </div>
      <div class="sec-note">Nothing below 11px. Hierarchy comes from size and weight first, then the two text levels.</div>

      <div style="display: flex; align-items: baseline; gap: 12px; margin-top: 4px"><h2 class="sec-title">Structure</h2><span class="sec-note">panels over rules, no shadow in dark</span></div>
      <div style="display: grid; grid-template-columns: 1fr 1fr; gap: 20px; font-size: 12px; color: {L('az-text-primary')}">
        <div>
          <div style="border-top: 1px solid {L('az-border')}; padding-top: 5px; margin-bottom: 8px">border — controls that take text</div>
          <div style="border-top: 1px solid {L('az-border-subtle')}; padding-top: 5px; margin-bottom: 8px">subtle border — between the rows of a panel</div>
          <div class="card" style="padding: 10px 12px; margin-top: 10px">Card — surface-1, hairline edge, 12px radius, a very soft shadow in light and none in dark</div>
        </div>
        <div>
          <div style="margin-bottom: 6px">Spacing: <span class="mono">4 · 8 · 12 · 16 · 20 · 24 · 32 · 40 · 48</span> (a 4px base)</div>
          <div style="margin-bottom: 6px">Radii: <span class="mono">8–9px</span> rows · <span class="mono">10px</span> grouped panels · <span class="mono">12px</span> cards · <span class="mono">16px</span> floating panels. Buttons, filters, segments, search fields and chips are pills.</div>
          <div style="margin-bottom: 6px">Frame: sidebar <span class="mono">212px</span>, folded <span class="mono">64px</span>, or <span class="mono">99px</span> on macOS to hold the window buttons · toolbar <span class="mono">52px</span> · smallest window <span class="mono">960 × 590</span>.</div>
          <div>Motion <span class="mono">120–180ms</span>, <span class="mono">cubic-bezier(.2,.8,.2,1)</span>; none with reduced motion.</div>
        </div>
      </div>

      <div style="display: flex; align-items: baseline; gap: 12px; margin-top: 4px"><h2 class="sec-title">Components</h2><span class="sec-note">same anatomy in both modes</span></div>
      <div class="card">
{components(light, "light")}
{components(dark, "dark")}
      </div>
      <div class="sec-note">One filled button on each surface; the rest are quiet pills or links. A selected row is the solid <span class="mono" style="font-size: 11px">--az-selection</span> fill with white text, never a coloured bar. The open place in the sidebar is a neutral fill. Theme is a tri-state in Settings — <span style="font-weight: 600">System</span> (default) · Light · Dark — and every chart, SVG and the topology canvas reads the same tokens.</div>
    </div>
  </div>

  <footer style="display: flex; align-items: center; gap: 14px; border-top: 1px solid {L('az-border')}; padding-top: 10px; font-size: 11.5px; color: {L('az-text-secondary')}; flex-wrap: wrap">
    <span>Implemented in <span class="mono" style="font-size: 11px">desktop/gpui/assets/tokens.css</span> · prose version at <a href="design.md">design.md</a> · generated by <span class="mono" style="font-size: 11px">docs/development/tools/build_design_sheet.py</span>.</span>
    <span style="margin-left: auto">azdocs · Desktop design language</span>
  </footer>
</div>
</body>
</html>
"""


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--check",
        action="store_true",
        help="fail if the checked-in sheet differs from a fresh render",
    )
    args = parser.parse_args()

    rendered = render()
    if args.check:
        current = TARGET.read_text(encoding="utf-8") if TARGET.exists() else ""
        if current != rendered:
            print(
                f"{TARGET.relative_to(ROOT)} is stale — re-run "
                "`python3 docs/development/tools/build_design_sheet.py`.",
                file=sys.stderr,
            )
            return 1
        print(f"{TARGET.relative_to(ROOT)} is current.")
        return 0

    TARGET.write_text(rendered, encoding="utf-8")
    print(f"wrote {TARGET.relative_to(ROOT)} from {STYLES.relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
