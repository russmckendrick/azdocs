#!/usr/bin/env python3
"""Build the azdocs production SVG family from exact vector geometry.

Python's standard library is all it needs:

    python3 docs/marks/tools/build_vector_assets.py

The mark is three sheets leaning into a capital A: the newest snapshot in
front, two older ones fading back behind it, and a warm dot for the finding
they share. `docs/marks/USAGE.md` says how to use it.

Shading is a linear gradient across the edge where one sheet lies over another,
never a blur filter: a filter is turned into a bitmap in PDF, and each renderer
draws it a little differently.
"""

from __future__ import annotations

from math import acos, copysign, cos, hypot, pi, sin, tan
from pathlib import Path
from typing import NamedTuple
from xml.sax.saxutils import escape

ROOT = Path(__file__).resolve().parents[1]
SVG_DIR = ROOT / "assets"

INK = "#1d1d1f"
PAPER = "#ffffff"
CANVAS_LIGHT = "#f5f5f7"
CANVAS_DARK = "#1c1c1e"

Point = tuple[float, float]

# "azdocs" in Inter at weight 680, 1000 units to the em, as (letter, advance,
# outline). Outlined once so the lockup needs no font, here or where it is shown.
# Inter is under the SIL Open Font License (desktop/gpui/assets/Inter-OFL.txt).
WORDMARK = (
    (
        "a",
        579,
        (
            "M216 11Q164 11 123 -8Q81 -26 58 -62Q34 -99 34 -153Q34 -199 51 -229Q68 -260 97 "
            "-278Q126 -297 163 -307Q200 -316 240 -320Q288 -325 317 -329Q346 -333 360 -342Q373 "
            "-351 373 -369L373 -371Q373 -395 363 -412Q353 -429 334 -438Q314 -447 286 -447Q257 "
            "-447 236 -438Q214 -429 200 -415Q187 -400 181 -382L50 -405Q64 -453 97 -486Q130 -518 "
            "178 -536Q226 -553 286 -553Q329 -553 370 -543Q411 -532 444 -510Q477 -488 496 -453Q516 "
            "-418 516 -367L516 0L380 0L380 -76L376 -76Q363 -51 341 -31Q319 -12 288 0Q257 11 216 "
            "11ZM255 -90Q291 -90 318 -104Q344 -119 359 -142Q374 -166 374 -195L374 -255Q368 -251 "
            "354 -247Q341 -243 324 -240Q308 -236 292 -234Q276 -232 264 -230Q236 -226 215 -218Q194 "
            "-209 183 -194Q171 -179 171 -157Q171 -135 182 -120Q193 -105 212 -98Q231 -90 255 -90Z"
        ),
    ),
    (
        "z",
        571,
        (
            "M59 0L59 -87L331 -426L331 -430L67 -430L67 -546L503 -546L503 -451L247 -120L247 "
            "-116L513 -116L513 0Z"
        ),
    ),
    (
        "d",
        629,
        (
            "M263 9Q200 9 150 -23Q99 -56 70 -119Q40 -181 40 -272Q40 -365 71 -427Q101 -490 151 "
            "-521Q202 -553 263 -553Q309 -553 340 -537Q371 -521 390 -498Q409 -476 418 -454L423 "
            "-454L423 -728L566 -728L566 0L426 0L426 -87L418 -87Q408 -66 389 -43Q370 -21 339 "
            "-6Q309 9 263 9ZM306 -106Q344 -106 371 -126Q398 -147 412 -185Q426 -222 426 -272Q426 "
            "-323 412 -360Q398 -397 372 -417Q345 -438 306 -438Q267 -438 240 -417Q214 -396 200 "
            "-358Q187 -321 187 -272Q187 -224 200 -186Q214 -148 241 -127Q268 -106 306 -106Z"
        ),
    ),
    (
        "o",
        612,
        (
            "M306 11Q225 11 165 -25Q105 -60 73 -123Q40 -187 40 -271Q40 -355 73 -419Q105 -482 165 "
            "-517Q225 -553 306 -553Q388 -553 448 -517Q507 -482 540 -419Q572 -355 572 -271Q572 "
            "-187 540 -123Q507 -60 448 -25Q388 11 306 11ZM306 -102Q346 -102 373 -124Q400 -146 414 "
            "-185Q427 -223 427 -271Q427 -320 414 -358Q400 -396 373 -418Q346 -440 306 -440Q266 "
            "-440 239 -418Q212 -396 199 -358Q186 -320 186 -271Q186 -223 199 -185Q212 -146 239 "
            "-124Q266 -102 306 -102Z"
        ),
    ),
    (
        "c",
        587,
        (
            "M306 11Q224 11 165 -25Q105 -60 73 -123Q40 -187 40 -271Q40 -355 73 -419Q105 -482 165 "
            "-517Q224 -553 306 -553Q354 -553 395 -540Q435 -528 467 -505Q498 -481 519 -448Q539 "
            "-415 547 -373L415 -348Q410 -369 401 -386Q391 -403 378 -415Q364 -427 347 -434Q329 "
            "-440 307 -440Q267 -440 240 -418Q213 -397 199 -359Q186 -321 186 -271Q186 -222 199 "
            "-184Q213 -146 240 -124Q267 -102 307 -102Q329 -102 347 -109Q365 -115 379 -128Q393 "
            "-140 402 -158Q411 -176 416 -198L548 -173Q541 -130 520 -96Q499 -62 468 -38Q436 -14 "
            "395 -2Q354 11 306 11Z"
        ),
    ),
    (
        "s",
        558,
        (
            "M278 11Q213 11 163 -8Q112 -27 80 -62Q48 -98 39 -148L172 -171Q183 -133 210 -114Q237 "
            "-94 282 -94Q325 -94 350 -111Q375 -128 375 -153Q375 -175 357 -189Q340 -203 304 "
            "-210L210 -230Q131 -246 92 -285Q54 -323 54 -384Q54 -436 82 -474Q111 -512 162 -532Q213 "
            "-553 281 -553Q345 -553 392 -535Q439 -517 468 -485Q496 -452 507 -408L380 -385Q371 "
            "-413 348 -432Q324 -450 283 -450Q246 -450 221 -434Q196 -418 196 -393Q196 -372 212 "
            "-357Q228 -343 268 -334L365 -315Q444 -299 482 -262Q521 -226 521 -167Q521 -114 490 "
            "-74Q459 -34 404 -12Q349 11 278 11Z"
        ),
    ),
)
WORDMARK_TRACKING = -30


class Sheet(NamedTuple):
    """A leaning sheet: clockwise corners from the top left, and their radii."""

    corners: tuple[Point, ...]
    radii: tuple[float, ...]


class Tone(NamedTuple):
    """A top-to-bottom fill."""

    top: str
    bottom: str


class Palette(NamedTuple):
    front: Tone
    middle: Tone
    back: Tone
    signal: str
    shade: str


# Geometry is on a 100-unit square. The front sheet and the ones behind share a
# lean, so every edge in the mark is one of two angles.
FRONT = Sheet(((32, 11), (53, 11), (26, 89), (1, 89)), (7, 5, 6, 8))
MIDDLE = Sheet(((32, 11), (53, 11), (84, 89), (59, 89)), (5, 7, 8, 6))
BACK = Sheet(((48, 11), (69, 11), (100, 89), (75, 89)), (5, 7, 8, 6))
SIGNAL = (42.5, 80.0, 9.0)

# Under about 28 pixels the third sheet blurs into the second, so small sizes
# leave it out and use broader sheets.
SMALL_FRONT = Sheet(((38, 11), (62, 11), (33, 89), (5, 89)), (7, 5, 6, 8))
SMALL_BEHIND = Sheet(((38, 11), (62, 11), (95, 89), (67, 89)), (5, 7, 8, 6))
SMALL_SIGNAL = (50.0, 79.5, 9.5)

ON_LIGHT = Palette(
    front=Tone("#2f8dff", "#0a49c9"),
    middle=Tone("#1573dd", "#5ad0ff"),
    back=Tone("#8fcaff", "#c5e9ff"),
    signal="#ff7a3d",
    shade="#0a2c6b",
)
# The older sheets are solid tints. White at half strength turns grey on a dark
# surface, and shows one sheet's foot through the next.
ON_DARK = Palette(
    front=Tone("#ffffff", "#e3efff"),
    middle=Tone("#a8d0ff", "#78b0ff"),
    back=Tone("#4c86dc", "#3a6cc0"),
    signal="#ffb35c",
    shade="#04256b",
)
ON_BLUE_TILE = Palette(
    front=Tone("#ffffff", "#e3efff"),
    middle=Tone("#cfe5ff", "#a3c4f7"),
    back=Tone("#96c8fc", "#6c98ea"),
    signal="#ffb35c",
    shade="#04256b",
)
# The dark tile keeps the sheets blue: white ones there read as a grey app.
ON_DARK_TILE = Palette(
    front=Tone("#5db4ff", "#1a6cf0"),
    middle=Tone("#1657b8", "#4fc3ff"),
    back=Tone("#123a73", "#24649f"),
    signal="#ff9a56",
    shade="#000000",
)


def number(value: float) -> str:
    text = f"{value:.2f}".rstrip("0").rstrip(".")
    return "0" if text == "-0" else text


def rounded(sheet: Sheet) -> str:
    """The outline of a sheet, with a true arc at each corner."""
    commands: list[str] = []
    count = len(sheet.corners)
    for index, corner in enumerate(sheet.corners):
        before = sheet.corners[index - 1]
        after = sheet.corners[(index + 1) % count]
        inward = (before[0] - corner[0], before[1] - corner[1])
        outward = (after[0] - corner[0], after[1] - corner[1])
        inward_length, outward_length = hypot(*inward), hypot(*outward)
        dot = inward[0] * outward[0] + inward[1] * outward[1]
        angle = acos(dot / (inward_length * outward_length))
        radius = sheet.radii[index]
        cut = radius / tan(angle / 2)
        start = tuple(corner[i] + inward[i] / inward_length * cut for i in (0, 1))
        end = tuple(corner[i] + outward[i] / outward_length * cut for i in (0, 1))
        commands.append(
            f"{'L' if commands else 'M'}{number(start[0])} {number(start[1])}"
            f"A{number(radius)} {number(radius)} 0 0 1 {number(end[0])} {number(end[1])}"
        )
    return "".join(commands) + "Z"


def tone_gradient(name: str, tone: Tone) -> str:
    return (
        f'<linearGradient id="{name}" gradientUnits="userSpaceOnUse" '
        f'x1="50" y1="11" x2="50" y2="89"><stop offset="0" stop-color="{tone.top}"/>'
        f'<stop offset="1" stop-color="{tone.bottom}"/></linearGradient>'
    )


def shade_gradient(name: str, above: Sheet, colour: str) -> str:
    """The shadow a sheet drops past its right edge onto the one behind it."""
    top, bottom = above.corners[1], above.corners[2]
    run, fall = bottom[0] - top[0], bottom[1] - top[1]
    length = hypot(run, fall)
    reach = 11.0
    end = (top[0] + fall / length * reach, top[1] - run / length * reach)
    return (
        f'<linearGradient id="{name}" gradientUnits="userSpaceOnUse" '
        f'x1="{number(top[0])}" y1="{number(top[1])}" x2="{number(end[0])}" y2="{number(end[1])}">'
        f'<stop offset="0" stop-color="{colour}" stop-opacity="0.42"/>'
        f'<stop offset="0.45" stop-color="{colour}" stop-opacity="0.13"/>'
        f'<stop offset="1" stop-color="{colour}" stop-opacity="0"/></linearGradient>'
    )


def signal(circle: tuple[float, float, float], colour: str) -> str:
    x, y, radius = circle
    return f'<circle cx="{number(x)}" cy="{number(y)}" r="{number(radius)}" fill="{colour}"/>'


def colour_mark(palette: Palette, *, small: bool = False) -> tuple[str, str]:
    """Definitions and body of the colour mark, on the 100-unit square."""
    if small:
        layers = [(SMALL_BEHIND, "middle", palette.middle), (SMALL_FRONT, "front", palette.front)]
        dot = SMALL_SIGNAL
    else:
        layers = [
            (BACK, "back", palette.back),
            (MIDDLE, "middle", palette.middle),
            (FRONT, "front", palette.front),
        ]
        dot = SIGNAL
    definitions = [tone_gradient(f"sheet-{name}", tone) for _, name, tone in layers]
    body: list[str] = []
    for index, (sheet, name, _) in enumerate(layers):
        outline = rounded(sheet)
        body.append(f'<path d="{outline}" fill="url(#sheet-{name})"/>')
        if index + 1 < len(layers):
            definitions.append(
                shade_gradient(f"shade-{name}", layers[index + 1][0], palette.shade)
            )
            body.append(f'<path d="{outline}" fill="url(#shade-{name})"/>')
    body.append(signal(dot, palette.signal))
    return "\n    ".join(definitions), "\n    ".join(body)


def mono_mark(colour: str) -> str:
    """One ink: the older sheets are tints of it."""
    return "\n    ".join(
        [
            f'<path d="{rounded(BACK)}" fill="{colour}" fill-opacity="0.24"/>',
            f'<path d="{rounded(MIDDLE)}" fill="{colour}" fill-opacity="0.5"/>',
            f'<path d="{rounded(FRONT)}" fill="{colour}"/>',
            signal(SIGNAL, colour),
        ]
    )


def placed(body: str, x: float, y: float, size: float) -> str:
    """Put the 100-unit square at (x, y), `size` units across."""
    return (
        f'  <g transform="translate({number(x)} {number(y)}) scale({size / 100:.4f})">\n'
        f"    {body}\n  </g>"
    )


def svg_document(
    *, title: str, view_box: str, width: int, height: int, body: str, definitions: str = ""
) -> str:
    defs = f"  <defs>\n    {definitions}\n  </defs>\n" if definitions else ""
    return (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        f'<svg xmlns="http://www.w3.org/2000/svg" role="img" '
        f'viewBox="{view_box}" width="{width}" height="{height}">\n'
        f"  <title>{escape(title)}</title>\n{defs}{body}\n</svg>\n"
    )


def write_asset(name: str, title: str, content: dict[str, object]) -> None:
    document = svg_document(title=title, **content)  # type: ignore[arg-type]
    (SVG_DIR / f"{name}.svg").write_text(document, encoding="utf-8", newline="\n")


def square(body: str, definitions: str = "") -> dict[str, object]:
    return {
        "view_box": "0 0 512 512",
        "width": 2048,
        "height": 2048,
        "body": body,
        "definitions": definitions,
    }


def build_marks() -> None:
    # The sheets cover 1..100 across and 11..89 down: centre that, with a little air.
    x, y, size = 11.6, 14.0, 484.0
    for name, palette in (("primary", ON_LIGHT), ("reversed", ON_DARK)):
        definitions, body = colour_mark(palette)
        write_asset(f"azdocs-mark-{name}", "azdocs", square(placed(body, x, y, size), definitions))
        definitions, body = colour_mark(palette, small=True)
        write_asset(
            f"azdocs-mark-small-{name}", "azdocs", square(placed(body, 0, 0, 512), definitions)
        )
    for name, colour in (("mono-ink", INK), ("mono-paper", PAPER)):
        write_asset(f"azdocs-mark-{name}", "azdocs", square(placed(mono_mark(colour), x, y, size)))


def tile(radius: float) -> str:
    """A fifth-order superellipse, which follows the shape of a macOS app icon."""
    points = []
    for step in range(360):
        angle = 2 * pi * step / 360
        across = 256 + radius * copysign(abs(cos(angle)) ** 0.4, cos(angle))
        down = 256 + radius * copysign(abs(sin(angle)) ** 0.4, sin(angle))
        points.append(f"{number(across)} {number(down)}")
    return "M" + "L".join(points) + "Z"


def icon(radius: float, top: str, bottom: str, palette: Palette, *, small: bool) -> dict[str, object]:
    definitions, body = colour_mark(palette, small=small)
    edge = 256 - radius
    definitions += (
        f'\n    <linearGradient id="tile" gradientUnits="userSpaceOnUse" x1="256" y1="{number(edge)}" '
        f'x2="256" y2="{number(512 - edge)}"><stop offset="0" stop-color="{top}"/>'
        f'<stop offset="1" stop-color="{bottom}"/></linearGradient>'
    )
    outline = tile(radius)
    rim = ""
    if not small:
        # A hairline of light round the tile, brightest along the top.
        definitions += (
            f'\n    <linearGradient id="rim" gradientUnits="userSpaceOnUse" x1="256" y1="{number(edge)}" '
            f'x2="256" y2="{number(512 - edge)}"><stop offset="0" stop-color="#ffffff" stop-opacity="0.5"/>'
            '<stop offset="0.4" stop-color="#ffffff" stop-opacity="0.08"/>'
            '<stop offset="1" stop-color="#ffffff" stop-opacity="0.2"/></linearGradient>'
        )
        rim = f'  <path d="{tile(radius - 1)}" fill="none" stroke="url(#rim)" stroke-width="2"/>\n'
    size = radius * 2 * (0.82 if small else 0.71)
    # The three sheets reach further right than left, so nudge by eye.
    left = 256 - size / 2 - (0 if small else size * 0.004)
    return square(
        f'  <path d="{outline}" fill="url(#tile)"/>\n{rim}' + placed(body, left, 256 - size / 2, size),
        definitions,
    )


def build_icons() -> None:
    # 206 of 256 is Apple's grid: 824 pixels of shape on a 1024 pixel canvas.
    write_asset("azdocs-app-icon-light", "azdocs", icon(206, "#4bb0ff", "#0a4fd2", ON_BLUE_TILE, small=False))
    write_asset("azdocs-app-icon-dark", "azdocs", icon(206, "#2c2e35", "#0f1013", ON_DARK_TILE, small=False))
    write_asset("azdocs-favicon", "azdocs", icon(256, "#4bb0ff", "#0a4fd2", ON_BLUE_TILE, small=True))


def wordmark(colour: str, x: float, baseline: float, size: float) -> str:
    cursor, letters = 0.0, []
    for _, advance, outline in WORDMARK:
        letters.append(f'<path d="{outline}" transform="translate({number(cursor)} 0)"/>')
        cursor += advance + WORDMARK_TRACKING
    return (
        f'  <g fill="{colour}" transform="translate({number(x)} {number(baseline)}) '
        f'scale({size / 1000:.4f})">{"".join(letters)}</g>'
    )


def build_lockups() -> None:
    for name, palette, colour in (("primary", ON_LIGHT, INK), ("reversed", ON_DARK, CANVAS_LIGHT)):
        definitions, body = colour_mark(palette)
        write_asset(
            f"azdocs-lockup-{name}",
            "azdocs",
            {
                "view_box": "0 0 640 256",
                "width": 2560,
                "height": 1024,
                "definitions": definitions,
                "body": placed(body, 18, 47, 162) + "\n" + wordmark(colour, 199, 174, 126),
            },
        )


def build_backgrounds() -> None:
    for name, canvas, colour, strength in (
        ("light", CANVAS_LIGHT, "#0a49c9", 0.07),
        ("dark", CANVAS_DARK, "#ffffff", 0.05),
    ):
        write_asset(
            f"azdocs-background-{name}",
            "azdocs",
            {
                "view_box": "0 0 1920 1080",
                "width": 3840,
                "height": 2160,
                "body": f'  <rect width="1920" height="1080" fill="{canvas}"/>\n'
                f'  <g opacity="{strength}">\n{placed(mono_mark(colour), 1010, -70, 1220)}\n  </g>',
            },
        )


def main() -> None:
    SVG_DIR.mkdir(parents=True, exist_ok=True)
    build_marks()
    build_icons()
    build_lockups()
    build_backgrounds()


if __name__ == "__main__":
    main()
