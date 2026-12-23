# Mark usage

## Choosing an asset

| Context | Asset |
|---|---|
| Website header, README, slide | `azdocs-lockup-primary.svg`, or `-reversed` on dark |
| Desktop sidebar, toolbar, footer | `azdocs-mark-small-primary.svg` in light mode, `-reversed` in dark |
| Desktop About and empty states | `azdocs-mark-primary.svg` in light mode, `azdocs-mark-reversed.svg` in dark |
| Browser tab, avatar, small tile | `azdocs-favicon.svg` |
| Dock, Start menu, launcher | `azdocs-app-icon-light.svg` |
| PDF and Word cover | `azdocs-mark-primary.svg` on light, `azdocs-mark-mono-paper.svg` on a dark cover |
| Slide or social background | Matching `azdocs-background-*.svg` |
| One-colour print | Matching `azdocs-mark-mono-*.svg` |

Use the lockup when the reader needs the name. Use the mark alone when azdocs is
already named nearby.

## Construction

1. A front sheet that leans right, and two that lean left behind it, together
   forming a capital **A**.
2. One round dot, the signal, between the feet of the A.
3. A soft shadow where one sheet lies over the next.

The small mark has two sheets and a bigger dot. It is a separate drawing, not a
scaled copy: under about 28 pixels the third sheet blurs into the second.

## Clear space and smallest sizes

The dot's diameter is the clear-space unit, **x**. Keep one x clear on every side.

| Asset | Smallest size |
|---|---|
| Mark | 28px |
| Small mark | 16px |
| App icon | 48px |
| Favicon | 16px |
| Lockup | 140px wide |

Never crop the mark. Only the supplied backgrounds do that.

## Colour

| Part | On light | On dark | On the blue tile |
|---|---|---|---|
| Front sheet | `#2f8dff` → `#0a49c9` | `#ffffff` → `#e3efff` | `#ffffff` → `#e3efff` |
| Middle sheet | `#1573dd` → `#5ad0ff` | `#a8d0ff` → `#78b0ff` | `#cfe5ff` → `#a3c4f7` |
| Back sheet | `#8fcaff` → `#c5e9ff` | `#4c86dc` → `#3a6cc0` | `#96c8fc` → `#6c98ea` |
| Signal | `#ff7a3d` | `#ffb35c` | `#ffb35c` |

The tile runs from `#4bb0ff` to `#0a4fd2`, or `#2c2e35` to `#0f1013` when dark.
The name is `#1d1d1f` on light and `#f5f5f7` on dark.

These colours belong to the artwork. They are not interface colours, so they do
not go in `tokens.css`, and the mark is never tinted to match a theme. The dot
does not show severity: it stays the same whatever an estate contains.

## Backgrounds

- Put the primary mark on white or a quiet light surface, and the reversed one on
  a quiet dark surface.
- On a strong colour, including a customer's brand colour, use a mono mark.
- Keep the mark off photographs and diagrams.
- In the supplied backgrounds, keep text in the left half.

## Wordmark

The lockup sets the mark beside the full name, `azdocs`, in Inter at weight 680,
drawn as outlines. The first mark stood in for the letter A and was followed by
`zdocs`. This one does not: always write the whole name.

## Accessibility

- Where visible text already names azdocs, give the mark an empty alt value.
- Where the mark is the only name, use `alt="azdocs"`.

## Do not

- stretch, rotate, tint or outline the mark;
- remove the dot, move it, or recolour it to show a status;
- add sheets, a crossbar, a cloud, a shield or a tick;
- add a second tile behind an app icon;
- redraw it as the official Azure logo, or remove the dot so that it resembles it.

## App packages

`packaging/` holds the formats each system needs, made by
`tools/build_icons.py` from the same SVGs: `macos/AppIcon.icns`,
`windows/AppIcon.ico` and `linux/icon.png`.

macOS gets no 16 or 32 pixel drawing on purpose. Recent versions put those on a
grey plate, and scale a larger drawing down cleanly when they are missing.

## Brand distinction

This is an original azdocs mark. It hints at Azure, because azdocs documents Azure
estates, but azdocs is not a Microsoft product. Never use the mark beside the
Microsoft wordmark or describe it as an official Azure mark. No trademark search
has been done: arrange one before relying on the mark commercially.
