//! olo-cats: Cyberspace's cats at a glance.
//!
//! The cats are ddp's working agents (Tava, Garuda, Naga, Nandi,
//! Mithuna): each takes turns on a host, pushes its work as a branch,
//! and a gate lands it on main. Their state is in ledgers on the cat
//! hosts and in origin's branches, shown until now by `cats` in a
//! terminal. This window shows the same on the desktop, in three parts
//! (ddp, 2026-12-13: "set up all three, go for deep integration in my
//! fork"):
//!
//! - Board: who herds, each cat's state, and what waits on a person:
//!   the branches reviewed and approved that no gate has landed.
//! - Usage: what the turns cost, in tokens, dollars and time, by cat,
//!   by topic and by day.
//! - Gate: every branch on origin the gate has not reached, approved
//!   ones first, oldest first.
//!
//! A double-click on any row of the lists opens that entry's details in
//! a window of its own (`detail` has what each shows), and the rows of
//! those windows open theirs in turn.
//!
//! It only reads (`data` has from where). `olo-cats --dump` prints what
//! the window would show; `--tab NAME` opens it on a tab.

mod data;
mod detail;
mod sexp;

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use data::{Snapshot, Usage};
use detail::{Spec, Target};
use olo_kit::{
    Cx, Element, IntoElement, ParentElement as _, ScrollHandle, SharedString, Styled as _, View, WindowOptions, div,
    instance::{self, Launch},
    metrics as m, px,
    widgets::{BBox, Button, Column, ColumnListView, ListModel, ScrollView, StatusBar, StringView, TabView, dashboard},
};

const APP_ID: &str = "olo-cats";
const TABS: [&str; 6] = ["Board", "By Cat", "By Topic", "By Day", "Gate", "Summary"];
/// How often the window looks for the reading it asked for.
const LOOK: Duration = Duration::from_millis(300);

struct Cats {
    tab: usize,
    snap: Option<Arc<Snapshot>>,
    reading: bool,
    /// Where the reading thread leaves what it read.
    arrived: Arc<Mutex<Option<Snapshot>>>,
    lists: [ListModel; 5],
    scroll: ScrollHandle,
}

#[derive(Clone)]
enum Msg {
    Tab(usize),
    Refresh,
    /// A row opened (double-clicked, or Return on it): the tab's list
    /// it is in, and which row.
    Open(usize, usize),
    Look,
}

impl Cats {
    fn new(tab: usize, cx: &mut Cx<Self>) -> Cats {
        let mut cats = Cats { tab, snap: None, reading: false, arrived: Arc::default(), lists: std::array::from_fn(|_| ListModel::new(false)), scroll: ScrollHandle::new() };
        cats.read(cx);
        cats
    }

    /// Reads everything again, off the window's thread: it asks the cat
    /// hosts over ssh, which takes seconds.
    fn read(&mut self, cx: &mut Cx<Self>) {
        if self.reading {
            return;
        }
        self.reading = true;
        let arrived = self.arrived.clone();
        std::thread::spawn(move || {
            let snap = data::fetch();
            *arrived.lock().unwrap_or_else(|e| e.into_inner()) = Some(snap);
        });
        cx.after(LOOK, Msg::Look);
    }

    fn status(&self) -> String {
        let reading = if self.reading { " Reading…" } else { "" };
        match &self.snap {
            None => "Reading the cats’ ledgers…".into(),
            Some(s) => {
                let unread: Vec<String> = s.unread.iter().map(|(host, why)| format!("{host} could not be read ({why})")).collect();
                let asof = data::age(data_now(), s.at);
                if unread.is_empty() { format!("As of {asof} ago, from {}.{reading}", s.hosts.join(" and ")) } else { format!("As of {asof} ago; {}.{reading}", unread.join("; ")) }
            }
        }
    }

    fn usage_list(&self, cx: &mut Cx<Self>, id: &'static str, model: usize, first: &'static str, rows: fn(&Snapshot) -> &Vec<(String, Usage)>) -> Element {
        let Some(snap) = self.snap.clone() else { return div().into_element() };
        let columns = vec![
            Column::new(first, 260.0).no_sort(),
            Column::new("Turns", 60.0).no_sort().right(),
            Column::new("Time", 80.0).no_sort().right(),
            Column::new("Input", 84.0).no_sort().right(),
            Column::new("Cached", 84.0).no_sort().right(),
            Column::new("Output", 76.0).no_sort().right(),
            Column::new("Reasoning", 84.0).no_sort().right(),
            Column::new("Cost", 84.0).no_sort().right(),
        ];
        let count = rows(&snap).len() + 1;
        let list = ColumnListView::new(cx, id, &self.lists[model], columns, count, move |_: &Cats, cell, g| {
            let all = rows(&snap);
            let (name, u) = match all.get(cell.row) {
                Some((name, u)) => (name.as_str(), u),
                None => ("All", &snap.total),
            };
            match cell.column {
                // (By Cat and By Topic begin with a cat's name; By Day with a day.)
                0 => cell.text(g, if model == 3 || cell.row >= all.len() { name.to_owned() } else { data::proper(name) }),
                1 => cell.text(g, u.turns.to_string()),
                2 => cell.text(g, data::hours(u.seconds)),
                3 => cell.text(g, data::tokens(u.input)),
                4 => cell.text(g, data::tokens(u.cached)),
                5 => cell.text(g, data::tokens(u.output)),
                6 => cell.text(g, data::tokens(u.reasoning)),
                // (Only some agents report a turn's cost: Hermes does.)
                7 => cell.text(g, if u.cost == 0.0 { "not recorded".to_owned() } else { data::dollars(u.cost) }),
                _ => {}
            }
        })
        .on_open(cx.msg_with(move |row: &usize| Msg::Open(model, *row)));
        div().flex_1().flex().flex_col().child(list).into_element()
    }

    fn board(&self, cx: &mut Cx<Self>) -> Element {
        let Some(snap) = self.snap.clone() else { return div().into_element() };
        if let Err(why) = &snap.summary {
            return note(format!("The cats’ state could not be read: {why}"));
        }
        let columns = vec![
            Column::new("Cat", 90.0).no_sort(),
            Column::new("Agent", 80.0).no_sort(),
            Column::new("Model set", 180.0).no_sort(),
            Column::new("State", 90.0).no_sort(),
            Column::new("Approved, not landed", 145.0).no_sort().right(),
            Column::new("Changes asked", 110.0).no_sort().right(),
            Column::new("Unreviewed", 90.0).no_sort().right(),
            Column::new("Awaiting the gate", 120.0).no_sort().right(),
        ];
        let rows = snap.clone();
        let figure = |n: Option<u64>| n.map_or_else(|| "?".to_owned(), |n| n.to_string());
        let list = ColumnListView::new(cx, "cats-board", &self.lists[0], columns, snap.cats.len(), move |_: &Cats, cell, g| {
            let c = &rows.cats[cell.row];
            match cell.column {
                0 => cell.text(g, c.name.clone()),
                1 => cell.text(g, c.product.clone()),
                2 => cell.text(g, rows.model_of(&c.name.to_lowercase(), "")),
                3 => cell.text(g, c.state.clone()),
                4 => cell.text(g, figure(c.approved)),
                5 => cell.text(g, figure(c.changes)),
                6 => cell.text(g, figure(c.unreviewed)),
                7 => cell.text(g, figure(c.awaiting)),
                _ => {}
            }
        })
        .on_open(cx.msg_with(|row: &usize| Msg::Open(0, *row)))
        .empty_text("cats --summary named no cats.");
        let approved: u64 = snap.cats.iter().filter_map(|c| c.approved).sum();
        let waits = if approved == 0 { "Nothing approved is waiting to be landed.".to_owned() } else { format!("{approved} approved branches wait for a gate run and your word to land.") };
        div()
            .flex_1()
            .flex()
            .flex_col()
            .gap(px(m::SPACING))
            .child(StringView::new(snap.overview.clone()).wrap(true))
            .child(StringView::new(waits).bold(true).wrap(true))
            .child(div().flex_1().min_h(px(m::LIST_ROW * 6.0 + 2.0)).child(list))
            .child(StringView::new(snap.closing.clone()).wrap(true))
            .into_element()
    }

    fn gate(&self, cx: &mut Cx<Self>) -> Element {
        let Some(snap) = self.snap.clone() else { return div().into_element() };
        let columns = vec![
            Column::new("Cat", 80.0).no_sort(),
            Column::new("Branch", 290.0).no_sort(),
            Column::new("Model set", 180.0).no_sort(),
            Column::new("Review", 110.0).no_sort(),
            Column::new("Gate: suites passed", 190.0).no_sort(),
            Column::new("Tip", 80.0).no_sort().right(),
        ];
        let rows = snap.clone();
        let now = snap.at;
        let list = ColumnListView::new(cx, "cats-gate", &self.lists[4], columns, snap.branches.len(), move |_: &Cats, cell, g| {
            let b = &rows.branches[cell.row];
            match cell.column {
                0 => cell.text(g, data::proper(&b.cat)),
                1 => cell.text(g, b.name.strip_prefix(&format!("cats/{}/", b.cat)).unwrap_or(&b.name).to_owned()),
                2 => cell.text(g, rows.model_of(&b.cat, "")),
                3 => cell.text(
                    g,
                    match b.review.as_deref() {
                        Some("approve") => "approved".to_owned(),
                        Some("request-changes") => "changes asked".to_owned(),
                        Some(other) => other.to_owned(),
                        None => "unreviewed".to_owned(),
                    },
                ),
                4 => cell.text(g, rows.gate_of(&b.name).map_or_else(|| "not run".to_owned(), |run| format!("{} of {}, {} ({})", run.passed, run.selected, run.verdict, run.kinds()))),
                5 => cell.text(g, data::age(now, b.tip)),
                _ => {}
            }
        })
        .on_open(cx.msg_with(|row: &usize| Msg::Open(4, *row)))
        .empty_text("No cats branches on origin.");
        let approved = snap.branches.iter().filter(|b| b.review.as_deref() == Some("approve")).count();
        let words = format!("{} branches on origin now; the newest review of {approved} approved. Approved first, oldest first.", snap.branches.len());
        div().flex_1().flex().flex_col().gap(px(m::SPACING)).child(StringView::new(words).wrap(true)).child(div().flex_1().child(list)).into_element()
    }

    fn summary(&self) -> Element {
        let Some(snap) = &self.snap else { return div().into_element() };
        let text = match &snap.summary {
            Ok(text) => text.clone(),
            Err(why) => format!("cats --summary could not be run: {why}"),
        };
        let paragraphs = text.split("\n\n").map(|p| StringView::new(p.split_whitespace().collect::<Vec<_>>().join(" ")).wrap(true).into_element());
        ScrollView::new(&self.scroll).child(div().w_full().flex().flex_col().gap(px(m::SPACING)).p(px(m::SPACING)).children(paragraphs)).into_element()
    }
}

fn data_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn note(text: String) -> Element {
    div().flex_1().child(StringView::new(text).wrap(true)).into_element()
}

impl View for Cats {
    type Message = Msg;

    fn message(&mut self, message: Msg, cx: &mut Cx<Self>) {
        match message {
            Msg::Tab(i) => self.tab = i.min(TABS.len() - 1),
            Msg::Refresh => self.read(cx),
            Msg::Open(list, row) => {
                if let Some(snap) = &self.snap {
                    let usage = |rows: &Vec<(String, Usage)>| rows.get(row).map(|(name, _)| name.clone());
                    let target = match list {
                        0 => snap.cats.get(row).map(|c| Target::Cat(c.name.to_lowercase())),
                        // (The last row of a usage list is all of them.)
                        1 => Some(usage(&snap.by_cat).map_or(Target::All, Target::Cat)),
                        2 => Some(usage(&snap.by_topic).and_then(|n| n.split_once(" / ").map(|(c, t)| Target::Topic(c.to_owned(), t.to_owned()))).unwrap_or(Target::All)),
                        3 => Some(usage(&snap.by_day).map_or(Target::All, Target::Day)),
                        _ => snap.branches.get(row).map(|b| Target::Branch(b.name.clone())),
                    };
                    if let Some(target) = target {
                        open_detail(snap.clone(), &target);
                    }
                }
            }
            Msg::Look => {
                let got = self.arrived.lock().unwrap_or_else(|e| e.into_inner()).take();
                match got {
                    Some(snap) => {
                        self.snap = Some(Arc::new(snap));
                        self.reading = false;
                    }
                    None => cx.after(LOOK, Msg::Look),
                }
            }
        }
        cx.notify();
    }

    fn body(&mut self, cx: &mut Cx<Self>) -> Element {
        let tabs: Vec<SharedString> = TABS.into_iter().map(SharedString::from).collect();
        let page = match self.tab {
            0 => self.board(cx),
            1 => self.usage_list(cx, "cats-by-cat", 1, "Cat", |s| &s.by_cat),
            2 => self.usage_list(cx, "cats-by-topic", 2, "Cat / Topic", |s| &s.by_topic),
            3 => self.usage_list(cx, "cats-by-day", 3, "Day (UTC)", |s| &s.by_day),
            4 => self.gate(cx),
            _ => self.summary(),
        };
        let top = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(m::SPACING))
            .child(div().flex_1().child(StringView::new(self.status()).dim(true).cut(true)))
            .child(Button::new("Refresh").enabled(!self.reading).on_click(cx.msg(Msg::Refresh)));
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(m::SPACING))
            .p(px(m::SPACING))
            .child(top)
            .child(TabView::new("cats-tabs", tabs, self.tab).grows().on_select(cx.msg_with(|i: &usize| Msg::Tab(*i))).child(div().flex_1().flex().flex_col().p(px(m::SPACING)).child(page)))
            .into_element()
    }
}

/// An entry's details in a window of its own: its facts in a box, its
/// own words in another, a bar where a part of a whole says something,
/// and its lists under tabs. A row of those opens its entry in turn.
struct Detail {
    snap: Arc<Snapshot>,
    spec: Spec,
    tab: usize,
    lists: Vec<ListModel>,
    scroll: ScrollHandle,
}

#[derive(Clone)]
enum DetailMsg {
    Tab(usize),
    Open(usize),
}

fn open_detail(snap: Arc<Snapshot>, target: &Target) {
    let spec = detail::spec(&snap, target, &data::git);
    let options = WindowOptions::new(spec.title.clone(), 820.0, 660.0).min_size(560.0, 420.0);
    olo_kit::open_window(options, move |_| Detail { lists: spec.tables.iter().map(|_| ListModel::new(false)).collect(), snap, spec, tab: 0, scroll: ScrollHandle::new() });
}

impl View for Detail {
    type Message = DetailMsg;

    fn message(&mut self, message: DetailMsg, cx: &mut Cx<Self>) {
        match message {
            DetailMsg::Tab(i) => self.tab = i.min(self.spec.tables.len().saturating_sub(1)),
            DetailMsg::Open(row) => {
                if let Some(target) = self.spec.tables.get(self.tab).and_then(|t| t.opens.get(row)) {
                    open_detail(self.snap.clone(), target);
                }
            }
        }
        cx.notify();
    }

    fn body(&mut self, cx: &mut Cx<Self>) -> Element {
        let spec = &self.spec;
        // The facts in two columns, the first the longer.
        let half = spec.facts.len().div_ceil(2);
        let column = |rows: &[(String, String)]| {
            let rows: Vec<(SharedString, SharedString)> = rows.iter().map(|(l, v)| (SharedString::from(l.clone()), SharedString::from(v.clone()))).collect();
            div().flex_1().h(px(dashboard::facts_height(half))).child(dashboard::Facts::new(rows))
        };
        let (left, right) = spec.facts.split_at(half);
        let mut page = div().size_full().flex().flex_col().gap(px(m::SPACING)).p(px(m::SPACING)).child(StringView::new(spec.heading.clone()).bold(true).size(16.0).cut(true));
        if !spec.facts.is_empty() {
            page = page.child(BBox::new("Details").child(div().w_full().flex().flex_row().gap(px(m::SPACING * 2.0)).child(column(left)).child(column(right))));
        }
        if let Some((label, words)) = &spec.words {
            page = page.child(BBox::new(*label).child(StringView::new(words.clone()).wrap(true).lines(4)));
        }
        if let Some((fraction, label, figure)) = &spec.bar {
            page = page.child(StatusBar::new(*fraction).label(label.clone()).trailing(figure.clone()));
        }
        if let Some(table) = spec.tables.get(self.tab) {
            let names: Vec<SharedString> = spec.tables.iter().map(|t| SharedString::from(format!("{} ({})", t.name, t.rows.len()))).collect();
            let columns: Vec<Column> =
                table.columns.iter().map(|(title, width, figures)| if *figures { Column::new(*title, *width).no_sort().right() } else { Column::new(*title, *width).no_sort() }).collect();
            let tab = self.tab;
            let list = ColumnListView::new(cx, format!("cats-detail-{tab}"), &self.lists[tab], columns, table.rows.len(), move |d: &Detail, cell, g| {
                if let Some(text) = d.spec.tables.get(tab).and_then(|t| t.rows.get(cell.row)).and_then(|r| r.get(cell.column)) {
                    cell.text(g, text.clone());
                }
            })
            .empty_text(table.empty)
            .on_open(cx.msg_with(|row: &usize| DetailMsg::Open(*row)));
            page = page.child(
                TabView::new("cats-detail-tabs", names, self.tab).grows().on_select(cx.msg_with(|i: &usize| DetailMsg::Tab(*i))).child(div().flex_1().flex().flex_col().p(px(m::SPACING)).child(list)),
            );
        }
        if let Some(text) = &spec.text {
            // A file's changes, a line a line, in the fixed-width face.
            let lines = text.lines().map(|l| StringView::new(if l.is_empty() { " ".to_owned() } else { l.replace('\t', "    ") }).mono(true).into_element());
            page = page.child(div().flex_1().min_h_0().flex().flex_col().child(ScrollView::new(&self.scroll).child(div().w_full().flex().flex_col().p(px(m::SPACING)).children(lines))));
        }
        page.into_element()
    }
}

fn main() {
    olo_crash::install();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--dump") {
        print!("{}", data::dump(&data::fetch()));
        return;
    }
    // `--open cat NAME | topic CAT TOPIC | day DAY | branch NAME | all`:
    // that entry's details, as a double-click on its row opens them.
    if let Some(i) = args.iter().position(|a| a == "--open") {
        let word = |n: usize| args.get(i + n).cloned().unwrap_or_default();
        let target = match word(1).as_str() {
            "cat" => Target::Cat(word(2)),
            "topic" => Target::Topic(word(2), word(3)),
            "day" => Target::Day(word(2)),
            "branch" => Target::Branch(word(2)),
            "commit" => Target::Commit(word(2), word(3)),
            "patch" => Target::Patch(word(2), word(3), word(4)),
            "suite" => Target::Suite(word(2)),
            "gate" => Target::GateRun(word(2).parse().unwrap_or(0)),
            _ => Target::All,
        };
        let snap = Arc::new(data::fetch());
        olo_kit::run(APP_ID, move |_| open_detail(snap, &target));
        return;
    }
    // `--tab NAME` opens on that tab (board, cat, topic, day, gate, summary).
    let tab = args.iter().position(|a| a == "--tab").and_then(|i| args.get(i + 1)).and_then(|name| TABS.iter().position(|t| t.to_lowercase().ends_with(&name.to_lowercase()))).unwrap_or(0);
    if instance::forward(APP_ID, &args) {
        return;
    }
    olo_kit::run(APP_ID, |app| {
        let window = olo_kit::open_window(WindowOptions::new("Cats", 1040.0, 580.0).min_size(640.0, 360.0), move |cx| Cats::new(tab, cx));
        instance::listen(APP_ID, olo_kit::proxy());
        olo_kit::message_handler(app, move |message, _| {
            if message.is::<Launch>() {
                olo_kit::raise(Some(&window));
            }
        });
    });
}
