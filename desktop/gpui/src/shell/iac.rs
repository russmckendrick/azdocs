//! Infrastructure as code: the estate written out in three languages, to look
//! through and to save. The library writes it; this holds what is open.
use super::*;
use azdocs::{
    cli::IacFormat,
    iac::{self, GeneratedBundle, IacContext},
    report::ReportScope,
};
use gpui_kit::component::{ActiveTheme, scroll::ScrollableElement};
use std::{ops::Range, path::PathBuf};

mod highlight;
mod page;

const FORMATS: [IacFormat; 3] = [IacFormat::Bicep, IacFormat::Terraform, IacFormat::Azcli];

/// A place in the files: which one, and the line in it.
type Place = (usize, usize);

/// The estate in one language.
#[derive(Default)]
struct Made {
    bundle: GeneratedBundle,
    /// Lines in each file.
    lines: Vec<usize>,
    /// What has to be filled in by hand before it can be deployed.
    blanks: Vec<Place>,
    /// Why there is nothing here.
    problem: Option<String>,
}

impl Made {
    fn new(bundle: GeneratedBundle) -> Self {
        let mut blanks = vec![];
        let mut lines = vec![];
        for (file, made) in bundle.files.iter().enumerate() {
            let mut count = 0;
            for line in made.content.lines() {
                // With the colon: the note at the top speaks of them too.
                if line.contains("TODO:") {
                    blanks.push((file, count));
                }
                count += 1;
            }
            lines.push(count);
        }
        Self {
            bundle,
            lines,
            blanks,
            problem: None,
        }
    }

    fn all(estate: &Estate, scope: &ReportScope) -> Vec<Self> {
        let snapshot = estate.snapshot();
        let ctx = IacContext::from_parts(
            snapshot.id.clone(),
            snapshot.date.clone(),
            snapshot.tenant.clone(),
            estate.source_subs.clone(),
            estate.source_groups.clone(),
            estate.rows.iter().map(|row| row.resource.clone()).collect(),
            estate.edges.clone(),
            scope,
        );
        [
            Ok(iac::bicep::render(&ctx)),
            iac::terraform::render(&ctx),
            iac::azcli::render(&ctx),
        ]
        .into_iter()
        .map(|made| match made {
            Ok(bundle) => Self::new(bundle),
            Err(error) => Self {
                problem: Some(error.to_string()),
                ..Self::default()
            },
        })
        .collect()
    }

    /// The next place to fill in after `from`, and from the start after the last.
    fn next_blank(&self, from: Option<Place>) -> Option<Place> {
        self.blanks
            .iter()
            .find(|place| from.is_none_or(|from| **place > from))
            .or_else(|| self.blanks.first())
            .copied()
    }
}

pub(super) struct IacWorkspace {
    estate: Arc<Estate>,
    format: IacFormat,
    subscription: Option<usize>,
    group: Option<usize>,
    /// In the order of `FORMATS`. Empty until first written.
    made: Vec<Made>,
    /// Set while the scope is being written out, when `made` is of the last one.
    making: Option<Task<()>>,
    /// Whether the scope has changed since.
    stale: bool,
    selected_file: usize,
    open_tabs: Vec<usize>,
    lines: Vec<String>,
    /// The longest line, which sets how far the code scrolls sideways.
    longest: usize,
    selected_line: Option<usize>,
    /// Whether the list of files is open. Unset, it is when there is room.
    show_files: Option<bool>,
    file_scroll: ScrollHandle,
    code_scroll: UniformListScrollHandle,
    destination: Option<PathBuf>,
    saving: bool,
    /// How many files went where, or what went wrong.
    saved: Option<Result<(usize, PathBuf), String>>,
    copied: bool,
}

impl IacWorkspace {
    pub(super) fn new(estate: Arc<Estate>, _win: &mut Window, _cx: &mut Context<Self>) -> Self {
        Self {
            estate,
            format: IacFormat::Bicep,
            subscription: None,
            group: None,
            made: vec![],
            making: None,
            stale: true,
            selected_file: 0,
            open_tabs: vec![],
            lines: vec![],
            longest: 0,
            selected_line: None,
            show_files: None,
            file_scroll: ScrollHandle::new(),
            code_scroll: UniformListScrollHandle::new(),
            destination: None,
            saving: false,
            saved: None,
            copied: false,
        }
    }

    /// The page is in view, so what it shows has to be there.
    pub(super) fn activate(&mut self, cx: &mut Context<Self>) {
        if self.stale {
            self.write(cx);
        }
    }

    pub(super) fn set_scope(&mut self, scope: explorer::Scope) {
        let (subscription, group) = match scope {
            explorer::Scope::All => (None, None),
            explorer::Scope::Subscription(i) => (Some(i), None),
            explorer::Scope::Group(i) => (self.home(i), Some(i)),
        };
        if (self.subscription, self.group) != (subscription, group) {
            (self.subscription, self.group) = (subscription, group);
            self.stale = true;
        }
    }

    /// The subscription a group is in.
    fn home(&self, group: usize) -> Option<usize> {
        let id = &self.estate.groups[group].subscription;
        self.estate.subscriptions.iter().position(|v| v.id == *id)
    }

    fn scope(&self) -> ReportScope {
        let e = &self.estate;
        ReportScope {
            subscription: self.subscription.map(|i| e.subscriptions[i].id.clone()),
            resource_group: self.group.map(|i| e.groups[i].name.clone()),
            min_severity: None,
        }
    }

    fn choose(
        &mut self,
        subscription: Option<usize>,
        group: Option<usize>,
        cx: &mut Context<Self>,
    ) {
        self.group = group;
        self.subscription = group.map_or(subscription, |group| self.home(group));
        self.write(cx);
    }

    /// Write the scope out in every language. What is there stays until then.
    fn write(&mut self, cx: &mut Context<Self>) {
        self.stale = false;
        self.saved = None;
        let estate = self.estate.clone();
        let scope = self.scope();
        self.making = Some(cx.spawn(async move |this, cx| {
            let made = cx
                .background_spawn(async move {
                    let work = move || Made::all(&estate, &scope);
                    // Tests keep to one thread.
                    if cfg!(test) {
                        work()
                    } else {
                        crate::work::deep(work)
                    }
                })
                .await;
            let _ = this.update(cx, |s, cx| {
                s.making = None;
                s.made = made;
                s.open_first();
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn made(&self) -> Option<&Made> {
        let ix = FORMATS.iter().position(|format| *format == self.format)?;
        self.made.get(ix)
    }

    fn files(&self) -> &[iac::GeneratedFile] {
        self.made().map_or(&[], |made| &made.bundle.files)
    }

    fn set_format(&mut self, format: IacFormat, cx: &mut Context<Self>) {
        if self.format != format {
            self.format = format;
            self.saved = None;
            self.open_first();
            cx.notify();
        }
    }

    fn open_first(&mut self) {
        self.open_tabs = if self.files().is_empty() {
            vec![]
        } else {
            vec![0]
        };
        self.file_scroll.set_offset(Point::default());
        self.read(0);
    }

    fn read(&mut self, file: usize) {
        self.selected_file = file;
        self.selected_line = None;
        self.copied = false;
        self.lines = self
            .files()
            .get(file)
            .map(|file| file.content.lines().map(str::to_owned).collect())
            .unwrap_or_default();
        self.longest = (0..self.lines.len())
            .max_by_key(|ix| self.lines[*ix].chars().count())
            .unwrap_or(0);
        self.code_scroll.scroll_to_item(0, ScrollStrategy::Top);
    }

    fn select_file(&mut self, file: usize, cx: &mut Context<Self>) {
        if file < self.files().len() {
            if !self.open_tabs.contains(&file) {
                self.open_tabs.push(file);
            }
            self.read(file);
            cx.notify();
        }
    }

    fn close_tab(&mut self, file: usize, cx: &mut Context<Self>) {
        if self.open_tabs.len() > 1
            && let Some(pos) = self.open_tabs.iter().position(|open| *open == file)
        {
            self.open_tabs.remove(pos);
            if self.selected_file == file {
                self.read(self.open_tabs[pos.min(self.open_tabs.len() - 1)]);
            }
            cx.notify();
        }
    }

    fn next_blank(&mut self, cx: &mut Context<Self>) {
        let from = self.selected_line.map(|line| (self.selected_file, line));
        // With no line picked, the file that is open comes first.
        let from = from.or_else(|| Some((self.selected_file.checked_sub(1)?, usize::MAX)));
        let Some((file, line)) = self.made().and_then(|made| made.next_blank(from)) else {
            return;
        };
        if file != self.selected_file {
            self.select_file(file, cx);
        }
        self.selected_line = Some(line);
        self.code_scroll
            .scroll_to_item(line, ScrollStrategy::Center);
        cx.notify();
    }

    fn copy_file(&mut self, cx: &mut Context<Self>) {
        if let Some(file) = self.files().get(self.selected_file) {
            let text = file.content.clone();
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            self.copied = true;
            cx.notify();
        }
    }

    /// Ask where to write, and then write when that is what the ask was for.
    fn choose_folder(&mut self, then: bool, win: &mut Window, cx: &mut Context<Self>) {
        let ask = cx.prompt_for_paths(PathPromptOptions {
            directories: true,
            files: false,
            multiple: false,
            prompt: None,
        });
        cx.spawn_in(win, async move |this, cx| {
            if let Ok(Ok(Some(mut paths))) = ask.await
                && let Some(path) = paths.pop()
            {
                let _ = this.update(cx, |s, cx| {
                    s.destination = Some(path);
                    s.saved = None;
                    if then {
                        s.save(cx);
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let (Some(folder), Some(made)) = (self.destination.clone(), self.made()) else {
            return;
        };
        let bundle = made.bundle.clone();
        self.saving = true;
        self.saved = None;
        cx.spawn(async move |this, cx| {
            let saved = cx
                .background_spawn(async move {
                    let written = iac::write_bundle(&bundle, &folder)
                        .map_err(|error| error.to_string())?
                        .written_files;
                    // Each language has a folder of its own in there.
                    let shown = written.first().and_then(|path| path.parent());
                    Ok((written.len(), shown.unwrap_or(&folder).to_owned()))
                })
                .await;
            let _ = this.update(cx, |s, cx| {
                s.saving = false;
                s.saved = Some(saved);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    // By name: with a glob, GPUI's own `test` would stand in for Rust's.
    use super::{GeneratedBundle, Made, Route};
    use azdocs::iac::GeneratedFile;

    fn made(files: &[&str]) -> Made {
        Made::new(GeneratedBundle {
            files: files
                .iter()
                .enumerate()
                .map(|(i, content)| GeneratedFile {
                    path: format!("bicep/{i}.bicep"),
                    content: (*content).to_owned(),
                })
                .collect(),
            ..GeneratedBundle::default()
        })
    }

    #[test]
    fn unit_next_blank_goes_through_every_file_and_starts_again() {
        let made = made(&[
            "// review TODO comments\n// TODO: a password",
            "param x string",
            "x\n// TODO: a name\n// TODO: a size",
        ]);
        assert_eq!(made.lines, [2, 1, 3]);
        assert_eq!(made.blanks, [(0, 1), (2, 1), (2, 2)]);
        let mut at = None;
        let visited: Vec<_> = (0..4)
            .map(|_| {
                at = made.next_blank(at);
                at.unwrap()
            })
            .collect();
        assert_eq!(visited, [(0, 1), (2, 1), (2, 2), (0, 1)]);
    }

    #[test]
    fn unit_next_blank_is_none_when_nothing_is_missing() {
        assert_eq!(made(&["param x string"]).next_blank(None), None);
    }

    #[gpui_kit::test]
    fn unit_export_writes_the_group_that_was_in_view(cx: &mut gpui_kit::TestAppContext) {
        use crate::shell::tests::{go, open};
        use gpui_kit::{AppContext, test::TestWindowExt};
        let folder = tempfile::tempdir().unwrap();
        let (window, shell) = open(cx, 1300.);
        let iac = cx
            .update_window(window, |_, win, cx| {
                win.render_frame(cx);
                go(&shell, Route::Estate, win, cx);
                let ws = shell.read(cx).workspace.as_ref().unwrap();
                let (explorer, iac) = (ws.explorer.clone(), ws.iac.clone());
                let named = |group: &crate::data::Group| group.name == "rg-app";
                let ix = ws.estate.groups.iter().position(named).unwrap();
                explorer.update(cx, |e, cx| e.group(ix, win, cx));
                go(&shell, Route::Iac, win, cx);
                iac
            })
            .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            iac.update(cx, |s, _| s.destination = Some(folder.path().to_owned()));
            win.render_frame(cx);
            assert!(win.find("iac-reset-scope").visible());
            win.click("iac-export-folder", cx);
        })
        .unwrap();
        cx.run_until_parked();

        let modules = folder.path().join("bicep/modules");
        let written: Vec<_> = std::fs::read_dir(modules)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(written, ["rg_app.bicep"]);
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            assert!(win.find("iac-reveal").visible());
        })
        .unwrap();
    }
}
