//! Ubuntu's read-only package list. Keep DNF sessions, Fedora release
//! checks and privileged actions out of this view. Both the window and
//! --list use the same PackageKit snapshot.
use std::{collections::HashMap, rc::Rc, sync::Arc};

use olo_kit::{
    Cx, Element, IntoElement as _, Menu, MenuBar, ParentElement as _, Styled as _, View, div, metrics as m, px, style, theme,
    widgets::{Button, Column, ColumnListView, EmptyState, ListModel, StringView},
};
use olo_system::packages::{self, Package};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub(super) struct Row {
    name: String,
    arch: String,
    installed: Option<String>,
    new: String,
    repository: String,
    summary: String,
}

fn parts(p: &Package) -> Result<(&str, &str, &str, &str), String> {
    let mut fields = p.id.splitn(4, ';');
    match (fields.next(), fields.next(), fields.next(), fields.next()) {
        (Some(n), Some(v), Some(a), Some(r)) if !n.is_empty() && !v.is_empty() && !a.is_empty() => Ok((n, v, a, r)),
        _ => Err("PackageKit returned an incomplete package ID.".into()),
    }
}

fn rows(updates: &[Package], installed: &[Package]) -> Result<Vec<Row>, String> {
    let mut versions = HashMap::new();
    for p in installed {
        let (name, version, arch, _) = parts(p)?;
        versions.insert((name, arch), version);
    }
    let mut result = Vec::with_capacity(updates.len());
    for p in updates {
        let (name, version, arch, repo) = parts(p)?;
        result.push(Row {
            name: name.into(),
            arch: arch.into(),
            installed: versions.get(&(name, arch)).map(|v| (*v).into()),
            new: version.into(),
            repository: repo.into(),
            summary: p.summary.clone(),
        });
    }
    result.sort_by(|a, b| (&a.name, &a.arch).cmp(&(&b.name, &b.arch)));
    Ok(result)
}

fn read() -> Result<Vec<Row>, String> {
    let updates = packages::updates().map_err(|e| e.to_string())?;
    let mut names: Vec<_> = updates.iter().map(|p| p.name().to_owned()).collect();
    names.sort_unstable();
    names.dedup();
    let installed = packages::installed_versions(names).map_err(|e| e.to_string())?;
    rows(&updates, &installed)
}

pub(super) fn list() -> std::process::ExitCode {
    match read().and_then(|rows| serde_json::to_string_pretty(&rows).map_err(|e| e.to_string())) {
        Ok(json) => {
            println!("{json}");
            std::process::ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("olo-updates: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}

pub(super) struct Ubuntu {
    list: ListModel,
    rows: Arc<Vec<Row>>,
    busy: bool,
    error: Option<String>,
    notes: olo_kit_base::notify::Notifier,
}

#[derive(Clone)]
pub(super) enum Msg {
    Read,
    Loaded(Result<Arc<Vec<Row>>, String>),
}

impl Ubuntu {
    pub(super) fn new(cx: &mut Cx<Self>) -> Self {
        let mut view = Self { list: ListModel::new(false), rows: Arc::default(), busy: false, error: None, notes: olo_kit_base::notify::Notifier::with_events("OS Updates", "olo-updates", |_| {}) };
        view.message(Msg::Read, cx);
        view
    }

    fn packages(&self, cx: &mut Cx<Self>) -> Element {
        let columns: Rc<[Column]> = Rc::from(vec![
            Column::new("Package", 210.0),
            Column::new("Installed", 175.0),
            Column::new("Available", 175.0),
            Column::new("Architecture", 100.0),
            Column::new("Repository", 130.0),
            Column::new("Summary", 390.0),
        ]);
        let rows = self.rows.clone();
        let names = rows.clone();
        ColumnListView::new(cx, "ubuntu-updates", &self.list, columns, rows.len(), move |_: &Ubuntu, cell, g| {
            if let Some(r) = rows.get(cell.row) {
                let text = match cell.column {
                    0 => &r.name,
                    1 => r.installed.as_deref().unwrap_or("—"),
                    2 => &r.new,
                    3 => &r.arch,
                    4 => &r.repository,
                    _ => &r.summary,
                };
                cell.text(g, text.to_owned());
            }
        })
        .type_select(move |_: &Ubuntu, i| names.get(i).map(|r| r.name.clone().into()).unwrap_or_default())
        .into_element()
    }
}

impl View for Ubuntu {
    type Message = Msg;

    fn message(&mut self, message: Msg, cx: &mut Cx<Self>) {
        match message {
            Msg::Read if self.busy => return,
            Msg::Read => {
                self.busy = true;
                self.error = None;
                cx.work(|| read().map(Arc::new), Msg::Loaded);
            }
            Msg::Loaded(result) => {
                self.busy = false;
                match result {
                    Ok(rows) => {
                        self.notes.badge(rows.len() as u32);
                        self.list = ListModel::new(false);
                        self.rows = rows;
                    }
                    Err(e) => self.error = Some(e),
                }
            }
        }
        cx.invalidate();
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Self>) -> bool {
        if command != "check" {
            return false;
        }
        self.message(Msg::Read, cx);
        true
    }

    fn body(&mut self, cx: &mut Cx<Self>) -> Element {
        let bar = MenuBar::of(self, cx, |v, _| vec![Menu::new("File").app_items(None).item("Reload", "check").key("r").enabled(!v.busy).close_quit()]);
        let p = theme::palette();
        let body = if let Some(error) = &self.error {
            EmptyState::new("The packages can’t be read").icon("software-update").detail(error.clone()).into_element()
        } else if self.busy {
            EmptyState::new("Reading the packages…").icon("software-update").into_element()
        } else if self.rows.is_empty() {
            EmptyState::new("No updates in the local package lists").icon("software-update").into_element()
        } else {
            self.packages(cx)
        };
        let caption = match (self.busy, self.error.is_some(), self.rows.len()) {
            (true, _, _) | (_, true, _) => "Ubuntu".to_owned(),
            (_, _, 1) => "Ubuntu · 1 update".to_owned(),
            (_, _, n) => format!("Ubuntu · {n} updates"),
        };
        let panel = div().flex_1().min_h_0().flex().flex_col().gap(px(m::SPACING)).p(px(m::WINDOW_INSET)).child(StringView::new(caption)).child(div().flex_1().min_h_0().child(body)).child(
            div()
                .flex()
                .items_center()
                .gap(px(m::SPACING))
                .child(div().flex_1().min_w_0().child(StringView::new("Use Ubuntu’s Software Updater to install updates.").wrap(true).dim(true)))
                .child(Button::new("Reload").enabled(!self.busy).on_click(cx.msg(Msg::Read))),
        );
        div().size_full().flex().flex_col().bg(style::c(p.panel_background)).child(bar).child(panel).into_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pkg(id: &str) -> Package {
        Package { id: id.into(), installed: id.ends_with(";installed"), summary: "Example".into() }
    }

    #[test]
    fn pairs_multiarch_by_exact_arch_and_keeps_epoch() {
        let updates = [pkg("libc6;2:3.0;amd64;ubuntu"), pkg("libc6;2:3.0;i386;ubuntu"), pkg("data;4;all;")];
        let installed = [pkg("libc6;1:1.0;i386;installed"), pkg("libc6;1:2.0;amd64;installed")];
        let result = rows(&updates, &installed).unwrap();
        assert_eq!(result[0].installed, None);
        assert_eq!(result[1].installed.as_deref(), Some("1:2.0"));
        assert_eq!(result[2].installed.as_deref(), Some("1:1.0"));
        assert_eq!(result[1].new, "2:3.0");
        assert!(rows(&[pkg("partial;1;")], &[]).is_err());
        assert!(rows(&[], &[]).unwrap().is_empty());
    }
}
