use super::*;
use model::Selection;
use std::{collections::BTreeSet, sync::Weak};

#[derive(Clone)]
pub(crate) struct ExplorerHistory {
    estate: Weak<Estate>,
    filters: Filters,
    selection: Selection,
    expanded_subs: BTreeSet<usize>,
    expanded_groups: BTreeSet<usize>,
    search: SharedString,
    scope_search: SharedString,
    local: SharedString,
    scroll: Point<Pixels>,
    tree_scroll: Point<Pixels>,
    breakdown: bool,
    pages: [usize; 2],
    nav: bool,
}

impl Explorer {
    pub(crate) fn history(&self, cx: &App) -> ExplorerHistory {
        ExplorerHistory {
            estate: Arc::downgrade(&self.model.estate),
            filters: self.model.filters.clone(),
            selection: self.model.selection.clone(),
            expanded_subs: self.model.expanded_subs.clone(),
            expanded_groups: self.model.expanded_groups.clone(),
            search: self.search.read(cx).value(),
            scope_search: self.scope_search.read(cx).value(),
            local: self.local.read(cx).value(),
            scroll: self.scroll.0.borrow().base_handle.offset(),
            tree_scroll: self.tree_scroll.0.borrow().base_handle.offset(),
            breakdown: self.breakdown,
            pages: self.pages,
            nav: self.nav,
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
        self.model.expanded_subs = history.expanded_subs;
        self.model.expanded_groups = history.expanded_groups;
        self.model.tree(&history.scope_search);
        self.model.filter();
        self.breakdown = history.breakdown;
        self.pages = history.pages;
        self.nav = history.nav;
        for (input, value) in [
            (&self.search, history.search),
            (&self.scope_search, history.scope_search),
            (&self.local, history.local),
        ] {
            if input.read(cx).value() != value {
                input.update(cx, |s, cx| s.set_value(value, window, cx));
            }
        }
        for (handle, offset) in [
            (&self.scroll, history.scroll),
            (&self.tree_scroll, history.tree_scroll),
        ] {
            let mut state = handle.0.borrow_mut();
            state.deferred_scroll_to_item = None;
            state.base_handle.set_offset(offset);
        }
        if self.model.selection.active.is_some() {
            self.table_focus.focus(window, cx);
        }
        cx.notify();
    }
}
