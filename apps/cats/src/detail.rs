//! What a row opens: its entry's details, as a window is to show them.
//!
//! Every row of every list names a [`Target`] (a cat, a topic, a day, a
//! branch, one turn, one review, or everything), and a double-click opens
//! its [`Spec`]: facts, a paragraph where the entry has words of its own,
//! a bar where a part of a whole says something, and tabs of lists whose
//! rows name targets in their turn. All of it is made here from the
//! [`Snapshot`], apart from the window, so it can be checked without one.

use crate::data::{self, Branch, GateRun, Review, Snapshot, Turn, Usage};

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    /// Every cat together.
    All,
    /// A cat, by its ledger name (lower case).
    Cat(String),
    Topic(String, String),
    Day(String),
    Branch(String),
    /// A turn, by its place in the snapshot's turns.
    Turn(usize),
    /// A review, by its place in the snapshot's reviews.
    Review(usize),
    /// A commit, and the branch it was opened from.
    Commit(String, String),
    /// What a commit changed in one file: the commit, its branch, the file.
    Patch(String, String, String),
    /// A run of the gate, by its place in the snapshot's gate runs.
    GateRun(usize),
    /// A test suite the gate runs, by its path.
    Suite(String),
}

pub struct Table {
    pub name: &'static str,
    /// Each column's title, width and whether it holds figures.
    pub columns: Vec<(&'static str, f32, bool)>,
    pub rows: Vec<Vec<String>>,
    /// What each row opens.
    pub opens: Vec<Target>,
    pub empty: &'static str,
}

pub struct Spec {
    pub title: String,
    pub heading: String,
    pub facts: Vec<(String, String)>,
    /// A paragraph of the entry's own words, under its title.
    pub words: Option<(&'static str, String)>,
    /// A part of a whole: how far, its label and its figure.
    pub bar: Option<(f32, String, String)>,
    pub tables: Vec<Table>,
    /// Text to read whole, in place of lists: a file's changes.
    pub text: Option<String>,
}

fn fact(label: &str, value: impl Into<String>) -> (String, String) {
    (label.to_owned(), value.into())
}

fn or_dash(s: &str) -> String {
    if s.is_empty() { "—".to_owned() } else { s.to_owned() }
}

fn cost(u: &Usage) -> String {
    if u.cost == 0.0 { "not recorded".to_owned() } else { data::dollars(u.cost) }
}

fn usage_of<'a>(turns: impl IntoIterator<Item = &'a Turn>) -> Usage {
    let mut u = Usage::default();
    for t in turns {
        u.add(t);
    }
    u
}

fn usage_facts(u: &Usage) -> Vec<(String, String)> {
    vec![
        fact("Turns", format!("{} ({} with usage recorded)", u.turns, u.measured)),
        fact("Time", data::hours(u.seconds)),
        fact("Input", data::tokens(u.input)),
        fact("Cached", data::tokens(u.cached)),
        fact("Output", data::tokens(u.output)),
        fact("Reasoning", data::tokens(u.reasoning)),
        fact("Cost", cost(u)),
    ]
}

/// How much of the input was read from cache: what a turn's tokens cost
/// turns on.
fn cached_bar(u: &Usage) -> Option<(f32, String, String)> {
    (u.input > 0.0).then(|| ((u.cached / u.input) as f32, "Input read from cache".to_owned(), format!("{:.0}%", 100.0 * u.cached / u.input)))
}

fn verdict(v: Option<&str>) -> String {
    match v {
        Some("approve") => "approved".to_owned(),
        Some("request-changes") => "changes asked".to_owned(),
        Some(other) => other.to_owned(),
        None => "unreviewed".to_owned(),
    }
}

fn short(b: &Branch) -> String {
    b.name.strip_prefix(&format!("cats/{}/", b.cat)).unwrap_or(&b.name).to_owned()
}

/// The turns among `picked` (places in the snapshot's turns), newest
/// first as the snapshot has them.
fn turns_table(s: &Snapshot, picked: &[usize], with_cat: bool) -> Table {
    let mut columns = vec![("Ended (UTC)", 150.0, false)];
    if with_cat {
        columns.push(("Cat", 70.0, false));
    }
    columns.extend([("Topic", 230.0, false), ("Outcome", 80.0, false), ("Time", 60.0, true), ("Input", 76.0, true), ("Output", 70.0, true), ("Host", 60.0, false)]);
    let rows = picked
        .iter()
        .map(|&i| {
            let t = &s.turns[i];
            let (input, output) = t.usage.map_or(("—".to_owned(), "—".to_owned()), |u| (data::tokens(u[0]), data::tokens(u[2])));
            let mut row = vec![if t.ended.is_empty() { "undated".to_owned() } else { t.ended.replace('T', " ").trim_end_matches('Z').to_owned() }];
            if with_cat {
                row.push(data::proper(&t.cat));
            }
            row.extend([t.topic.clone(), t.outcome.clone(), data::hours(t.seconds), input, output, or_dash(&t.host)]);
            row
        })
        .collect();
    Table { name: "Turns", columns, rows, opens: picked.iter().map(|&i| Target::Turn(i)).collect(), empty: "No turns on record." }
}

fn branches_table(s: &Snapshot, picked: Vec<&Branch>) -> Table {
    Table {
        name: "Branches",
        columns: vec![("Cat", 70.0, false), ("Branch", 330.0, false), ("Review", 110.0, false), ("Tip", 80.0, true)],
        rows: picked.iter().map(|b| vec![data::proper(&b.cat), short(b), verdict(b.review.as_deref()), data::age(s.at, b.tip)]).collect(),
        opens: picked.iter().map(|b| Target::Branch(b.name.clone())).collect(),
        empty: "No branches on origin.",
    }
}

fn reviews_table(s: &Snapshot, picked: &[usize]) -> Table {
    Table {
        name: "Reviews",
        columns: vec![("When (UTC)", 150.0, false), ("Reviewer", 80.0, false), ("Verdict", 110.0, false), ("Findings", 70.0, true), ("Branch", 300.0, false)],
        rows: picked
            .iter()
            .map(|&i| {
                let r = &s.reviews[i];
                vec![r.when.replace('T', " ").trim_end_matches('Z').to_owned(), r.reviewer.clone(), verdict(Some(&r.verdict)), or_dash(&r.findings), r.branch.clone()]
            })
            .collect(),
        opens: picked.iter().map(|&i| Target::Review(i)).collect(),
        empty: "No reviews on record.",
    }
}

fn clock(when: &str) -> String {
    when.replace('T', " ").trim_end_matches('Z').to_owned()
}

/// What the gate said of a branch last: "38 of 39 passed, green", or
/// that no run has named it.
pub fn gate_said(s: &Snapshot, branch: &str) -> String {
    s.gate_of(branch).map_or_else(|| "no gate run names it".to_owned(), GateRun::result)
}

/// The gate's runs among `picked` (places in the snapshot's gate runs).
fn gate_runs_table(s: &Snapshot, picked: &[usize]) -> Table {
    Table {
        name: "Gate Runs",
        columns: vec![
            ("When (UTC)", 140.0, false),
            ("Verdict", 70.0, false),
            ("Suites passed", 110.0, true),
            ("Kinds of suite", 170.0, false),
            ("Suite time", 90.0, true),
            ("Branches", 80.0, true),
            ("Ledger", 70.0, false),
        ],
        rows: picked
            .iter()
            .map(|&i| {
                let g = &s.gate_runs[i];
                vec![clock(&g.when), g.verdict.clone(), format!("{} of {}", g.passed, g.selected), g.kinds(), data::hours(g.seconds()), g.branches.len().to_string(), g.host.clone()]
            })
            .collect(),
        opens: picked.iter().map(|&i| Target::GateRun(i)).collect(),
        empty: "No gate run on record names it.",
    }
}

fn where_gate_runs(s: &Snapshot, keep: impl Fn(&GateRun) -> bool) -> Vec<usize> {
    s.gate_runs.iter().enumerate().filter(|(_, g)| keep(g)).map(|(i, _)| i).collect()
}

/// A run of the gate: what it gated, the suites it ran and how each went.
fn gate_run_spec(s: &Snapshot, i: usize) -> Spec {
    let Some(g) = s.gate_runs.get(i) else { return gone("Gate run") };
    let cat_of = |b: &str| b.strip_prefix("cats/").and_then(|r| r.split_once('/')).map_or("", |(c, _)| c).to_owned();
    let mut slowest: Vec<&(String, f64)> = g.suites.iter().collect();
    slowest.sort_by(|a, b| b.1.total_cmp(&a.1));
    let both = |v: &str| if v.is_empty() { "not run".to_owned() } else { v.split_once(' ').map_or_else(|| v.to_owned(), |(p, f)| format!("{p} passed, {f} failed")) };
    Spec {
        title: format!("Gate run {}", clock(&g.when)),
        heading: format!("Gate run, {}", g.result()),
        facts: vec![
            fact("When (UTC)", clock(&g.when)),
            fact("Verdict", g.verdict.clone()),
            fact("Suites", format!("{} passed of {} selected", g.passed, g.selected)),
            fact("Kinds of suite", g.kinds()),
            fact("Suites timed", g.suites.len().to_string()),
            fact("Time in suites", data::hours(g.seconds())),
            fact("Parity", both(&g.parity)),
            fact("Inventory", both(&g.inventory)),
            fact("Scrutiny", both(&g.scrutiny)),
            fact("Branches gated", if g.branches.is_empty() { "none named (main alone)".to_owned() } else { g.branches.len().to_string() }),
            fact("Recorded on", g.host.clone()),
        ],
        words: None,
        bar: (g.selected > 0).then(|| (g.passed as f32 / g.selected as f32, "Suites passed".to_owned(), format!("{} of {}", g.passed, g.selected))),
        tables: vec![
            Table {
                name: "Suites",
                columns: vec![("Suite", 420.0, false), ("Kind", 90.0, false), ("Seconds", 80.0, true)],
                rows: slowest.iter().map(|(path, secs)| vec![path.rsplit('/').next().unwrap_or(path).to_owned(), data::suite_kind(path).to_owned(), format!("{secs:.0}")]).collect(),
                opens: slowest.iter().map(|(path, _)| Target::Suite(path.clone())).collect(),
                empty: "This run timed no suites.",
            },
            Table {
                name: "Branches",
                columns: vec![("Cat", 70.0, false), ("Branch", 300.0, false), ("On origin", 90.0, false), ("Model", 200.0, false)],
                rows: g
                    .branches
                    .iter()
                    .map(|b| {
                        let cat = cat_of(b);
                        vec![
                            data::proper(&cat),
                            b.strip_prefix(&format!("cats/{cat}/")).unwrap_or(b).to_owned(),
                            if s.branches.iter().any(|o| o.name == *b) { "yes" } else { "no longer" }.to_owned(),
                            s.model_of(&cat, ""),
                        ]
                    })
                    .collect(),
                opens: g.branches.iter().map(|b| Target::Branch(b.clone())).collect(),
                empty: "This run named no branches: it gated main alone.",
            },
        ],
        text: None,
    }
}

/// A suite: every gate run that timed it, and how long it took.
fn suite_spec(s: &Snapshot, path: &str) -> Spec {
    let runs: Vec<(usize, f64)> = s.gate_runs.iter().enumerate().filter_map(|(i, g)| g.suites.iter().find(|x| x.0 == path).map(|x| (i, x.1))).collect();
    let secs = |f: fn(f64, f64) -> f64| runs.iter().map(|r| r.1).reduce(f).map_or_else(|| "—".to_owned(), |v| format!("{v:.0} s"));
    let mean = if runs.is_empty() { "—".to_owned() } else { format!("{:.0} s", runs.iter().map(|r| r.1).sum::<f64>() / runs.len() as f64) };
    Spec {
        title: path.rsplit('/').next().unwrap_or(path).to_owned(),
        heading: path.rsplit('/').next().unwrap_or(path).to_owned(),
        facts: vec![
            fact("Suite", path),
            fact("Kind", data::suite_kind(path)),
            fact("Gate runs that timed it", runs.len().to_string()),
            fact("Newest", runs.first().map_or_else(|| "—".to_owned(), |r| format!("{:.0} s", r.1))),
            fact("Fastest", secs(f64::min)),
            fact("Slowest", secs(f64::max)),
            fact("Mean", mean),
        ],
        words: None,
        bar: None,
        tables: vec![Table {
            name: "Gate Runs",
            columns: vec![("When (UTC)", 150.0, false), ("Verdict", 80.0, false), ("Seconds", 80.0, true), ("Suites passed", 120.0, true), ("Ledger", 80.0, false)],
            rows: runs
                .iter()
                .map(|&(i, secs)| {
                    vec![
                        clock(&s.gate_runs[i].when),
                        s.gate_runs[i].verdict.clone(),
                        format!("{secs:.0}"),
                        format!("{} of {}", s.gate_runs[i].passed, s.gate_runs[i].selected),
                        s.gate_runs[i].host.clone(),
                    ]
                })
                .collect(),
            opens: runs.iter().map(|&(i, _)| Target::GateRun(i)).collect(),
            empty: "No gate run on record timed it.",
        }],
        text: None,
    }
}

/// Usage grouped under a name each turn gives, costliest first (most
/// turns first where no cost is recorded).
fn grouped(s: &Snapshot, picked: &[usize], name: &'static str, title: &'static str, key: impl Fn(&Turn) -> (String, Target)) -> Table {
    let mut groups: Vec<(String, Target, Usage)> = Vec::new();
    for &i in picked {
        let t = &s.turns[i];
        let (k, target) = key(t);
        match groups.iter_mut().find(|g| g.0 == k) {
            Some(g) => g.2.add(t),
            None => {
                let mut u = Usage::default();
                u.add(t);
                groups.push((k, target, u));
            }
        }
    }
    groups.sort_by(|a, b| b.2.cost.total_cmp(&a.2.cost).then(b.2.turns.cmp(&a.2.turns)).then(b.0.cmp(&a.0)));
    Table {
        name,
        columns: vec![(title, 260.0, false), ("Turns", 60.0, true), ("Time", 80.0, true), ("Input", 84.0, true), ("Output", 76.0, true), ("Cost", 100.0, true)],
        rows: groups.iter().map(|(k, _, u)| vec![k.clone(), u.turns.to_string(), data::hours(u.seconds), data::tokens(u.input), data::tokens(u.output), cost(u)]).collect(),
        opens: groups.into_iter().map(|g| g.1).collect(),
        empty: "No turns on record.",
    }
}

fn by_topic(s: &Snapshot, picked: &[usize], with_cat: bool) -> Table {
    grouped(s, picked, "Topics", if with_cat { "Cat / Topic" } else { "Topic" }, |t| {
        (if with_cat { format!("{} / {}", data::proper(&t.cat), t.topic) } else { t.topic.clone() }, Target::Topic(t.cat.clone(), t.topic.clone()))
    })
}

fn by_day(s: &Snapshot, picked: &[usize]) -> Table {
    let mut table = grouped(s, picked, "Days", "Day (UTC)", |t| (t.day.clone(), Target::Day(t.day.clone())));
    // Days read newest first, whatever they cost.
    let mut order: Vec<usize> = (0..table.rows.len()).collect();
    order.sort_by(|&a, &b| table.rows[b][0].cmp(&table.rows[a][0]));
    table.rows = order.iter().map(|&i| table.rows[i].clone()).collect();
    table.opens = order.iter().map(|&i| table.opens[i].clone()).collect();
    table
}

fn by_cat(s: &Snapshot, picked: &[usize]) -> Table {
    grouped(s, picked, "Cats", "Cat", |t| (data::proper(&t.cat), Target::Cat(t.cat.clone())))
}

/// Whether `branch` (cats/CAT/NAME) is `topic`'s: named for it, or a
/// later revision of it (NAME.2, NAME.3).
fn branch_of_topic(branch: &str, cat: &str, topic: &str) -> bool {
    let Some(name) = branch.strip_prefix(&format!("cats/{cat}/")) else { return false };
    name == topic || name.strip_prefix(topic).and_then(|rest| rest.strip_prefix('.')).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

fn where_turns(s: &Snapshot, keep: impl Fn(&Turn) -> bool) -> Vec<usize> {
    s.turns.iter().enumerate().filter(|(_, t)| keep(t)).map(|(i, _)| i).collect()
}

fn where_reviews(s: &Snapshot, keep: impl Fn(&Review) -> bool) -> Vec<usize> {
    s.reviews.iter().enumerate().filter(|(_, r)| keep(r)).map(|(i, _)| i).collect()
}

/// What `target` shows; `commits` lists a branch's commits (asked of git
/// only when a branch is opened).
pub fn spec(s: &Snapshot, target: &Target, git: &dyn Fn(&[&str]) -> String) -> Spec {
    match target {
        Target::All => {
            let all = where_turns(s, |_| true);
            Spec {
                title: "All Cats".into(),
                heading: "All cats".into(),
                facts: usage_facts(&s.total),
                words: Some(("As cats says", format!("{} {}", s.overview, s.closing).trim().to_owned())),
                bar: cached_bar(&s.total),
                tables: vec![by_cat(s, &all), by_day(s, &all), by_topic(s, &all, true), branches_table(s, s.branches.iter().collect()), gate_runs_table(s, &where_gate_runs(s, |_| true))],
                text: None,
            }
        }
        Target::Cat(cat) => {
            let turns = where_turns(s, |t| t.cat == *cat);
            let u = usage_of(turns.iter().map(|&i| &s.turns[i]));
            let line = s.cats.iter().find(|c| c.name.to_lowercase() == *cat);
            let branches: Vec<&Branch> = s.branches.iter().filter(|b| b.cat == *cat).collect();
            let figure = |n: Option<u64>| n.map_or_else(|| "?".to_owned(), |n| n.to_string());
            let mut facts = Vec::new();
            if let Some(c) = line {
                facts.extend([
                    fact("Agent", c.product.clone()),
                    fact("Model set", s.model_of(cat, "")),
                    fact("State", c.state.clone()),
                    fact("Awaiting the gate", figure(c.awaiting)),
                    fact("Approved, not landed", figure(c.approved)),
                    fact("Changes asked", figure(c.changes)),
                    fact("Unreviewed", figure(c.unreviewed)),
                ]);
            }
            facts.extend(usage_facts(&u));
            let bar = line.and_then(|c| match (c.approved, c.awaiting) {
                (Some(a), Some(w)) if w > 0 => Some((a as f32 / w as f32, "Awaiting branches approved".to_owned(), format!("{a} of {w}"))),
                _ => None,
            });
            let name = line.map_or_else(|| data::proper(cat), |c| c.name.clone());
            let reviews = where_reviews(s, |r| r.branch.starts_with(&format!("cats/{cat}/")));
            Spec {
                title: name.clone(),
                heading: name,
                facts,
                words: line.map(|c| ("As cats says", c.text.clone())),
                bar: bar.or_else(|| cached_bar(&u)),
                tables: vec![
                    by_topic(s, &turns, false),
                    branches_table(s, branches),
                    by_day(s, &turns),
                    turns_table(s, &turns, false),
                    reviews_table(s, &reviews),
                    gate_runs_table(s, &where_gate_runs(s, |g| g.branches.iter().any(|b| b.starts_with(&format!("cats/{cat}/"))))),
                ],
                text: None,
            }
        }
        Target::Topic(cat, topic) => {
            let turns = where_turns(s, |t| t.cat == *cat && t.topic == *topic);
            let u = usage_of(turns.iter().map(|&i| &s.turns[i]));
            let branches: Vec<&Branch> = s.branches.iter().filter(|b| branch_of_topic(&b.name, cat, topic)).collect();
            let reviews = where_reviews(s, |r| branch_of_topic(&r.branch, cat, topic));
            let days: Vec<&str> = turns.iter().map(|&i| s.turns[i].day.as_str()).filter(|d| *d != "undated").collect();
            let mut facts = vec![fact("Cat", data::proper(cat)), fact("Topic", topic.clone())];
            if let (Some(first), Some(last)) = (days.iter().min(), days.iter().max()) {
                facts.push(fact("Worked", if first == last { (*first).to_owned() } else { format!("{first} to {last}") }));
            }
            facts.push(fact("On origin", if branches.is_empty() { "no branch (landed, or never published)".to_owned() } else { format!("{} branch(es)", branches.len()) }));
            facts.extend(usage_facts(&u));
            let words = turns.first().map(|&i| s.turns[i].task.clone()).filter(|t| !t.is_empty()).map(|t| ("Its newest turn was asked", t));
            Spec {
                title: format!("{} / {topic}", data::proper(cat)),
                heading: topic.clone(),
                facts,
                words,
                bar: cached_bar(&u),
                tables: vec![
                    turns_table(s, &turns, false),
                    branches_table(s, branches),
                    reviews_table(s, &reviews),
                    gate_runs_table(s, &where_gate_runs(s, |g| g.branches.iter().any(|b| branch_of_topic(b, cat, topic)))),
                ],
                text: None,
            }
        }
        Target::Day(day) => {
            let turns = where_turns(s, |t| t.day == *day);
            let u = usage_of(turns.iter().map(|&i| &s.turns[i]));
            let reviews = where_reviews(s, |r| r.when.starts_with(day.as_str()));
            let mut facts = vec![fact("Day (UTC)", day.clone())];
            facts.extend(usage_facts(&u));
            facts.push(fact("Reviews made", reviews.len().to_string()));
            Spec {
                title: day.clone(),
                heading: day.clone(),
                facts,
                words: None,
                bar: cached_bar(&u),
                tables: vec![
                    by_cat(s, &turns),
                    by_topic(s, &turns, true),
                    turns_table(s, &turns, true),
                    reviews_table(s, &reviews),
                    gate_runs_table(s, &where_gate_runs(s, |g| g.when.starts_with(day.as_str()))),
                ],
                text: None,
            }
        }
        Target::Branch(name) => {
            let branch = s.branches.iter().find(|b| b.name == *name);
            let cat = name.strip_prefix("cats/").and_then(|r| r.split_once('/')).map_or("", |(c, _)| c).to_owned();
            let turns = where_turns(s, |t| t.branch == *name);
            let u = usage_of(turns.iter().map(|&i| &s.turns[i]));
            let reviews = where_reviews(s, |r| r.branch == *name);
            let listed = branch.map(|b| commits(git, &b.sha)).unwrap_or_default();
            // (The host its newest turn ran on has the model that pushed it,
            // as far as the records say: a turn's own model is not recorded.)
            let host = turns.first().map_or("", |&i| s.turns[i].host.as_str());
            let mut facts = vec![fact("Cat", data::proper(&cat)), fact("Branch", name.clone()), fact("Model set", s.model_of(&cat, host)), fact("Gate", gate_said(s, name))];
            if let Some(g) = s.gate_of(name) {
                facts.push(fact("Suites it ran", format!("{} selected: {}", g.selected, g.kinds())));
            }
            match branch {
                Some(b) => facts.extend([
                    fact("Tip", b.sha.chars().take(9).collect::<String>()),
                    fact("Tip made", if b.tip == 0 { "not fetched here yet".to_owned() } else { format!("{} ago", data::age(s.at, b.tip)) }),
                    fact("Newest review", verdict(b.review.as_deref())),
                    fact("Commits main lacks", if listed.is_empty() { "none listed here (not fetched, or all on main)".to_owned() } else { listed.len().to_string() }),
                ]),
                None => facts.push(fact("On origin", "no longer (landed and deleted, or replaced)")),
            }
            facts.push(fact("Reviews", reviews.len().to_string()));
            facts.push(fact("Turns that published it", turns.len().to_string()));
            if u.turns > 0 {
                facts.extend(usage_facts(&u).into_iter().skip(1));
            }
            let commits_table = Table {
                name: "Commits",
                columns: vec![("Commit", 90.0, false), ("Day", 100.0, false), ("Subject", 520.0, false)],
                rows: listed.iter().map(|c| c.to_vec()).collect(),
                opens: listed.iter().map(|c| Target::Commit(c[0].clone(), name.clone())).collect(),
                empty: "No commits listed: this computer has not fetched the tip, or main has them all.",
            };
            Spec {
                title: name.clone(),
                heading: name.strip_prefix(&format!("cats/{cat}/")).unwrap_or(name).to_owned(),
                facts,
                words: turns.first().map(|&i| s.turns[i].task.clone()).filter(|t| !t.is_empty()).map(|t| ("Its newest turn was asked", t)),
                bar: None,
                tables: vec![commits_table, gate_runs_table(s, &s.gate_runs_of(name)), reviews_table(s, &reviews), turns_table(s, &turns, false)],
                text: None,
            }
        }
        Target::Turn(i) => {
            let Some(t) = s.turns.get(*i) else { return gone("Turn") };
            let mut facts = vec![
                fact("Cat", data::proper(&t.cat)),
                fact("Topic", t.topic.clone()),
                fact("Assignment", or_dash(&t.id)),
                fact("Host", or_dash(&t.host)),
                fact("Model set", s.model_of(&t.cat, &t.host)),
                fact("Ended (UTC)", or_dash(&t.ended)),
                fact("Outcome", or_dash(&t.outcome)),
                fact("Time", data::hours(t.seconds)),
                fact("Slices", format!("{:.0}", t.slices)),
                fact("Branch", or_dash(&t.branch)),
            ];
            let mut one = Usage::default();
            one.add(t);
            match t.usage {
                Some(u) => facts.extend([
                    fact("Model calls", format!("{:.0}", t.calls)),
                    fact("Input", data::tokens(u[0])),
                    fact("Cached", data::tokens(u[1])),
                    fact("Output", data::tokens(u[2])),
                    fact("Reasoning", data::tokens(u[3])),
                    fact("Cost", cost(&one)),
                ]),
                None => facts.push(fact("Usage", "not recorded for this turn")),
            }
            let same = where_turns(s, |o| o.cat == t.cat && o.topic == t.topic);
            let branches: Vec<&Branch> = s.branches.iter().filter(|b| b.name == t.branch).collect();
            let mut same_table = turns_table(s, &same, false);
            same_table.name = "Same Topic";
            Spec {
                title: format!("{} turn, {}", data::proper(&t.cat), if t.ended.is_empty() { "undated" } else { &t.ended }),
                heading: format!("{} / {}", data::proper(&t.cat), t.topic),
                facts,
                words: (!t.task.is_empty()).then(|| ("It was asked", t.task.clone())),
                bar: cached_bar(&one),
                tables: vec![same_table, branches_table(s, branches)],
                text: None,
            }
        }
        Target::Commit(sha, branch) => commit_spec(s, sha, branch, git),
        Target::Patch(sha, branch, path) => patch_spec(sha, branch, path, git),
        Target::GateRun(i) => gate_run_spec(s, *i),
        Target::Suite(path) => suite_spec(s, path),
        Target::Review(i) => {
            let Some(r) = s.reviews.get(*i) else { return gone("Review") };
            let branches: Vec<&Branch> = s.branches.iter().filter(|b| b.name == r.branch).collect();
            let others = where_reviews(s, |o| o.branch == r.branch);
            let on_origin = !branches.is_empty();
            let mut table = branches_table(s, branches);
            table.empty = "The branch is no longer on origin: landed and deleted, or replaced.";
            Spec {
                title: format!("Review of {}", r.branch),
                heading: format!("{} by {}", verdict(Some(&r.verdict)), r.reviewer),
                facts: vec![
                    fact("Branch", r.branch.clone()),
                    fact("Reviewer", r.reviewer.clone()),
                    fact("Verdict", verdict(Some(&r.verdict))),
                    fact("When (UTC)", r.when.clone()),
                    fact("Findings", or_dash(&r.findings)),
                    fact("Review's ID", or_dash(&r.id)),
                    fact("Branch on origin", if on_origin { "yes" } else { "no longer" }),
                ],
                words: None,
                bar: None,
                tables: vec![table, reviews_table(s, &others)],
                text: None,
            }
        }
    }
}

/// The commits main lacks of the branch whose tip is `sha`, newest
/// first, each its short hash, day and subject. None where this computer
/// has not fetched the tip.
fn commits(git: &dyn Fn(&[&str]) -> String, sha: &str) -> Vec<[String; 3]> {
    let range = format!("origin/main..{sha}");
    git(&["log", "--format=%h|%cs|%s", "-n", "200", &range]).lines().filter_map(|l| l.splitn(3, '|').map(str::to_owned).collect::<Vec<_>>().try_into().ok()).collect()
}

/// A commit: who made it and when, its message, and the files it changed.
fn commit_spec(s: &Snapshot, sha: &str, branch: &str, git: &dyn Fn(&[&str]) -> String) -> Spec {
    let said = git(&["show", "-s", "--date=iso", "--format=%H%n%an%n%ad%n%s%n%b", sha]);
    let mut lines = said.lines();
    let (full, author, date, subject) = (lines.next().unwrap_or(sha), lines.next().unwrap_or(""), lines.next().unwrap_or(""), lines.next().unwrap_or(""));
    let body = lines.collect::<Vec<_>>().join(" ").split_whitespace().collect::<Vec<_>>().join(" ");
    // git's numstat: added, removed, path, a file a line ("-" for binary).
    let files: Vec<[String; 3]> = git(&["show", "--numstat", "--format=", sha]).lines().filter_map(|l| l.splitn(3, '\t').map(str::to_owned).collect::<Vec<_>>().try_into().ok()).collect();
    let count = |i: usize| files.iter().filter_map(|f| f[i].parse::<u64>().ok()).sum::<u64>();
    let mut facts = vec![fact("Commit", full), fact("Subject", or_dash(subject)), fact("Author", or_dash(author)), fact("Made", or_dash(date)), fact("Branch", branch)];
    if said.is_empty() {
        facts.push(fact("Here", "this computer has not fetched this commit"));
    } else {
        facts.extend([fact("Files changed", files.len().to_string()), fact("Lines added", count(0).to_string()), fact("Lines removed", count(1).to_string())]);
    }
    let files_table = Table {
        name: "Files",
        columns: vec![("File", 520.0, false), ("Added", 70.0, true), ("Removed", 80.0, true)],
        rows: files.iter().map(|f| vec![f[2].clone(), f[0].clone(), f[1].clone()]).collect(),
        opens: files.iter().map(|f| Target::Patch(sha.to_owned(), branch.to_owned(), f[2].clone())).collect(),
        empty: "No files listed.",
    };
    let mut branch_table = branches_table(s, s.branches.iter().filter(|b| b.name == branch).collect());
    branch_table.name = "Branch";
    branch_table.empty = "The branch is no longer on origin.";
    Spec {
        title: format!("Commit {sha}"),
        heading: if subject.is_empty() { sha.to_owned() } else { subject.to_owned() },
        facts,
        words: (!body.is_empty()).then(|| ("Its message goes on", body)),
        bar: None,
        tables: vec![files_table, branch_table],
        text: None,
    }
}

/// The most of a file's changes shown, in lines.
const PATCH_LINES: usize = 2000;

fn patch_spec(sha: &str, branch: &str, path: &str, git: &dyn Fn(&[&str]) -> String) -> Spec {
    let patch = git(&["show", "--format=", sha, "--", path]);
    let lines = patch.lines().count();
    let body = |sign: char, not: &str| patch.lines().filter(|l| l.starts_with(sign) && !l.starts_with(not)).count();
    let shown: String = if lines > PATCH_LINES { patch.lines().take(PATCH_LINES).collect::<Vec<_>>().join("\n") + "\n…" } else { patch.clone() };
    Spec {
        title: format!("{path} in {sha}"),
        heading: path.to_owned(),
        facts: vec![
            fact("File", path),
            fact("Commit", sha),
            fact("Branch", branch),
            fact("Lines added", body('+', "+++").to_string()),
            fact("Lines removed", body('-', "---").to_string()),
            fact("Shown", if lines > PATCH_LINES { format!("the first {PATCH_LINES} of {lines} lines") } else { format!("all {lines} lines") }),
        ],
        words: None,
        bar: None,
        tables: Vec::new(),
        text: Some(if patch.is_empty() { "Nothing to show: this computer has not fetched the commit, or the file is binary.".to_owned() } else { shown }),
    }
}

fn gone(what: &str) -> Spec {
    Spec { title: what.to_owned(), heading: format!("{what} no longer in what was read"), facts: Vec::new(), words: None, bar: None, tables: Vec::new(), text: None }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOST: &str = r#"(turn nandi 798 end_turn 1 "Add a thing" (usage (turn (calls 42) (input 1000) (cached 900) (output 50) (reasoning 5) (cost-usd 2.5))) (assignment "htqbv-nandi-do-pq-sigs") (host "fluffy") (branch "cats/nandi/pq-sigs") (ended "2026-12-05T02:33:23Z"))
(turn nandi 100 timeout 1 "Finish it" (usage (turn (calls 3) (input 100) (cached 0) (output 5) (reasoning 0) (cost-usd 0.5))) (assignment "htqcc-nandi-do-pq-sigs") (host "om") (branch "cats/nandi/pq-sigs.2") (ended "2026-12-06T01:00:00Z"))
(turn tava 60 end_turn 1 "Review it" (usage unavailable "none") (assignment "htqcd-tava-rev-pq-sigs") (host "om") (ended "2026-12-06T02:00:00Z"))
@@olo-cats-reviews
(reviewed "htqcd-tava-rev-pq-sigs" tava approve "2026-12-06T02:00Z" (branch "cats/nandi/pq-sigs.2") (findings 0))
(reviewed "x" tava request-changes "2026-12-05T03:00Z" (branch "cats/nandi/pq-sigs") (findings 2))
@@olo-cats-gate-runs
(gate-run "2026-12-06T03:00Z" green (branches "cats/nandi/pq-sigs.2") (suites 2 3) (parity) (inventory 7 0) (scrutiny 0 0) (suite-times ("tests/test-vault.ss" 20) ("tests/test-repl.sh" 40)))
"#;

    fn snapshot() -> Snapshot {
        let refs = ("aa\trefs/heads/cats/nandi/pq-sigs\nbb\trefs/heads/cats/nandi/pq-sigs.2\ncc\trefs/heads/cats/nandi/pq-sigs-extra\n".to_owned(), "aa|100\nbb|200\n".to_owned());
        let summary = "Seen from here. Gemini herds.\n\nNandi (Hermes) is asleep, last active 1h ago. 3 branches on origin await the gate: 1 approved, 1 with changes asked and 1 unreviewed. More.\n\nAcross all cats, nothing.\n";
        let mut s = data::assemble(Ok(summary.into()), vec![("fluffy".into(), Ok(HOST.into()))], Ok(refs), 1000);
        s.models = data::read_models("HOST CAT PRODUCT MODEL EFFORT SOURCE\nfluffy nandi hermes gemini-4-neon high profile\nom nandi hermes other-model high profile\n");
        s
    }

    fn none(_: &[&str]) -> String {
        String::new()
    }

    /// A checkout with one commit on the second branch, changing one file.
    fn one_commit(args: &[&str]) -> String {
        match args {
            ["log", .., "origin/main..bb"] => "abc123|2026-12-06|Finish the thing\n".into(),
            ["show", "-s", ..] => "abc123ffff\nNandi\n2026-12-06 01:00:00 +0000\nFinish the thing\nIts body,\nover two lines.\n".into(),
            ["show", "--numstat", ..] => "3\t1\tspki/vault.sls\n".into(),
            ["show", "--format=", "abc123", "--", "spki/vault.sls"] => {
                "diff --git a/spki/vault.sls b/spki/vault.sls\n--- a/spki/vault.sls\n+++ b/spki/vault.sls\n@@ -1 +1,3 @@\n-old\n+new\n+more\n+last\n".into()
            }
            _ => String::new(),
        }
    }

    fn table<'a>(spec: &'a Spec, name: &str) -> &'a Table {
        spec.tables.iter().find(|t| t.name == name).unwrap_or_else(|| panic!("no {name} table"))
    }

    /// Every row of every table opens something, and what it opens can
    /// be shown: no row leads nowhere, however far it is followed.
    #[test]
    fn every_row_opens_an_entry() {
        let s = snapshot();
        let mut seen: Vec<Target> = Vec::new();
        let mut todo = vec![Target::All];
        while let Some(target) = todo.pop() {
            if seen.contains(&target) {
                continue;
            }
            let spec = spec(&s, &target, &one_commit);
            assert!(!spec.title.is_empty() && !spec.facts.is_empty(), "{target:?}");
            assert!(!spec.tables.is_empty() || spec.text.is_some(), "{target:?} shows nothing under its facts");
            for t in &spec.tables {
                assert_eq!(t.rows.len(), t.opens.len(), "{target:?} {}", t.name);
                assert!(t.rows.iter().all(|r| r.len() == t.columns.len()), "{target:?} {}", t.name);
                todo.extend(t.opens.iter().cloned());
            }
            seen.push(target);
        }
        // All, two cats, two topics, two days, three branches, three turns,
        // two reviews, a commit and the file it changed, a gate run and
        // its two suites.
        assert_eq!(seen.len(), 20, "{seen:?}");
    }

    #[test]
    fn a_cat_shows_its_state_its_work_and_its_branches() {
        let s = snapshot();
        let spec = spec(&s, &Target::Cat("nandi".into()), &none);
        assert_eq!(spec.heading, "Nandi");
        // A cat is named with its capital wherever it is shown.
        let all = super::spec(&s, &Target::All, &none);
        assert!(table(&all, "Cats").rows.iter().all(|r| r[0] == "Nandi" || r[0] == "Tava"));
        assert!(table(&all, "Topics").rows.iter().all(|r| r[0].starts_with("Nandi / ") || r[0].starts_with("Tava / ")));
        assert!(table(&all, "Branches").rows.iter().all(|r| r[0] == "Nandi"));
        assert!(spec.facts.contains(&fact("Approved, not landed", "1")) && spec.facts.contains(&fact("Turns", "2 (2 with usage recorded)")));
        assert_eq!(spec.bar.as_ref().map(|b| b.2.as_str()), Some("1 of 3"));
        assert_eq!(table(&spec, "Branches").rows.len(), 3);
        assert_eq!(table(&spec, "Topics").opens, vec![Target::Topic("nandi".into(), "pq-sigs".into())]);
        assert_eq!(table(&spec, "Reviews").rows.len(), 2);
    }

    #[test]
    fn a_topic_has_its_revisions_and_not_its_namesakes() {
        let s = snapshot();
        let spec = spec(&s, &Target::Topic("nandi".into(), "pq-sigs".into()), &none);
        let names: Vec<&str> = table(&spec, "Branches").rows.iter().map(|r| r[1].as_str()).collect();
        assert!(names.contains(&"pq-sigs") && names.contains(&"pq-sigs.2") && !names.contains(&"pq-sigs-extra"), "{names:?}");
        assert!(spec.facts.contains(&fact("Worked", "2026-12-05 to 2026-12-06")));
        assert_eq!(spec.words.as_ref().map(|w| w.1.as_str()), Some("Finish it"));
        assert_eq!(table(&spec, "Reviews").rows.len(), 2);
    }

    #[test]
    fn a_branch_shows_its_reviews_turns_and_commits() {
        let s = snapshot();
        let spec = spec(&s, &Target::Branch("cats/nandi/pq-sigs.2".into()), &one_commit);
        assert!(spec.facts.contains(&fact("Newest review", "approved")) && spec.facts.contains(&fact("Commits main lacks", "1")));
        assert_eq!(table(&spec, "Commits").rows[0][2], "Finish the thing");
        assert_eq!(table(&spec, "Turns").rows.len(), 1);
        // What pushed it and what the gate ran on it: the model its cat is
        // set to on the host that ran its turn, and the suites, by kind.
        assert!(spec.facts.contains(&fact("Model set", "other-model (high)")), "{:?}", spec.facts);
        assert!(spec.facts.contains(&fact("Gate", "2 of 3 passed, green")) && spec.facts.contains(&fact("Suites it ran", "3 selected: 1 Scheme, 1 shell")));
        let run = super::spec(&s, &table(&spec, "Gate Runs").opens[0], &none);
        assert!(run.facts.contains(&fact("Inventory", "7 passed, 0 failed")) && run.facts.contains(&fact("Parity", "not run")));
        assert_eq!(table(&run, "Suites").rows[0], vec!["test-repl.sh", "shell", "40"]);
        let suite = super::spec(&s, &table(&run, "Suites").opens[0], &none);
        assert!(suite.facts.contains(&fact("Kind", "shell")) && suite.facts.contains(&fact("Slowest", "40 s")));
        assert_eq!(table(&spec, "Commits").opens, vec![Target::Commit("abc123".into(), "cats/nandi/pq-sigs.2".into())]);
        // The commit shows its message and its files, and a file its changes.
        let commit = super::spec(&s, &table(&spec, "Commits").opens[0], &one_commit);
        assert_eq!(commit.heading, "Finish the thing");
        assert_eq!(commit.words.as_ref().map(|w| w.1.as_str()), Some("Its body, over two lines."));
        assert!(commit.facts.contains(&fact("Lines added", "3")) && commit.facts.contains(&fact("Author", "Nandi")));
        let patch = super::spec(&s, &table(&commit, "Files").opens[0], &one_commit);
        assert!(patch.facts.contains(&fact("Lines added", "3")) && patch.facts.contains(&fact("Lines removed", "1")));
        assert!(patch.text.as_deref().is_some_and(|t| t.contains("+more")));
        // A branch a review names that origin no longer has still opens.
        let landed = super::spec(&s, &Target::Branch("cats/nandi/landed".into()), &none);
        assert!(landed.facts.iter().any(|f| f.0 == "On origin"));
    }

    #[test]
    fn a_turn_shows_what_it_was_asked_and_what_it_used() {
        let s = snapshot();
        let i = s.turns.iter().position(|t| t.task == "Add a thing").unwrap();
        let spec = spec(&s, &Target::Turn(i), &none);
        assert_eq!(spec.words.as_ref().map(|w| w.1.as_str()), Some("Add a thing"));
        assert!(spec.facts.contains(&fact("Model calls", "42")) && spec.facts.contains(&fact("Cost", "$2.50")) && spec.facts.contains(&fact("Host", "fluffy")));
        assert_eq!(spec.bar.as_ref().map(|b| b.2.as_str()), Some("90%"));
        assert_eq!(table(&spec, "Same Topic").rows.len(), 2);
        let unmeasured = s.turns.iter().position(|t| t.cat == "tava").unwrap();
        assert!(super::spec(&s, &Target::Turn(unmeasured), &none).facts.contains(&fact("Usage", "not recorded for this turn")));
    }
}
