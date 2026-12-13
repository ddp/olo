//! What the window shows, read from Cyberspace's cats.
//!
//! Judgments (who herds, which cat is asleep, how many branches await the
//! gate and how they were reviewed) are `cats --summary`'s own: that
//! program derives them from every host's ledgers, and a second
//! derivation here would drift from it. Sums (tokens and cost by cat,
//! topic and day) are added here from the turn records themselves, each
//! cat host's `turns.sexp`: a host's ledger holds the turns that host
//! recorded, so the hosts' records are added, as `cats` adds them. The
//! branch list is origin's own, asked now (`git ls-remote`: this
//! computer's `refs/remotes` keep branches the gate landed and deleted,
//! 523 against origin's 418 on 2026-12-13), with each branch's newest
//! review from the hosts' `assignments.sexp`.
//!
//! Everything here reads. Nothing is dispatched, recorded, gated or
//! landed from this program.

use std::{
    collections::BTreeMap,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

use crate::sexp::{self, Value};

/// The cat hosts asked, unless `OLO_CATS_HOSTS` names others.
const HOSTS: &str = "fluffy om";
/// Each host's ledgers, under its home.
const LEDGERS: &str = ".claude/skills/cats";
const REVIEWS_MARK: &str = "@@olo-cats-reviews";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Usage {
    pub turns: u64,
    /// The turns whose usage was recorded (some products report none).
    pub measured: u64,
    pub seconds: f64,
    pub input: f64,
    pub cached: f64,
    pub output: f64,
    pub reasoning: f64,
    pub cost: f64,
}

impl Usage {
    pub fn add(&mut self, t: &Turn) {
        self.turns += 1;
        self.seconds += t.seconds;
        if let Some(u) = &t.usage {
            self.measured += 1;
            self.input += u[0];
            self.cached += u[1];
            self.output += u[2];
            self.reasoning += u[3];
            self.cost += u[4];
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Turn {
    pub cat: String,
    pub seconds: f64,
    pub topic: String,
    /// The day it ended (UTC), or "undated" for records from before
    /// turns carried an end.
    pub day: String,
    /// Input, cached, output, reasoning tokens and dollars.
    pub usage: Option<[f64; 5]>,
    /// How it ended: end_turn, timeout, cancelled, error.
    pub outcome: String,
    pub slices: f64,
    /// What it was asked, in the herder's line.
    pub task: String,
    /// Its assignment's ID, the host it ran on, the branch that
    /// published its commits and when it ended (UTC); "" where its record
    /// has none.
    pub id: String,
    pub host: String,
    pub branch: String,
    pub ended: String,
    /// The model calls it made, where its usage says.
    pub calls: f64,
}

/// A review record: `(reviewed ID REVIEWER VERDICT UTC (branch B)
/// (findings N))`.
#[derive(Clone, Debug, PartialEq)]
pub struct Review {
    pub id: String,
    pub reviewer: String,
    pub verdict: String,
    pub when: String,
    pub branch: String,
    pub findings: String,
}

/// One cat's paragraph of the summary, with what could be read of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CatLine {
    pub name: String,
    pub product: String,
    pub state: String,
    pub awaiting: Option<u64>,
    pub approved: Option<u64>,
    pub changes: Option<u64>,
    pub unreviewed: Option<u64>,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Branch {
    pub cat: String,
    pub name: String,
    /// Its tip's commit.
    pub sha: String,
    /// Its tip's commit time, seconds since 1970.
    pub tip: u64,
    /// Its newest review's verdict, if any host recorded one.
    pub review: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    /// When it was read, seconds since 1970.
    pub at: u64,
    /// `cats --summary`, whole, or why it could not be run.
    pub summary: Result<String, String>,
    pub overview: String,
    pub closing: String,
    pub cats: Vec<CatLine>,
    pub by_cat: Vec<(String, Usage)>,
    pub by_topic: Vec<(String, Usage)>,
    pub by_day: Vec<(String, Usage)>,
    pub total: Usage,
    pub branches: Vec<Branch>,
    /// Hosts whose ledgers could not be read, each with why.
    pub unread: Vec<(String, String)>,
    pub hosts: Vec<String>,
    /// Every turn and review read, for the detail windows: turns by when
    /// they ended, reviews by when they were made, newest first.
    pub turns: Vec<Turn>,
    pub reviews: Vec<Review>,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn home() -> String {
    std::env::var("HOME").unwrap_or_default()
}

fn repo() -> String {
    std::env::var("OLO_CATS_REPO").unwrap_or_else(|_| format!("{}/cyberspace", home()))
}

fn hosts() -> Vec<String> {
    std::env::var("OLO_CATS_HOSTS").unwrap_or_else(|_| HOSTS.into()).split_whitespace().map(str::to_owned).collect()
}

fn run(program: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(program).args(args).stdin(std::process::Stdio::null()).output().map_err(|e| format!("{program}: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        Err(err.lines().last().unwrap_or("it failed").trim().to_owned())
    }
}

/// `run`, with `input` given to the program.
fn run_with(program: &str, args: &[&str], input: &str) -> Result<String, String> {
    use std::{io::Write as _, process::Stdio};
    let mut child = Command::new(program).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| format!("{program}: {e}"))?;
    let mut stdin = child.stdin.take().ok_or("no input")?;
    let input = input.to_owned();
    let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
    let out = child.wait_with_output().map_err(|e| format!("{program}: {e}"))?;
    let _ = writer.join();
    if out.status.success() { Ok(String::from_utf8_lossy(&out.stdout).into_owned()) } else { Err("it failed".into()) }
}

/// The topic an assignment ID names: what follows STAMP-CAT-ACT-.
pub fn topic_of(id: &str, cat: &str) -> String {
    let mark = format!("-{cat}-");
    let Some(i) = id.find(&mark) else { return id.to_owned() };
    let rest = &id[i + mark.len()..];
    match rest.split_once('-') {
        Some((_act, topic)) if !topic.is_empty() => topic.to_owned(),
        _ => rest.to_owned(),
    }
}

/// A turn record: `(turn CAT SECONDS OUTCOME SLICES TASK USAGE field...)`.
pub fn turn_of(v: &Value) -> Option<Turn> {
    let l = v.list()?;
    if v.head() != Some("turn") || l.len() < 6 {
        return None;
    }
    let cat = l[1].text()?.to_owned();
    let seconds = l[2].number().unwrap_or(0.0);
    let fields = &l[6.min(l.len())..];
    let usage = Value::field(l, "usage").and_then(|u| Value::field(u, "turn")).map(|t| {
        let n = |name: &str| Value::field(t, name).and_then(|f| f.get(1)).and_then(Value::number).unwrap_or(0.0);
        [n("input"), n("cached"), n("output"), n("reasoning"), n("cost-usd")]
    });
    let said = |name: &str| Value::field(fields, name).and_then(|f| f.get(1)).and_then(Value::text);
    let id = said("assignment");
    let topic = id.map_or_else(|| "(no assignment)".to_owned(), |id| topic_of(id, &cat));
    let ended = said("ended").unwrap_or("");
    let day = ended.get(..10).unwrap_or("undated").to_owned();
    let calls = Value::field(l, "usage").and_then(|u| Value::field(u, "turn")).and_then(|t| Value::field(t, "calls")).and_then(|f| f.get(1)).and_then(Value::number).unwrap_or(0.0);
    Some(Turn {
        seconds,
        topic,
        day,
        usage,
        outcome: l[3].text().unwrap_or("").to_owned(),
        slices: l[4].number().unwrap_or(0.0),
        task: l[5].text().unwrap_or("").to_owned(),
        id: id.unwrap_or("").to_owned(),
        host: said("host").unwrap_or("").to_owned(),
        branch: said("branch").unwrap_or("").to_owned(),
        ended: ended.to_owned(),
        calls,
        cat,
    })
}

/// A review record's branch, time and verdict:
/// `(reviewed ID REVIEWER VERDICT UTC (branch B) ...)`.
fn review_of(v: &Value) -> Option<Review> {
    let l = v.list()?;
    if v.head() != Some("reviewed") || l.len() < 5 {
        return None;
    }
    let branch = Value::field(l, "branch")?.get(1)?.text()?.to_owned();
    let findings = Value::field(l, "findings").and_then(|f| f.get(1)).and_then(Value::text).unwrap_or("").to_owned();
    Some(Review { id: l[1].text().unwrap_or("").to_owned(), reviewer: l[2].text().unwrap_or("").to_owned(), verdict: l[3].text()?.to_owned(), when: l[4].text()?.to_owned(), branch, findings })
}

fn sorted(map: BTreeMap<String, Usage>, by_name_down: bool) -> Vec<(String, Usage)> {
    let mut v: Vec<_> = map.into_iter().collect();
    if by_name_down {
        v.reverse();
    } else {
        v.sort_by(|a, b| b.1.cost.total_cmp(&a.1.cost).then(b.1.turns.cmp(&a.1.turns)));
    }
    v
}

/// The first number that stands just before `what` in `text`.
fn count_before(text: &str, what: &str) -> Option<u64> {
    let i = text.find(what)?;
    text[..i].split_whitespace().last()?.parse().ok()
}

/// The summary's paragraphs: its opening, one a cat (each begins "Name
/// (Product) is ..."), and what follows the cats.
pub fn read_summary(text: &str) -> (String, Vec<CatLine>, String) {
    let paragraphs: Vec<String> = text.split("\n\n").map(|p| p.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|p| !p.is_empty()).collect();
    let (mut overview, mut cats, mut closing) = (Vec::new(), Vec::new(), Vec::new());
    for p in paragraphs {
        let cat = (|| {
            let (name, rest) = p.split_once(" (")?;
            let (product, rest) = rest.split_once(") is ")?;
            if name.contains(' ') || product.contains(' ') {
                return None;
            }
            let state = rest.split([',', '.']).next()?.to_owned();
            let gate = rest.find("on origin await the gate").map(|i| {
                let sentence = &rest[..i + rest[i..].find(". ").unwrap_or(rest.len() - i)];
                let start = sentence.rfind(". ").map_or(0, |s| s + 2);
                &sentence[start..]
            });
            let n = |what: &str| gate.and_then(|g| count_before(g, what));
            let awaiting = if rest.contains("has no branches on origin awaiting the gate") { Some(0) } else { n(" branch") };
            let zero_if_listed = |v: Option<u64>| v.or(awaiting.map(|_| 0));
            Some(CatLine {
                name: name.to_owned(),
                product: product.to_owned(),
                state,
                awaiting,
                approved: zero_if_listed(n(" approved")),
                changes: zero_if_listed(n(" with changes asked")),
                unreviewed: zero_if_listed(n(" unreviewed")),
                text: p.clone(),
            })
        })();
        match cat {
            Some(c) => cats.push(c),
            None if cats.is_empty() => overview.push(p),
            None => closing.push(p),
        }
    }
    (overview.join(" "), cats, closing.join(" "))
}

/// The turns and reviews in what a host sent: its `turns.sexp`, a mark,
/// and the review lines of its `assignments.sexp`.
pub fn read_host(text: &str) -> (Vec<Turn>, Vec<Review>) {
    let (turns, reviews) = text.split_once(REVIEWS_MARK).unwrap_or((text, ""));
    (turns.lines().filter_map(sexp::parse).filter_map(|v| turn_of(&v)).collect(), reviews.lines().filter_map(sexp::parse).filter_map(|v| review_of(&v)).collect())
}

/// origin's cats branches (`git ls-remote`'s lines, "SHA<tab>refs/heads/
/// cats/CAT/NAME"), each with its tip's time where `times` ("SHA|seconds"
/// a line, of the commits this computer has) knows it.
pub fn read_branches(refs: &str, times: &str) -> Vec<Branch> {
    let when: BTreeMap<&str, u64> = times.lines().filter_map(|l| l.split_once('|')).filter_map(|(sha, t)| Some((sha, t.trim().parse().ok()?))).collect();
    refs.lines()
        .filter_map(|line| {
            let (sha, name) = line.split_once('\t')?;
            let short = name.trim().strip_prefix("refs/heads/")?;
            let (cat, _) = short.strip_prefix("cats/")?.split_once('/')?;
            Some(Branch { cat: cat.to_owned(), name: short.to_owned(), sha: sha.to_owned(), tip: when.get(sha).copied().unwrap_or(0), review: None })
        })
        .collect()
}

pub fn assemble(summary: Result<String, String>, host_texts: Vec<(String, Result<String, String>)>, refs: Result<(String, String), String>, at: u64) -> Snapshot {
    let (overview, cats, closing) = summary.as_deref().map(read_summary).unwrap_or_default();
    let mut snap = Snapshot {
        at,
        summary,
        overview,
        closing,
        cats,
        by_cat: Vec::new(),
        by_topic: Vec::new(),
        by_day: Vec::new(),
        total: Usage::default(),
        branches: Vec::new(),
        unread: Vec::new(),
        hosts: Vec::new(),
        turns: Vec::new(),
        reviews: Vec::new(),
    };
    let (mut cat, mut topic, mut day) = (BTreeMap::new(), BTreeMap::new(), BTreeMap::new());
    let mut newest: BTreeMap<String, (String, String)> = BTreeMap::new();
    for (host, text) in host_texts {
        snap.hosts.push(host.clone());
        match text {
            Err(why) => snap.unread.push((host, why)),
            Ok(text) => {
                let (turns, reviews) = read_host(&text);
                for t in &turns {
                    snap.total.add(t);
                    cat.entry(t.cat.clone()).or_insert_with(Usage::default).add(t);
                    topic.entry(format!("{} / {}", t.cat, t.topic)).or_insert_with(Usage::default).add(t);
                    day.entry(t.day.clone()).or_insert_with(Usage::default).add(t);
                }
                for r in &reviews {
                    if newest.get(&r.branch).is_none_or(|(w, _)| *w <= r.when) {
                        newest.insert(r.branch.clone(), (r.when.clone(), r.verdict.clone()));
                    }
                }
                snap.turns.extend(turns);
                snap.reviews.extend(reviews);
            }
        }
    }
    snap.turns.sort_by(|a, b| b.ended.cmp(&a.ended));
    snap.reviews.sort_by(|a, b| b.when.cmp(&a.when));
    (snap.by_cat, snap.by_topic, snap.by_day) = (sorted(cat, false), sorted(topic, false), sorted(day, true));
    match refs {
        Ok((refs, times)) => {
            snap.branches = read_branches(&refs, &times);
            for b in &mut snap.branches {
                b.review = newest.get(&b.name).map(|(_, verdict)| verdict.clone());
            }
            // Approved first (they wait on a gate and a word), each kind
            // oldest first.
            let rank = |b: &Branch| match b.review.as_deref() {
                Some("approve") => 0,
                None => 1,
                Some(_) => 2,
            };
            snap.branches.sort_by(|a, b| rank(a).cmp(&rank(b)).then(a.tip.cmp(&b.tip)));
        }
        Err(why) => snap.unread.push(("origin".into(), why)),
    }
    snap
}

/// Everything, read now. Takes seconds: `cats` and this each ask the cat
/// hosts over ssh.
pub fn fetch() -> Snapshot {
    let repo = repo();
    let summary = run(&format!("{repo}/bin/cats"), &["--summary", "--no-color"]);
    let ask = format!("cat {LEDGERS}/turns.sexp; echo '{REVIEWS_MARK}'; grep -a '^(reviewed' {LEDGERS}/assignments.sexp; true");
    let texts = hosts()
        .into_iter()
        .map(|host| {
            let text = run("ssh", &["-o", "BatchMode=yes", "-o", "ConnectTimeout=5", &host, &ask]);
            (host, text)
        })
        .collect();
    let refs = run("git", &["-C", &repo, "ls-remote", "origin", "refs/heads/cats/*"]).map(|refs| {
        // The tips' times, of the commits this computer has fetched.
        let shas: String = refs.lines().filter_map(|l| l.split_once('\t')).map(|(sha, _)| format!("{sha}\n")).collect();
        let times = run_with("git", &["-C", &repo, "log", "--no-walk=unsorted", "--ignore-missing", "--format=%H|%ct", "--stdin"], &shas).unwrap_or_default();
        (refs, times)
    });
    assemble(summary, texts, refs, now())
}

/// What git says of this computer's checkout of Cyberspace, asked with
/// `args`; nothing where it fails (a commit not fetched here yet).
pub fn git(args: &[&str]) -> String {
    let repo = repo();
    let mut all = vec!["-C", repo.as_str()];
    all.extend_from_slice(args);
    run("git", &all).unwrap_or_default()
}

/// A cat's name as it is shown: the ledgers and branches spell it lower
/// case (tava), people and `cats --summary` with its capital (Tava).
pub fn proper(name: &str) -> String {
    let mut c = name.chars();
    c.next().map_or_else(String::new, |first| first.to_uppercase().chain(c).collect())
}

/// Tokens as a person reads them: 6.97 M, 66.1 k, 812.
pub fn tokens(n: f64) -> String {
    if n >= 1e9 {
        format!("{:.2} G", n / 1e9)
    } else if n >= 1e6 {
        format!("{:.2} M", n / 1e6)
    } else if n >= 1e3 {
        format!("{:.1} k", n / 1e3)
    } else {
        format!("{n:.0}")
    }
}

pub fn dollars(n: f64) -> String {
    format!("${n:.2}")
}

pub fn hours(seconds: f64) -> String {
    let m = (seconds / 60.0).round() as u64;
    if m >= 60 { format!("{}h {:02}m", m / 60, m % 60) } else { format!("{m}m") }
}

/// How long ago `then` was, as of `now`: 9d 11h, 3h 20m, 12m.
pub fn age(now: u64, then: u64) -> String {
    let m = now.saturating_sub(then) / 60;
    if then == 0 {
        "?".into()
    } else if m >= 48 * 60 {
        format!("{}d {}h", m / 1440, m % 1440 / 60)
    } else if m >= 60 {
        format!("{}h {:02}m", m / 60, m % 60)
    } else {
        format!("{m}m")
    }
}

/// `--dump`: what the window would show, as lines of text, for checking
/// against `cats efficiency` and `cats --summary`.
pub fn dump(s: &Snapshot) -> String {
    let mut out = String::new();
    let line = |out: &mut String, name: &str, u: &Usage| {
        out.push_str(&format!(
            "{name}: turns={} measured={} input={:.0} cached={:.0} output={:.0} reasoning={:.0} cost={:.2} seconds={:.0}\n",
            u.turns, u.measured, u.input, u.cached, u.output, u.reasoning, u.cost, u.seconds
        ));
    };
    match &s.summary {
        Ok(_) => out.push_str(&format!("summary: {} cats read; overview: {}\n", s.cats.len(), s.overview)),
        Err(why) => out.push_str(&format!("summary: unavailable: {why}\n")),
    }
    for c in &s.cats {
        out.push_str(&format!("cat {} ({}) {}: awaiting={:?} approved={:?} changes={:?} unreviewed={:?}\n", c.name, c.product, c.state, c.awaiting, c.approved, c.changes, c.unreviewed));
    }
    for (name, u) in &s.by_cat {
        line(&mut out, name, u);
    }
    line(&mut out, "total", &s.total);
    out.push_str(&format!("topics={} days={}\n", s.by_topic.len(), s.by_day.len()));
    let mut per: BTreeMap<&str, [u64; 3]> = BTreeMap::new();
    for b in &s.branches {
        let e = per.entry(&b.cat).or_default();
        e[match b.review.as_deref() {
            Some("approve") => 0,
            Some(_) => 1,
            None => 2,
        }] += 1;
    }
    for (cat, [approved, other, none]) in per {
        out.push_str(&format!("branches {cat}: {} (approved={approved} other-verdict={other} unreviewed={none})\n", approved + other + none));
    }
    for (host, why) in &s.unread {
        out.push_str(&format!("unread {host}: {why}\n"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const TURNS: &str = r#"(turn nandi 798 end_turn 1 "Add a thing" (usage (session "local-aa") (turn (calls 42) (input 6973013) (cached 6686063) (output 66124) (reasoning 31364) (cost-usd 2.5)) (total (calls 42) (input 1) (cost-usd 99)) (context-peak 0 0)) (assignment "htqbv-nandi-do-pq-tcb-cqo-and-envelope") (host "fluffy") (branch "cats/nandi/pq-tcb-cqo-and-envelope") (syntax 2 0) (ended "2026-12-05T02:33:23Z"))
(turn mithuna 8 end_turn 0 "sandboxed reply" (usage unavailable "not collected") (assignment "htwvd-mithuna-probe-acp-reply-fluffy") (host "fluffy") (ended "2026-12-10T23:37:49Z"))
(turn nandi 100 timeout 1 "an old one" (usage (turn (input 10) (cost-usd 0.5))))
(turn nandi 5 end_turn
@@olo-cats-reviews
(reviewed "2026-10-06T04:02Z-nandi-rev-defects1" nandi request-changes "2026-10-06T04:05Z" (branch "cats/naga/defects1") (findings 3))
(reviewed "x" tava approve "2026-10-07T04:05Z" (branch "cats/naga/defects1") (findings 0))
"#;

    #[test]
    fn turns_add_up_by_cat_topic_and_day() {
        let refs = ("aa\trefs/heads/cats/naga/defects1\nbb\trefs/heads/cats/tava/new\ncc\trefs/heads/main\n".to_owned(), "aa|100\nbb|50\n".to_owned());
        let s = assemble(Err("no cats here".into()), vec![("fluffy".into(), Ok(TURNS.into())), ("om".into(), Err("unreachable".into()))], Ok(refs), 1000);
        // The torn last turn is skipped, as the ledger's own reader skips it.
        assert_eq!(s.total.turns, 3);
        assert_eq!(s.total.measured, 2);
        assert_eq!(s.total.cost, 3.0);
        assert_eq!(s.total.input, 6973023.0);
        let nandi = &s.by_cat.iter().find(|(n, _)| n == "nandi").unwrap().1;
        assert_eq!((nandi.turns, nandi.seconds), (2, 898.0));
        // (This turn's own figures, not its session's running total.)
        assert_eq!(nandi.cost, 3.0);
        assert!(s.by_topic.iter().any(|(n, _)| n == "nandi / pq-tcb-cqo-and-envelope"));
        assert!(s.by_topic.iter().any(|(n, _)| n == "nandi / (no assignment)"));
        assert_eq!(s.by_day.iter().map(|(d, _)| d.as_str()).collect::<Vec<_>>(), ["undated", "2026-12-10", "2026-12-05"]);
        assert_eq!(s.unread, vec![("om".to_owned(), "unreachable".to_owned())]);
        // The newest review of a branch is its review; approved ones lead.
        assert_eq!(s.branches.len(), 2);
        assert_eq!(s.branches[0].tip, 100);
        assert_eq!((s.branches[0].name.as_str(), s.branches[0].review.as_deref()), ("cats/naga/defects1", Some("approve")));
        assert_eq!((s.branches[1].cat.as_str(), s.branches[1].review.as_deref()), ("tava", None));
    }

    #[test]
    fn an_assignment_names_its_topic() {
        assert_eq!(topic_of("htqbv-nandi-do-pq-tcb-cqo-and-envelope", "nandi"), "pq-tcb-cqo-and-envelope");
        assert_eq!(topic_of("2026-10-06T04:02Z-nandi-rev-defects1", "nandi"), "defects1");
        assert_eq!(topic_of("something-else", "nandi"), "something-else");
    }

    #[test]
    fn the_summary_reads_into_its_cats() {
        let text = "Seen from inferno at 2026-12-13 11:15 PST. Gemini herds the cats, since\n2026-12-12T23:38:42Z (epoch 21). No cat is working; all 5 are asleep.\n\nTava (Codex) is asleep, last active 25h51m ago. Its turns run on whichever\nhost assigns them. 186 branches on origin await the gate: 54 approved, 8 with\nchanges asked and 124 unreviewed. 43 have passed a gate run. Over 869 turns on\nrecord, 34 ran out of time (4%); 264 of its 351 reviews approved.\n\nMithuna (Gemini) is asleep, last active 63h26m ago. It has no branches on origin awaiting the gate. It took no\nturns.\n\nNaga (Grok) is asleep, last active 25h50m ago. 7 branches on origin await the gate: 1 approved and 6\nunreviewed. The newest is x.\n\nAcross all cats, no turns were recorded in the last 24 hours.\n";
        let (overview, cats, closing) = read_summary(text);
        assert!(overview.starts_with("Seen from inferno") && overview.contains("Gemini herds the cats, since 2026-12-12"));
        assert_eq!(cats.len(), 3);
        assert_eq!((cats[0].name.as_str(), cats[0].product.as_str(), cats[0].state.as_str()), ("Tava", "Codex", "asleep"));
        assert_eq!((cats[0].awaiting, cats[0].approved, cats[0].changes, cats[0].unreviewed), (Some(186), Some(54), Some(8), Some(124)));
        assert_eq!((cats[1].awaiting, cats[1].approved), (Some(0), Some(0)));
        assert_eq!((cats[2].awaiting, cats[2].approved, cats[2].changes, cats[2].unreviewed), (Some(7), Some(1), Some(0), Some(6)));
        assert!(closing.starts_with("Across all cats"));
    }

    #[test]
    fn figures_read_as_a_person_reads_them() {
        assert_eq!((proper("tava").as_str(), proper("Naga").as_str(), proper("").as_str()), ("Tava", "Naga", ""));
        assert_eq!(tokens(6973013.0), "6.97 M");
        assert_eq!(tokens(66124.0), "66.1 k");
        assert_eq!(tokens(812.0), "812");
        assert_eq!(hours(798.0), "13m");
        assert_eq!(hours(7260.0), "2h 01m");
        assert_eq!(age(1000 + 9 * 86400 + 3600, 1000), "9d 1h");
    }
}
