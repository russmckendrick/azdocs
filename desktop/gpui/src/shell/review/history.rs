use super::*;
impl Review {
    pub(super) fn dates(&self, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let h = &w.desktop.history;
        let e = &self.estate;
        let bases = self.bases();
        let mut body = h_flex().gap_2().px_4().py_2();
        if !bases.is_empty() {
            let title = bases
                .iter()
                .find(|(_, _, s)| *s)
                .map(|(_, id, _)| {
                    e.history.iter().find(|o| &o.id == id).map_or_else(
                        || id.clone(),
                        |o| {
                            label(
                                &h.base_option,
                                &[("date", &o.date), ("count", &o.resources)],
                            )
                        },
                    )
                })
                .unwrap_or_default();
            body = body.child(
                h_flex()
                    .min_w_0()
                    .flex_1()
                    .gap_2()
                    .child(caption(&h.base, cx))
                    .child(picker(
                        plain("base").label(title).max_w(px(270.)),
                        bases,
                        cx.processor(|s, id, _, cx| s.fetch(id, cx)),
                    ))
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .child(label(&h.target, &[("date", &e.snapshot().date)])),
                    ),
            );
        } else {
            body = body.child(div().flex_1().child(e.snapshot().date.clone()));
        }
        body
    }
}
