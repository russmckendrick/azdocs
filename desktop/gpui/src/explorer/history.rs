use super::*;
use model::Selection;
use std::sync::Weak;

#[derive(Clone)]
pub(crate) struct ExplorerHistory {
    estate: Weak<Estate>,
    filters: Filters,
    selection: Selection,
    search: SharedString,
    local: SharedString,
    scroll: Point<Pixels>,
    tab: crate::record::Tab,
    breakdown: bool,
    filters_open: bool,
    pages: [usize; 2],
}

impl Explorer {
    pub(crate) fn history(&self, cx: &App) -> ExplorerHistory {
        ExplorerHistory {
            estate: Arc::downgrade(&self.model.estate),
            filters: self.model.filters.clone(),
            selection: self.model.selection.clone(),
            search: self.search.read(cx).value(),
            local: self.local.read(cx).value(),
            scroll: self.scroll.0.borrow().base_handle.offset(),
            tab: self.tab,
            breakdown: self.breakdown,
            filters_open: self.filters_open,
            pages: self.pages,
        }
    }

    pub(crate) fn restore(
        &mut self,
        history: ExplorerHistory,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Even a new snapshot of the same tenant can have different row indices.
        if !history.estate.ptr_eq(&Arc::downgrade(&self.model.estate)) {
            return;
        }
        self.model.filters = history.filters;
        self.model.selection = history.selection;
        self.model.filter();
        self.tab = history.tab;
        self.breakdown = history.breakdown;
        self.filters_open = history.filters_open;
        self.pages = history.pages;
        for (input, value) in [(&self.search, history.search), (&self.local, history.local)] {
            if input.read(cx).value() != value {
                input.update(cx, |s, cx| s.set_value(value, window, cx));
            }
        }
        {
            let mut state = self.scroll.0.borrow_mut();
            state.deferred_scroll_to_item = None;
            state.base_handle.set_offset(history.scroll);
        }
        if self.model.selection.active.is_some() {
            self.table_focus.focus(window, cx);
        }
        cx.notify();
    }
}
