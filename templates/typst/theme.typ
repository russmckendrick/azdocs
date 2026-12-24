// Design system for the PDF report. Every value comes from the resolved theme
// (`sys.inputs.theme`, produced by src/report/theme.rs); this file only
// implements the closed set of layout strategies a theme file can choose
// between. Nothing here knows a theme's name.

#let theme = json(bytes(sys.inputs.theme))
// Every word this file prints comes from the resolved labels
// (`sys.inputs.labels`, produced by src/labels); nothing here is English.
#let labels = json(bytes(sys.inputs.labels))
#let icons = json(bytes(sys.inputs.icons))

#let pal = theme.palette
#let typ = theme.typography
#let lay = theme.layout

#let primary = rgb(pal.primary)
#let primary-dark = rgb(pal.primary_dark)
#let primary-tint = rgb(pal.primary_tint)
#let accent = rgb(pal.accent)
#let on-primary = rgb(pal.on_primary)
#let band = rgb(pal.band)
#let on-band = rgb(pal.on_band)
#let ink = rgb(pal.ink)
#let muted = rgb(pal.muted)
#let rule = rgb(pal.rule)
#let zebra = rgb(pal.zebra)
#let panel = rgb(pal.card)

#let rule-stroke = lay.rule_pt * 1pt + rule
#let radius = lay.radius_pt * 1pt

// ------------------------------------------------------------- text bits ----

// Stringify any JSON value for a table cell.
#let cell(v) = {
  if v == none { "" } else if type(v) == str { v } else if type(v) == bool {
    if v { "true" } else { "false" }
  } else if type(v) == int or type(v) == float { str(v) } else { repr(v) }
}

// ARM ids, URLs and resource names have no spaces, so a long one would push a
// table column past the page edge. Offering a zero-width break after each
// separator, and where a joined-up name starts its next word, lets them wrap
// inside the cell instead.
#let breakable(s, max-span: 12) = {
  // Prose keeps its words whole; only a name this long needs the help.
  let joined = s.split(" ").any(word => word.len() > 16)
  let out = ""
  let span = 0
  let before = ""
  for ch in s {
    if joined and span > 2 and ch >= "A" and ch <= "Z" and before >= "a" and before <= "z" {
      out += "\u{200B}"
      span = 0
    }
    before = ch
    out += ch
    span += 1
    if ch == " " { span = 0 }
    if ch == "/" or ch == "-" or ch == "." or ch == "_" or span >= max-span {
      out += "\u{200B}"
      span = 0
    }
  }
  out
}

#let mono(body, size: none) = text(
  font: typ.mono,
  size: if size == none { typ.small_pt * 1pt } else { size },
  body,
)

#let external-link(url, display-url, size: typ.small_pt * 1pt, max-span: 12) = link(url, grid(
  columns: (auto, 1fr),
  column-gutter: 4pt,
  align: top,
  image("/external-link.svg", width: size),
  text(font: typ.sans, size: size, style: "normal", fill: accent, breakable(display-url, max-span: max-span)),
))

#let display(body, size, weight: typ.heading_weight, fill: ink) = text(
  font: typ.serif,
  size: size,
  weight: weight,
  fill: fill,
  body,
)

// ----------------------------------------------------------------- pages ----

#let runs(items) = {
  for run in items {
    if run.style == "mono" {
      mono(breakable(run.text))
    } else if run.style == "strong" {
      text(weight: "semibold", run.text)
    } else {
      run.text
    }
  }
}

// Bold type wants tighter setting as it grows; regular type does not.
#let display-heading(body, size, fill) = text(
  font: typ.serif,
  size: size * 1pt,
  weight: typ.heading_weight,
  tracking: if typ.heading_weight > 500 { -0.018em } else { 0em },
  fill: fill,
  body,
)

/// A page opens with the part of the report it belongs to, a bold title and a
/// sentence saying what it shows.
#let page-title(item) = {
  pagebreak(weak: true)
  block(above: 0pt, below: 8pt, sticky: true,
    text(size: typ.stat_label_pt * 1pt, weight: "semibold", fill: accent, item.section))
  [
    // Set from the body, not from `it`: the document-wide rule would add its
    // own space above, and the title belongs with the line over it.
    #show heading.where(level: 1): it => block(above: 0pt, below: 0pt, sticky: true,
      display-heading(it.body, typ.h1_pt, primary))
    #heading(level: 1, item.title)#label(item.id)
  ]
  if item.lead.len() == 0 {
    block(above: 0pt, below: 0pt, height: 6pt, sticky: true)
  } else {
    block(above: 10pt, below: 16pt, width: 94%,
      text(size: typ.base_pt * 1pt, fill: ink.lighten(14%), runs(item.lead)))
  }
}

/// The space between two panels down a page, matching `figure::GAP`.
#let panel-gap = 14 * 0.25mm

/// Charts carry their own titles, so a figure prints no caption. The same
/// information travels as alternative text.
#let chart-row(item) = block(above: panel-gap, below: panel-gap, breakable: false,
  image("/charts/" + item.slug + ".svg", width: 100%, alt: item.alt))

/// A diagram under its own heading, kept with it.
#let picture(item) = {
  let head = {
    if item.id == "" { heading(level: 2, item.title) } else [#heading(level: 2, item.title)#label(item.id)]
    if item.lead != "" {
      block(above: 0pt, below: 8pt, sticky: true, text(size: typ.base_pt * 1pt, fill: ink.lighten(14%), item.lead))
    }
    if item.note != "" {
      block(above: 0pt, below: 8pt, sticky: true, text(size: 8pt, fill: muted, breakable(item.note)))
    }
  }
  if item.slug == none {
    // Whatever it introduces comes next, so it may not end a page.
    block(above: 18pt, below: 8pt, width: 100%, sticky: true, head)
  } else {
    block(above: 16pt, below: panel-gap, breakable: false, width: 100%, {
      head
      image("/diagrams/" + item.slug + ".svg", width: 100%)
    })
  }
}

/// The parts of a long report, each page with what it holds and its number.
#let contents-list(parts) = {
  v(6pt)
  for part in parts {
    block(above: 18pt, below: 7pt, sticky: true,
      text(size: typ.h3_pt * 1pt, weight: "semibold", fill: primary, part.title))
    grid(
      columns: (45%, 1fr, 24pt),
      align: horizon,
      column-gutter: 10pt,
      row-gutter: 8pt,
      ..part.items.map(item => (
        link(label(item.target), text(size: typ.base_pt * 1pt, fill: accent, item.title)),
        text(size: typ.small_pt * 1pt, fill: muted, item.detail),
        align(right, text(size: typ.base_pt * 1pt, fill: muted,
          context counter(page).at(label(item.target)).first())),
      )).flatten()
    )
  }
}

/// Everything recorded about one resource, on a panel of its own.
#let record(item) = {
  let size = 8pt
  let name(value) = text(size: size, fill: muted, value)
  let words(values) = text(size: size, values.map(value => {
    let body = breakable(value.text, max-span: 18)
    if value.target == none { body } else { link(label(value.target), text(fill: accent, body)) }
  }).join(text(fill: muted, "  ·  ")))
  let cells = item.settings.map(entry => (name(entry.label), words(entry.values))).flatten()
  // An odd one out leaves its half of the row empty.
  let gap = if calc.odd(item.settings.len()) { (none, none) } else { () }
  let rows = calc.ceil(item.settings.len() / 2) + item.wide.len()
  let across(entries) = entries.map(entry => (name(entry.label), grid.cell(colspan: 3, words(entry.values)))).flatten()
  let spacing = (columns: (22%, 1fr, 22%, 1fr), column-gutter: 8pt, row-gutter: 4.5pt)
  // The last lines move together, so an id never starts a page alone.
  let last = calc.min(3, item.wide.len())
  let tail = item.wide.slice(item.wide.len() - last)
  let path = icons.at(item.icon, default: "")
  // A header, so a record that runs on to another page says there whose it is.
  let head = grid.header(repeat: true, grid.cell(colspan: 4, pad(bottom: 2.5pt, grid(
    columns: (auto, 1fr), column-gutter: 7pt, align: horizon,
    if path != "" { image(path, height: 13pt) },
    [#text(size: typ.base_pt * 1pt, weight: "semibold", breakable(item.name, max-span: 18))#h(8pt)#text(size: size, fill: muted, item.detail)],
  ))))
  [#block(above: 6pt, below: 0pt, width: 100%, fill: panel, radius: radius,
    inset: (x: 12pt, y: 8pt), breakable: rows > 9, {
      grid(
        ..spacing,
        head,
        ..cells, ..gap, ..across(item.wide.slice(0, item.wide.len() - last)),
        grid.cell(colspan: 4, breakable: false, grid(..spacing, ..across(tail))),
      )
    })#label(item.id)]
}

/// What to do first: each with the icon of what it is about.
#let action-list(items) = block(above: 4pt, below: 12pt, width: 100%, {
  for (index, item) in items.enumerate() {
    if index > 0 { line(length: 100%, stroke: rule-stroke) }
    let path = icons.at(item.icon, default: "")
    block(above: 10pt, below: 10pt, breakable: false, width: 100%, grid(
      columns: (24pt, 1fr), column-gutter: 10pt,
      if path != "" { image(path, width: 23pt) },
      {
        block(below: 6.5pt, link(label(item.target),
          text(size: 12.5pt, weight: "semibold", fill: ink, breakable(item.title, max-span: 18))))
        text(size: typ.base_pt * 1pt, fill: ink.lighten(14%), breakable(item.detail, max-span: 18))
      },
    ))
  }
})

/// One check: its title, what it found, why that matters and how to fix it.
/// The table of what it affects comes next, so this may not end a page.
#let check(item) = {
  let words(body) = { set par(leading: 0.55em); text(size: typ.small_pt * 1pt, body) }
  let card(title, body, height) = block(width: 100%, height: height, fill: panel, radius: radius, inset: 12pt, {
    block(above: 0pt, below: 7pt, text(size: 10pt, weight: "semibold", title))
    body
  })
  let why = words(item.why)
  let fix = {
    grid(columns: (11pt, 1fr), row-gutter: 5.5pt,
      ..item.steps.enumerate().map(((index, step)) => (
        words(text(fill: muted, str(index + 1))), words(step),
      )).flatten())
    if item.source != none {
      block(above: 9pt, below: 0pt, text(size: 8pt, link(item.source.url, item.source.title)))
    }
  }
  block(above: 24pt, below: panel-gap, breakable: false, sticky: true, width: 100%, {
    {
      show heading.where(level: 2): it => block(above: 0pt, below: 0pt, display-heading(it.body, typ.h2_pt, primary))
      grid(columns: (auto, 1fr), column-gutter: 7pt, align: horizon,
        circle(radius: 4.5pt, fill: rgb(item.color)),
        [#heading(level: 2, item.title)#label(item.id)])
    }
    block(above: 7pt, below: 10pt, text(size: typ.base_pt * 1pt, fill: ink.lighten(14%), runs(item.lead)))
    // Both cards take the height of the taller.
    layout(size => {
      let width = (size.width - panel-gap) / 2
      let tall = calc.max(..((item.why_title, why), (item.fix_title, fix)).map(((title, body)) =>
        measure(block(width: width, card(title, body, auto))).height))
      grid(columns: (1fr, 1fr), column-gutter: panel-gap,
        card(item.why_title, why, tall), card(item.fix_title, fix, tall))
    })
  })
}

/// Photographs two to a row, each over its address and owner.
#let gallery(items) = block(above: panel-gap, below: 12pt, grid(
  columns: (1fr, 1fr),
  column-gutter: 12pt,
  row-gutter: 13pt,
  ..items.map(item => block(breakable: false, width: 100%)[
    #block(clip: true, radius: radius, stroke: rule-stroke, below: 5pt,
      image("/websites/" + item.slug + ".png", width: 100%))
    #text(size: 8.5pt, weight: "semibold", breakable(item.caption)) \
    #text(size: 8pt, fill: muted, breakable(item.detail))
  ]),
))

// ---------------------------------------------------------------- tables ----

// Header cell styling per table strategy.
#let header-cell(label, max-span: 12) = {
  let content = text(
    size: typ.table_header_pt * 1pt,
    weight: "semibold",
    fill: if lay.table == "solid-header" { on-primary } else if lay.table == "card" { muted } else { ink },
    breakable(label, max-span: max-span),
  )
  if lay.table == "solid-header" {
    table.cell(fill: primary, content)
  } else if lay.table == "banded" {
    table.cell(fill: primary-tint, content)
  } else {
    table.cell(content)
  }
}

#let table-stroke = if lay.table == "solid-header" {
  rule-stroke
} else if lay.table == "card" {
  // The panel already bounds the table; only the rows need telling apart.
  (_, y) => (top: if y == 0 { none } else { rule-stroke })
} else {
  // Horizontal rules only; vertical ones add noise to dense inventory tables
  // without helping the reader.
  (x, y) => (
    top: if y == 0 { rule-stroke } else { lay.rule_pt * 1pt + rule.lighten(30%) },
    bottom: rule-stroke,
    left: none,
    right: none,
  )
}

#let row-fill(_, y) = if lay.zebra_rows and calc.odd(y) { zebra } else { none }

#let empty-state(body) = block(below: 0.8em,
  text(size: typ.small_pt * 1pt, fill: muted, style: "italic", body),
)

#let table-value(value, mono-value: false, max-span: 12) = if mono-value {
  mono(breakable(value, max-span: max-span), size: typ.table_pt * 1pt)
} else {
  text(
    size: typ.table_pt * 1pt,
    breakable(value, max-span: max-span),
  )
}

/// Render a display-ready semantic table. Labels and JSON value formatting
/// have already been resolved by PrintDocument, so no report logic lives here.
#let cell-mark(mark) = if "icon" in mark {
  box(baseline: 20%, image(icons.at(mark.icon), height: typ.table_pt * 1.25pt))
} else {
  box(baseline: -8%, circle(radius: typ.table_pt * 0.31pt, fill: rgb(mark.dot)))
}

#let print-table(item) = {
  let (columns, rows, links) = (item.columns, item.rows, item.links)
  if columns.len() == 0 or rows.len() == 0 {
    return empty-state(labels.report.evidence.no_results)
  }
  let carded = lay.table == "card"
  // Narrow evidence columns must fit even unspaced property names and enums.
  // Measured columns already fit their words, so names break only where they
  // offer to.
  let max-span = if carded { 18 } else if columns.len() >= 4 { 1 } else { 12 }
  let inset = lay.table_inset_pt * 1pt
  let last = columns.len() - 1
  let title = if item.title != "" {
    block(below: if carded { 6pt } else { 5pt }, sticky: true,
      text(size: 10pt, weight: "semibold", item.title))
  }
  let note = if item.note != "" {
    block(above: 7pt, text(size: 8pt, fill: muted, item.note))
  }
  // A row is one fact: it moves to the next page whole.
  set table.cell(breakable: false)
  let body = table(
    columns: columns.map(column => column.weight * 1fr),
    align: (x, _) => if columns.at(x).end { right } else { left },
    inset: if carded {
      (x, _) => (
        left: if x == 0 { 0pt } else { inset },
        right: if x == last { 0pt } else { inset },
        y: inset,
      )
    } else { inset },
    stroke: table-stroke,
    fill: row-fill,
    table.header(repeat: true, ..columns.map(column => header-cell(column.label, max-span: max-span))),
    ..rows
      .enumerate().map(((row-index, row)) => row.enumerate().map(((index, value)) => {
        let column = columns.at(index)
        let target = links.find(entry => entry.row == row-index and entry.column == index)
        let mark = item.marks.find(entry => entry.row == row-index and entry.column == index)
        let content = table-value(value, mono-value: column.mono, max-span: max-span)
        let detail = item.details.find(entry => entry.row == row-index and entry.column == index)
        if detail != none {
          content = stack(spacing: 3pt, content, text(size: 8pt, fill: muted, breakable(detail.text, max-span: max-span)))
        }
        if mark != none {
          let sign = cell-mark(mark)
          // Centred on the first line without moving it, so every cell in the
          // row keeps one baseline.
          if detail == none and "icon" in mark {
            let line = typ.table_pt * 0.72pt
            sign = box(height: line, move(dy: (line - typ.table_pt * 1.25pt) / 2, sign))
          }
          content = grid(columns: (auto, 1fr), column-gutter: 5pt, align: top, sign, content)
        }
        if target == none { content }
        else if target.external { external-link(target.target, value, size: typ.table_pt * 1pt, max-span: max-span) }
        else { link(label(target.target), text(fill: accent, content)) }
      }))
      .flatten(),
  )
  if carded {
    block(above: panel-gap, below: panel-gap, width: 100%, fill: panel, radius: radius,
      inset: (x: 12pt, top: 12pt, bottom: 9pt), breakable: not item.keep_together,
      { title; body; note })
  } else {
    block(above: 0.25em, below: 0.85em, breakable: not item.keep_together, { title; body; note })
  }
}

// ----------------------------------------------------------------- stats ----

#let stat(value, label) = {
  let body = [
    #display(cell(value), typ.stat_value_pt * 1pt, fill: primary-dark) \
    #text(size: typ.stat_label_pt * 1pt, fill: muted)[#label]
  ]
  if lay.stat == "card" {
    block(
      fill: primary-tint,
      stroke: (top: 2pt + accent),
      radius: radius,
      inset: 8pt,
      width: 100%,
      body,
    )
  } else if lay.stat == "outline" {
    block(stroke: rule-stroke, radius: radius, inset: 8pt, width: 100%, body)
  } else {
    // Room for the tail of a comma.
    block(width: 100%, stack(spacing: 7.5pt,
      text(font: typ.serif, size: typ.stat_value_pt * 1pt, weight: typ.heading_weight,
        tracking: if typ.heading_weight > 500 { -0.03em } else { 0em }, fill: primary-dark, cell(value)),
      text(size: typ.stat_label_pt * 1pt, fill: muted, label)))
  }
}

#let stat-row(entries) = grid(
  columns: entries.map(_ => 1fr),
  gutter: 8pt,
  ..entries.map(e => stat(e.at(0), e.at(1))),
)

// ----------------------------------------------------------------- cover ----

#let cover-meta(cover) = text(size: typ.small_pt * 1pt, fill: muted)[
  #labels.common.cover.tenant #mono(breakable(cover.tenant)) · #labels.common.cover.snapshot #mono(breakable(cover.snapshot)) \
  #labels.common.cover.collected #cover.collected · #labels.common.cover.status #cover.status
]

// Logos are user-supplied at any aspect ratio, so constrain both axes.
#let cover-logo(logo-path, height: 2.4cm) = if logo-path != "" {
  image(logo-path, width: 6cm, height: height, fit: "contain")
}

#let cover-mark(mark-path) = if mark-path != "" {
  image(mark-path, width: 1.35cm, height: 1.35cm, fit: "contain")
}

// Theme cover artwork, an A4 SVG served by pdf.rs: behind the whole sheet for
// block and poster covers, cropped to the strip for a band cover.
#let has-cover-art = lay.cover_background != ""
#let cover-art = if has-cover-art {
  image("/cover-background.svg", width: 100%, height: 100%, fit: "stretch")
}

// A poster's title is set as large as its longest word allows.
#let poster-title(title) = layout(size => {
  let set-at(points, body) = text(
    font: typ.serif,
    size: points * 1pt,
    weight: typ.title_weight,
    tracking: typ.title_tracking_em * 1em,
    body,
  )
  let widest = calc.max(..title.split(" ").map(word => measure(set-at(typ.title_pt, word)).width))
  let points = if widest > size.width { typ.title_pt * (size.width / widest) } else { typ.title_pt }
  set par(leading: 0.24em)
  set-at(points, title)
})

#let poster-facts(facts) = grid(
  columns: facts.map(_ => auto),
  column-gutter: 34pt,
  ..facts.map(fact => [
    #text(size: 9pt, fact.label) \
    #text(size: 12pt, weight: "semibold", fact.value)
  ]),
)

#let cover(cover, branding, logo-path, primary-mark-path, on-dark-mark-path) = {
  let mark-path = if lay.cover in ("block", "poster") { on-dark-mark-path } else { primary-mark-path }
  if lay.cover == "poster" {
    page(footer: none, header: none, margin: (x: 45pt, top: 42pt, bottom: 45pt), fill: band, background: cover-art)[
      #set text(fill: on-band)
      #if mark-path != "" { image(mark-path, width: 47pt) }
      #v(1fr)
      #if logo-path != "" [#cover-logo(logo-path, height: 1.8cm) #v(0.8cm)]
      #poster-title(cover.title)
      #if cover.subtitle != "" [
        #v(12pt)
        #block(width: 88%, { set par(leading: 0.42em); text(size: typ.subtitle_pt * 1pt, cover.subtitle) })
      ]
      #v(28pt)
      #line(length: 100%, stroke: 0.75pt + on-band.transparentize(62%))
      #v(6pt)
      #poster-facts(cover.facts)
    ]
  } else if lay.cover == "block" {
    page(footer: none, header: none, margin: 0pt, fill: band, background: cover-art)[
      #v(1fr)
      #block(inset: (x: 3cm))[
        #if mark-path != "" [#cover-mark(mark-path) #v(0.55cm)]
        #if logo-path != "" [#cover-logo(logo-path) #v(0.8cm)]
        #display(cover.title, typ.title_pt * 1pt, weight: "regular", fill: on-band)
        #if cover.subtitle != "" [
          \ #v(0.2cm) #text(size: typ.subtitle_pt * 1pt, fill: on-band.transparentize(20%))[#cover.subtitle]
        ]
        #if cover.company != "" [
          \ #v(0.4cm) #text(size: typ.subtitle_pt * 1pt, fill: on-band)[#cover.company]
        ]
      ]
      #v(1fr)
      // The muted grey of cover-meta has no contrast on a saturated band, so
      // the block cover recolours it rather than dimming it further.
      #block(inset: (x: 3cm, bottom: 2.5cm), text(fill: on-band)[
        #text(size: typ.small_pt * 1pt)[
          #labels.common.cover.tenant #mono(breakable(cover.tenant)) ·
          #labels.common.cover.snapshot #mono(breakable(cover.snapshot)) \
          #labels.common.cover.collected #cover.collected · #labels.common.cover.status #cover.status
        ]
      ])
    ]
  } else {
    page(footer: none, header: none, margin: 0pt)[
      #block(width: 100%, height: lay.cover_band_pt * 1pt, fill: band, clip: true,
        if has-cover-art { image("/cover-background.svg", width: 100%) })
      #block(inset: (x: 2.5cm, top: 3cm))[
        #if mark-path != "" [#cover-mark(mark-path) #v(0.55cm)]
        #if logo-path != "" [#cover-logo(logo-path) #v(0.8cm)]
        #display(cover.title, typ.title_pt * 1pt, weight: "regular", fill: primary)
        #if cover.subtitle != "" [
          \ #v(0.2cm) #text(size: typ.subtitle_pt * 1pt, fill: muted)[#cover.subtitle]
        ]
        #if cover.company != "" [
          \ #v(0.4cm) #text(size: typ.subtitle_pt * 1pt, fill: ink)[#cover.company]
        ]
      ]
      #v(1fr)
      #block(inset: (x: 2.5cm, bottom: 2.5cm), cover-meta(cover))
    ]
  }
}

/// The sheet that opens a part. Behind a poster cover it wears artwork of its
/// own; elsewhere it is a quiet title page.
#let opener(item) = if lay.cover == "poster" {
  page(footer: none, header: none, margin: (x: 45pt, top: 42pt, bottom: 62pt), fill: band,
    background: if has-cover-art { image("/cover-" + item.tone + ".svg", width: 100%, height: 100%, fit: "stretch") },
  )[
    #set text(fill: on-band)
    #v(1fr)
    #poster-title(item.title)
    #v(12pt)
    #block(width: 88%, { set par(leading: 0.42em); text(size: typ.subtitle_pt * 1pt, item.subtitle) })
  ]
} else {
  page(footer: none, header: none)[
    #v(2fr)
    #align(center)[
      #display(item.title, typ.title_pt * 1pt, fill: ink)
      #v(0.7cm)
      #line(length: 40%, stroke: rule-stroke)
      #v(0.7cm)
      #text(size: typ.subtitle_pt * 1pt, fill: muted)[#item.subtitle]
    ]
    #v(3fr)
  ]
}

// --------------------------------------------------------------- chrome ----

/// Who the report is for, the day it describes, and which report this is.
#let quiet-footer(cover) = context {
  let small(body) = text(size: 7.5pt, fill: muted, body)
  grid(
    columns: (1fr, auto, 1fr),
    column-gutter: 8pt,
    small(cover.company),
    small(cover.dated),
    align(right, small[#cover.name #h(6pt) #counter(page).display()]),
  )
}

#let running-footer(branding) = context {
  let left = branding.footer + (
    if branding.company != "" { " · " + branding.company } else { "" }
  )
  grid(
    columns: (1fr, auto),
    text(size: typ.stat_label_pt * 1pt, fill: muted, left),
    text(
      size: typ.stat_label_pt * 1pt,
      fill: muted,
      counter(page).display(labels.report.pdf.page_counter, both: true),
    ),
  )
}

/// Document-wide rules. Applied once by report.typ via a show rule.
#let setup(branding, body) = {
  set text(font: typ.sans, size: typ.base_pt * 1pt, fill: ink, lang: labels.meta.lang)
  set par(leading: (typ.line_height - 1.0) * typ.base_pt * 1pt, justify: false)
  show raw: set text(font: typ.mono, size: typ.small_pt * 1pt)
  set page(paper: branding.page_size, margin: eval(branding.margin))

  set heading(numbering: if lay.heading_numbering { "1.1" } else { none })
  show heading.where(level: 1): it => block(
    above: 1.8em,
    below: if lay.table == "card" { 0.45em } else { 0.9em },
    display-heading(it, typ.h1_pt, primary),
  )
  show heading.where(level: 2): it => block(
    above: 1.5em,
    below: 0.6em,
    display-heading(it, typ.h2_pt, primary-dark),
  )
  show heading.where(level: 3): it => block(
    above: 1.2em,
    below: 0.5em,
    display-heading(it, typ.h3_pt, ink),
  )
  show link: set text(fill: accent)
  set figure(numbering: none, gap: 8pt)
  show figure.caption: set align(left)

  body
}
