// azdocs PDF report: a generic renderer for the semantic print document.
// Report composition lives in src/report/document.rs; this file only maps
// exhaustive block kinds onto the Typst design primitives in theme.typ.

#import "/theme.typ": *

#let print-doc = json(bytes(sys.inputs.document))
#let branding = json(bytes(sys.inputs.branding))
#let logo-path = sys.inputs.at("logo", default: "")
#let product-mark-primary = sys.inputs.at("product-mark-primary", default: "")
#let product-mark-on-dark = sys.inputs.at("product-mark-on-dark", default: "")

#set document(
  title: print-doc.cover.title,
  author: if print-doc.cover.company == "" { () } else { (print-doc.cover.company,) },
)

#show: body => setup(branding, body)

#cover(
  print-doc.cover,
  branding,
  logo-path,
  product-mark-primary,
  product-mark-on-dark,
)

#set page(
  footer: if lay.cover == "poster" { quiet-footer(print-doc.cover) } else { running-footer(branding) },
)

// One entry for each block kind. A chain of `else if` would nest a level for
// every kind, and small threads run out of stack that deep.
#let renderers = (
  page: page-title,
  opener: opener,
  picture: picture,
  contents: item => contents-list(item.parts),
  record: record,
  actions: item => action-list(item.items),
  check: check,
  gallery: item => gallery(item.items),
  figure: chart-row,
  statistics: item => {
    block(
      below: 15pt,
      stat-row(item.items.map(entry => (entry.value, entry.label))),
    )
  },
  table: print-table,
  empty_state: item => empty-state(item.text),
)

#for item in print-doc.blocks {
  renderers.at(item.kind)(item)
}
