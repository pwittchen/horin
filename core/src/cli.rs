//! `horin` on the command line (SPEC.md §11.4): the app binary doubles as a CLI.
//!
//! Only the app may read the user's calendars (macOS grants Calendar access per app), so every
//! command asks the running app through its control socket ([`crate::control`]) to run one of
//! the MCP tools as the user, starting horin in the background first when it isn't running.
//! This module turns arguments into tool calls and their answers into text.

use std::collections::HashMap;
use std::io::{IsTerminal, Read, Write};
use std::path::PathBuf;

use chrono::{DateTime, Datelike, Local, NaiveDate, NaiveTime, TimeZone};
use serde_json::{Value, json};

use crate::clock::{self, MINUTE};

const USAGE: &str = "\
horin — time, on your terms

Usage: horin <command> [arguments] [options]

Agenda
  today                          Today's events
  tomorrow                       Tomorrow's events
  week                           Today and the next 6 days
  agenda [day] [last day]        Events day by day      [--days N] (default: today, 7 days)
  next                           The event the menu bar shows
  search <query>                 Search titles, locations and notes   [--from DAY] [--to DAY]
  show <event>                   Everything about an event
  free <duration>                Free time              [--from DAY] [--days N]
                                                        [--hours 09:00-18:00 | any] [--weekends]
                                                        [--all-day]  (all-day events count as busy)
  calendars                      Accounts and calendars

Events
  add <title> <when>             Create an event        [--for DURATION] [event options]
  edit <event>                   Change an event        [--title T] [--start WHEN] [--end WHEN]
                                                        [--for DURATION] [event options] [--future]
  delete <event>                 Delete an event        [--future: and the following ones]

App
  open [day | event]             Open horin (on a day or an event)
  mcp                            stdio bridge to horin's MCP server, for MCP clients
  help, version

Event options
  -c, --calendar <calendar>      Calendar of the event (default: your default calendar)
      --location <text>          Location
      --notes <text | ->         Notes (`-` reads them from stdin)
      --url <url>                URL
      --alert <minutes | none>   An alert before the start (repeatable)
      --repeat <rule>            never, daily, weekdays, weekly, biweekly, monthly or yearly
      --until <day>              Last day of the series
      --free, --busy             Show as free / busy

Options
  -c, --calendar <calendar>      Only these calendars (repeatable; by name, Account/Name or id)
      --ids                      Show event and calendar ids
      --json                     Machine-readable output

<when> is a day, a time, or both, optionally a range:
  tomorrow 9:30   fri 14:00-15:30   2026-12-24   mon - wed   10am to 11:15am   +3 9:00
A day alone makes an all-day event. Days: today, tomorrow, yesterday, a weekday (the next one,
today included), +N (days from today) or YYYY-MM-DD.
<event> is an event id (see --ids) or a title: the next event with that title.
<duration> is minutes or e.g. 45m, 1h, 1h30m, 2d.
";

/// Options that take a value.
const VALUE_FLAGS: &[&str] = &[
    "--calendar",
    "--days",
    "--from",
    "--to",
    "--hours",
    "--for",
    "--title",
    "--start",
    "--end",
    "--location",
    "--notes",
    "--url",
    "--alert",
    "--repeat",
    "--until",
];
/// Options without a value.
const BOOL_FLAGS: &[&str] = &[
    "--json",
    "--ids",
    "--weekends",
    "--all-day",
    "--free",
    "--busy",
    "--future",
    "--help",
];

pub const COMMANDS: &[&str] = &[
    "today",
    "tomorrow",
    "week",
    "agenda",
    "next",
    "search",
    "show",
    "free",
    "calendars",
    "add",
    "edit",
    "delete",
    "open",
    "mcp",
    "help",
    "version",
];

/// Whether this process is the CLI (else the app). Arguments that macOS passes to apps
/// (`-psn_…`, `-NS…`, `-Apple…`) mean the app; any other argument means the CLI. Without
/// arguments it is the CLI when started through a link or `$PATH` (`horin` in a terminal),
/// the app when started by its own path (Finder, `open`, `tauri dev`).
pub fn wanted(args: &[String]) -> bool {
    match args.first() {
        Some(a) => !(a.starts_with("-psn") || a.starts_with("-NS") || a.starts_with("-Apple")),
        None => invoked_via_link(),
    }
}

fn invoked_via_link() -> bool {
    let Some(argv0) = std::env::args_os().next() else {
        return false;
    };
    let p = PathBuf::from(&argv0);
    !argv0.to_string_lossy().contains('/')
        || std::fs::symlink_metadata(&p).is_ok_and(|m| m.file_type().is_symlink())
}

/// Runs the CLI with the process's arguments; returns the exit code.
pub fn main(args: &[String]) -> i32 {
    if args.first().map(String::as_str) == Some("mcp") {
        return crate::mcp::bridge::run();
    }
    let cfg = std::fs::read_to_string(crate::config::config_path())
        .ok()
        .and_then(|t| crate::config::parse(&t).ok())
        .unwrap_or_default();
    let color = std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none();
    let mut call = crate::control::call;
    let mut stdin = || {
        let mut s = String::new();
        std::io::stdin().read_to_string(&mut s).ok().map(|_| s)
    };
    let mut ctx = Ctx {
        call: &mut call,
        stdin: &mut stdin,
        now: clock::now_ms(),
        h12: cfg.view.time_format == "12h",
        dates: clock::DateStyle::from_config(&cfg.view.date_format),
        default_minutes: i64::from(cfg.events.default_duration.max(5)),
        color,
    };
    let mut out = std::io::stdout().lock();
    let mut err = std::io::stderr().lock();
    run(args, &mut ctx, &mut out, &mut err)
}

/// What a command runs against: the app (`call`), stdin, the clock and a few settings. Tests
/// fill it with fakes.
pub struct Ctx<'a> {
    pub call: &'a mut dyn FnMut(&str, Value) -> Result<Value, String>,
    pub stdin: &'a mut dyn FnMut() -> Option<String>,
    pub now: i64,
    /// `[view] time_format = "12h"`
    pub h12: bool,
    /// `[view] date_format`
    pub dates: clock::DateStyle,
    /// `[events] default_duration`
    pub default_minutes: i64,
    pub color: bool,
}

impl Ctx<'_> {
    fn today(&self) -> NaiveDate {
        clock::local_date(self.now)
    }

    fn tool(&mut self, name: &str, args: Value) -> Result<Value, Fail> {
        (self.call)(name, args).map_err(Fail::from)
    }
}

// ───────────────────────────── arguments ─────────────────────────────

#[derive(Debug, Default)]
pub struct Args {
    pub pos: Vec<String>,
    flags: HashMap<String, Vec<String>>,
}

impl Args {
    pub fn parse(args: &[String]) -> Result<Args, String> {
        let mut a = Args::default();
        let mut it = args.iter();
        let mut only_pos = false;
        while let Some(arg) = it.next() {
            // `+3` (a day) and `-` (stdin) are values, not options.
            if only_pos || !arg.starts_with('-') || arg == "-" {
                a.pos.push(arg.clone());
                continue;
            }
            if arg == "--" {
                only_pos = true;
                continue;
            }
            let (name, inline) = match arg.split_once('=') {
                Some((n, v)) if n.starts_with("--") => (n, Some(v.to_string())),
                _ => (arg.as_str(), None),
            };
            let name = match name {
                "-c" => "--calendar",
                "-h" => "--help",
                n => n,
            };
            if VALUE_FLAGS.contains(&name) {
                let v = match inline {
                    Some(v) => v,
                    None => it.next().ok_or(format!("{name} needs a value"))?.clone(),
                };
                a.flags.entry(name.to_string()).or_default().push(v);
            } else if BOOL_FLAGS.contains(&name) {
                a.flags.entry(name.to_string()).or_default();
            } else {
                return Err(format!("unknown option: {arg}"));
            }
        }
        Ok(a)
    }

    pub fn has(&self, flag: &str) -> bool {
        self.flags.contains_key(flag)
    }

    /// The last value of an option.
    pub fn value(&self, flag: &str) -> Option<&str> {
        self.flags
            .get(flag)
            .and_then(|v| v.last())
            .map(String::as_str)
    }

    pub fn values(&self, flag: &str) -> &[String] {
        self.flags.get(flag).map_or(&[], Vec::as_slice)
    }

    fn arg(&self, i: usize, what: &str) -> Result<&str, Fail> {
        self.pos
            .get(i)
            .map(String::as_str)
            .ok_or_else(|| usage(format!("missing {what}")))
    }

    /// The positional arguments from `i` on, as one string.
    fn rest(&self, i: usize) -> String {
        self.pos.get(i..).unwrap_or_default().join(" ")
    }

    fn at_most(&self, n: usize) -> Result<(), Fail> {
        match self.pos.get(n) {
            Some(extra) => Err(usage(format!("unexpected argument: {extra}"))),
            None => Ok(()),
        }
    }
}

// ───────────────────────────── running ─────────────────────────────

/// A failure: the message and the exit code (2 for usage errors).
#[derive(Debug)]
pub struct Fail(String, i32);

impl From<String> for Fail {
    fn from(s: String) -> Self {
        Fail(s, 1)
    }
}

fn usage(msg: impl Into<String>) -> Fail {
    Fail(format!("{}\nRun `horin help` for usage.", msg.into()), 2)
}

/// The CLI with explicit context and output (tests drive it this way).
pub fn run(args: &[String], ctx: &mut Ctx, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    match run_inner(args, ctx, out) {
        Ok(code) => code,
        Err(Fail(msg, code)) => {
            let _ = writeln!(err, "horin: {msg}");
            code
        }
    }
}

#[allow(clippy::too_many_lines)] // one flat dispatch of the commands
fn run_inner(args: &[String], ctx: &mut Ctx, out: &mut dyn Write) -> Result<i32, Fail> {
    let Some(cmd) = args.first().map(String::as_str) else {
        write!(out, "{USAGE}").map_err(io)?;
        return Ok(0);
    };
    if matches!(cmd, "help" | "-h" | "--help") {
        write!(out, "{USAGE}").map_err(io)?;
        return Ok(0);
    }
    if matches!(cmd, "version" | "-V" | "--version") {
        writeln!(out, "horin {}", env!("CARGO_PKG_VERSION")).map_err(io)?;
        return Ok(0);
    }
    if !COMMANDS.contains(&cmd) {
        return Err(usage(format!("unknown command: {cmd}")));
    }
    let a = Args::parse(&args[1..]).map_err(usage)?;
    if a.has("--help") {
        write!(out, "{USAGE}").map_err(io)?;
        return Ok(0);
    }
    let mut w = Out {
        out,
        json: a.has("--json"),
        color: ctx.color,
        h12: ctx.h12,
        dates: ctx.dates,
        ids: a.has("--ids"),
    };
    let today = ctx.today();
    match cmd {
        "today" => {
            a.at_most(0)?;
            agenda(ctx, &a, &mut w, today, 1)
        }
        "tomorrow" => {
            a.at_most(0)?;
            agenda(ctx, &a, &mut w, today + chrono::Days::new(1), 1)
        }
        "week" => {
            a.at_most(0)?;
            agenda(ctx, &a, &mut w, today, 7)
        }
        "agenda" => {
            a.at_most(2)?;
            let first = match a.pos.first() {
                Some(d) => day_arg(d, today)?,
                None => today,
            };
            let days = match (a.pos.get(1), a.value("--days")) {
                (Some(_), Some(_)) => return Err(usage("give a last day or --days, not both")),
                (Some(last), None) => {
                    let last = day_arg(last, today)?;
                    let n = (last - first).num_days() + 1;
                    if n < 1 {
                        return Err(usage("the last day is before the first"));
                    }
                    n
                }
                (None, Some(n)) => count(n, "--days")?,
                (None, None) => 7,
            };
            agenda(ctx, &a, &mut w, first, days)
        }
        "next" => {
            a.at_most(0)?;
            next(ctx, &mut w)
        }
        "search" => search(ctx, &a, &mut w),
        "show" => {
            let e = resolve_event(ctx, &a.rest(0), "an event")?;
            w.show(&e)?;
            Ok(0)
        }
        "free" => free(ctx, &a, &mut w),
        "calendars" => {
            a.at_most(0)?;
            let v = ctx.tool("list_calendars", json!({}))?;
            w.calendars(&v)?;
            Ok(0)
        }
        "add" => add(ctx, &a, &mut w),
        "edit" => edit(ctx, &a, &mut w),
        "delete" => {
            let e = resolve_event(ctx, &a.rest(0), "an event")?;
            let mut args = json!({"id": e["id"]});
            if a.has("--future") {
                args["span"] = json!("future");
            }
            let v = ctx.tool("delete_event", args)?;
            if w.json {
                w.raw(&v)?;
            } else {
                let what = if a.has("--future") && e["repeat"].is_string() {
                    " and the following ones"
                } else {
                    ""
                };
                w.line(&format!(
                    "Deleted “{}” · {}{what}",
                    title(&e),
                    w.when(&e, true)
                ))?;
            }
            Ok(0)
        }
        "open" => {
            let target = a.rest(0);
            let args = if target.is_empty() {
                json!({})
            } else if let Ok(day) = parse_day(&target, today) {
                json!({"date": clock::format_date(day)})
            } else {
                let e = resolve_event(ctx, &target, "a day or an event")?;
                json!({"event_id": e["id"]})
            };
            let v = ctx.tool("open_in_horin", args)?;
            if w.json {
                w.raw(&v)?;
            }
            Ok(0)
        }
        _ => Err(usage(format!("unknown command: {cmd}"))),
    }
}

#[allow(clippy::needless_pass_by_value)] // used as `map_err(io)`
fn io(e: std::io::Error) -> Fail {
    Fail(e.to_string(), 1)
}

fn day_arg(s: &str, today: NaiveDate) -> Result<NaiveDate, Fail> {
    parse_day(s, today).map_err(usage)
}

fn count(s: &str, what: &str) -> Result<i64, Fail> {
    s.parse::<i64>()
        .ok()
        .filter(|n| *n >= 1)
        .ok_or_else(|| usage(format!("{what} needs a positive number, not {s}")))
}

/// Ids of the calendars named by `--calendar` (all their matches), or `None` without it.
fn calendar_filter(ctx: &mut Ctx, a: &Args) -> Result<Option<Vec<String>>, Fail> {
    let names = a.values("--calendar");
    if names.is_empty() {
        return Ok(None);
    }
    let all = calendar_list(ctx)?;
    let mut ids = vec![];
    for name in names {
        let found = match_calendars(&all, name);
        if found.is_empty() {
            return Err(Fail::from(format!("no calendar named “{name}”")));
        }
        ids.extend(found.into_iter().map(|c| c.id.clone()));
    }
    Ok(Some(ids))
}

/// One calendar, from `list_calendars`.
#[derive(Debug, Clone, PartialEq)]
pub struct Cal {
    pub id: String,
    pub title: String,
    pub account: String,
    pub writable: bool,
}

fn calendar_list(ctx: &mut Ctx) -> Result<Vec<Cal>, Fail> {
    let v = ctx.tool("list_calendars", json!({}))?;
    Ok(flatten_calendars(&v))
}

pub fn flatten_calendars(v: &Value) -> Vec<Cal> {
    let mut out = vec![];
    for acc in v["accounts"].as_array().into_iter().flatten() {
        for c in acc["calendars"].as_array().into_iter().flatten() {
            out.push(Cal {
                id: str_of(&c["id"]).into(),
                title: str_of(&c["title"]).into(),
                account: str_of(&acc["account"]).into(),
                writable: c["writable"].as_bool().unwrap_or(false),
            });
        }
    }
    out
}

/// Calendars called `name`: its id, `Account/Title` or the title, ignoring case.
pub fn match_calendars<'a>(all: &'a [Cal], name: &str) -> Vec<&'a Cal> {
    if let Some(c) = all.iter().find(|c| c.id == name) {
        return vec![c];
    }
    let name = name.trim().to_lowercase();
    let qualified: Vec<&Cal> = all
        .iter()
        .filter(|c| format!("{}/{}", c.account, c.title).to_lowercase() == name)
        .collect();
    if !qualified.is_empty() {
        return qualified;
    }
    all.iter()
        .filter(|c| c.title.to_lowercase() == name)
        .collect()
}

/// The one writable calendar called `name`.
fn target_calendar(ctx: &mut Ctx, name: &str) -> Result<String, Fail> {
    let all = calendar_list(ctx)?;
    let found = match_calendars(&all, name);
    if found.is_empty() {
        return Err(Fail::from(format!("no calendar named “{name}”")));
    }
    let writable: Vec<&&Cal> = found.iter().filter(|c| c.writable).collect();
    match writable.as_slice() {
        [one] => Ok(one.id.clone()),
        [] => Err(Fail::from(format!("calendar “{name}” is read-only"))),
        many => Err(Fail::from(format!(
            "several calendars are called “{name}”: {} — use Account/Name or the id",
            many.iter()
                .map(|c| format!("{}/{}", c.account, c.title))
                .collect::<Vec<_>>()
                .join(", ")
        ))),
    }
}

/// An event named by its id or its title (the next event with that title).
fn resolve_event(ctx: &mut Ctx, what: &str, kind: &str) -> Result<Value, Fail> {
    let what = what.trim();
    if what.is_empty() {
        return Err(usage(format!("missing {kind}")));
    }
    if what.contains('@')
        && let Ok(e) = ctx.tool("get_event", json!({"id": what}))
    {
        return Ok(e);
    }
    let found = ctx.tool("search_events", json!({"query": what}))?;
    let events = found["events"].as_array().cloned().unwrap_or_default();
    let now = ctx.now;
    let ends_later = |e: &Value| bounds(e).is_some_and(|(_, end)| end > now);
    let exact = events
        .iter()
        .filter(|e| str_of(&e["title"]).trim().eq_ignore_ascii_case(what) && ends_later(e))
        .min_by_key(|e| bounds(e).map_or(i64::MAX, |(s, _)| s));
    if let Some(e) = exact {
        return ctx.tool("get_event", json!({"id": e["id"]}));
    }
    let upcoming: Vec<&Value> = events.iter().filter(|e| ends_later(e)).collect();
    if upcoming.is_empty() {
        return Err(Fail::from(format!("no upcoming event called “{what}”")));
    }
    let titles: Vec<String> = upcoming
        .iter()
        .take(5)
        .map(|e| format!("  {}", title(e)))
        .collect();
    Err(Fail::from(format!(
        "no upcoming event called exactly “{what}”; did you mean:\n{}",
        titles.join("\n")
    )))
}

// ───────────────────────────── commands ─────────────────────────────

fn agenda(ctx: &mut Ctx, a: &Args, w: &mut Out, first: NaiveDate, days: i64) -> Result<i32, Fail> {
    if days > 366 {
        return Err(usage("at most 366 days"));
    }
    let days = usize::try_from(days).unwrap_or(1);
    let bounds = clock::day_bounds(first, days);
    let mut args = json!({
        "start": clock::iso_local(bounds[0]),
        "end": clock::iso_local(bounds[days]),
    });
    if let Some(ids) = calendar_filter(ctx, a)? {
        args["calendar_ids"] = json!(ids);
    }
    let v = ctx.tool("list_events", args)?;
    if w.json {
        w.raw(&v)?;
        return Ok(0);
    }
    let events = v["events"].as_array().cloned().unwrap_or_default();
    let today = ctx.today();
    for d in 0..days {
        let date = first + chrono::Days::new(d as u64);
        let (ds, de) = (bounds[d], bounds[d + 1]);
        let of_day: Vec<&Value> = events.iter().filter(|e| bounds_of_day(e, ds, de)).collect();
        if days > 1 && of_day.is_empty() {
            continue;
        }
        w.heading(&day_heading(date, today, w.dates))?;
        if of_day.is_empty() {
            w.dim_line("  No events")?;
        }
        for e in of_day {
            w.agenda_line(e, ds, de)?;
        }
    }
    if days > 1 && events.is_empty() {
        w.dim_line("No events")?;
    }
    Ok(0)
}

/// Whether event `e` touches the day `[ds, de)`.
fn bounds_of_day(e: &Value, ds: i64, de: i64) -> bool {
    bounds(e).is_some_and(|(s, end)| (s < de && end > ds) || (s == end && s >= ds && s < de))
}

fn next(ctx: &mut Ctx, w: &mut Out) -> Result<i32, Fail> {
    let v = ctx.tool("next_event", json!({}))?;
    if w.json {
        w.raw(&v)?;
        return Ok(0);
    }
    let e = &v["event"];
    if e.is_null() {
        w.dim_line("Nothing coming up")?;
        return Ok(0);
    }
    w.line(&format!("{} · {}", title(e), str_of(&v["relative"])))?;
    let mut detail = vec![w.span(e), str_of(&e["calendar"]).to_owned()];
    if let Some(l) = e["location"].as_str() {
        detail.push(l.to_owned());
    }
    if let Some(link) = e["conference_link"].as_str() {
        detail.push(link.to_owned());
    }
    w.dim_line(&format!("  {}", detail.join(" · ")))?;
    Ok(0)
}

fn search(ctx: &mut Ctx, a: &Args, w: &mut Out) -> Result<i32, Fail> {
    let query = a.rest(0);
    if query.trim().is_empty() {
        return Err(usage("missing search text"));
    }
    let today = ctx.today();
    let mut args = json!({"query": query});
    if let Some(from) = a.value("--from") {
        args["start"] = json!(clock::format_date(day_arg(from, today)?));
    }
    if let Some(to) = a.value("--to") {
        let last = day_arg(to, today)?;
        args["end"] = json!(clock::format_date(last + chrono::Days::new(1)));
    }
    if let Some(ids) = calendar_filter(ctx, a)? {
        args["calendar_ids"] = json!(ids);
    }
    let v = ctx.tool("search_events", args)?;
    if w.json {
        w.raw(&v)?;
        return Ok(0);
    }
    let events = v["events"].as_array().cloned().unwrap_or_default();
    if events.is_empty() {
        w.dim_line("No events found")?;
    }
    for e in &events {
        w.list_line(e)?;
    }
    Ok(0)
}

fn free(ctx: &mut Ctx, a: &Args, w: &mut Out) -> Result<i32, Fail> {
    a.at_most(1)?;
    let minutes = parse_duration(a.arg(0, "a duration, e.g. 1h")?).map_err(usage)?;
    let today = ctx.today();
    let from = match a.value("--from") {
        Some(d) => day_arg(d, today)?,
        None => today,
    };
    let days = a.value("--days").map_or(Ok(7), |n| count(n, "--days"))?;
    if days > 62 {
        return Err(usage("at most 62 days"));
    }
    let start = if from == today {
        // Not the part of today that is over.
        ctx.now.div_euclid(MINUTE) * MINUTE
    } else {
        clock::midnight(from)
    };
    let end = clock::midnight(from + chrono::Days::new(u64::try_from(days).unwrap_or(7)));
    let mut args = json!({
        "start": clock::iso_local(start),
        "end": clock::iso_local(end),
        "duration_minutes": minutes,
        "include_weekends": a.has("--weekends"),
        "all_day_busy": a.has("--all-day"),
    });
    if let Some(h) = a.value("--hours") {
        args["working_hours"] = json!(h);
    }
    if let Some(ids) = calendar_filter(ctx, a)? {
        args["calendar_ids"] = json!(ids);
    }
    let v = ctx.tool("find_free_time", args)?;
    if w.json {
        w.raw(&v)?;
        return Ok(0);
    }
    let slots = v["free"].as_array().cloned().unwrap_or_default();
    if slots.is_empty() {
        w.dim_line("No free time found")?;
    }
    let mut last_day = None;
    for s in &slots {
        let (Some(st), Some(en)) = (
            s["start"].as_str().and_then(clock::parse_iso),
            s["end"].as_str().and_then(clock::parse_iso),
        ) else {
            continue;
        };
        let day = clock::local_date(st);
        if last_day != Some(day) {
            w.heading(&day_heading(day, today, w.dates))?;
            last_day = Some(day);
        }
        let len = s["minutes"].as_i64().unwrap_or((en - st) / MINUTE);
        let range = format!("{}–{}", w.time(st), w.time(en));
        w.line(&format!(
            "  {range:<w$}  {}",
            hours_minutes(len),
            w = w.range_width()
        ))?;
    }
    Ok(0)
}

/// The fields `add` and `edit` share.
fn event_options(ctx: &mut Ctx, a: &Args, args: &mut Value) -> Result<(), Fail> {
    if let Some(c) = a.value("--calendar") {
        args["calendar_id"] = json!(target_calendar(ctx, c)?);
    }
    for (flag, key) in [("--location", "location"), ("--url", "url")] {
        if let Some(v) = a.value(flag) {
            args[key] = json!(v);
        }
    }
    if let Some(notes) = a.value("--notes") {
        let notes = if notes == "-" {
            (ctx.stdin)().unwrap_or_default()
        } else {
            notes.to_owned()
        };
        args["notes"] = json!(notes.trim_end());
    }
    let alerts = a.values("--alert");
    if !alerts.is_empty() {
        let mut list = vec![];
        for al in alerts {
            if al.eq_ignore_ascii_case("none") {
                continue;
            }
            list.push(parse_duration(al).map_err(usage)?);
        }
        args["alerts_minutes"] = json!(list);
    }
    if let Some(r) = a.value("--repeat") {
        let r = r.to_lowercase();
        if ![
            "never", "daily", "weekdays", "weekly", "biweekly", "monthly", "yearly",
        ]
        .contains(&r.as_str())
        {
            return Err(usage(format!(
                "--repeat is never, daily, weekdays, weekly, biweekly, monthly or yearly, not {r}"
            )));
        }
        args["repeat"] = json!(r);
    }
    if let Some(u) = a.value("--until") {
        if a.value("--repeat").is_none() {
            return Err(usage("--until goes with --repeat"));
        }
        args["repeat_until"] = json!(clock::format_date(day_arg(u, ctx.today())?));
    }
    match (a.has("--free"), a.has("--busy")) {
        (true, true) => return Err(usage("--free or --busy, not both")),
        (true, false) => args["availability"] = json!("free"),
        (false, true) => args["availability"] = json!("busy"),
        (false, false) => {}
    }
    Ok(())
}

fn add(ctx: &mut Ctx, a: &Args, w: &mut Out) -> Result<i32, Fail> {
    let name = a.arg(0, "a title")?.to_owned();
    let when = a.rest(1);
    if when.trim().is_empty() {
        return Err(usage(
            "missing when, e.g. `tomorrow 9:30` or `fri 14:00-15:00`",
        ));
    }
    let span = parse_span(&when, ctx.today()).map_err(usage)?;
    let duration = a
        .value("--for")
        .map(parse_duration)
        .transpose()
        .map_err(usage)?;
    let times = span
        .resolve(ctx.today(), duration, ctx.default_minutes)
        .map_err(usage)?;
    let mut args = json!({"title": name});
    times.put(&mut args);
    event_options(ctx, a, &mut args)?;
    let v = ctx.tool("create_event", args)?;
    if w.json {
        w.raw(&v)?;
    } else {
        let e = &v["created"];
        w.line(&format!(
            "Created “{}” · {} · {}",
            title(e),
            w.when(e, true),
            str_of(&e["calendar"])
        ))?;
    }
    Ok(0)
}

fn edit(ctx: &mut Ctx, a: &Args, w: &mut Out) -> Result<i32, Fail> {
    let e = resolve_event(ctx, &a.rest(0), "an event")?;
    let Some((cur_start, cur_end)) = bounds(&e) else {
        return Err(Fail::from("horin sent an event without times".to_owned()));
    };
    let cur_all_day = e["all_day"].as_bool().unwrap_or(false);
    let base = clock::local_date(cur_start);
    let mut args = json!({"id": e["id"]});
    if let Some(t) = a.value("--title") {
        args["title"] = json!(t);
    }
    let duration = a
        .value("--for")
        .map(parse_duration)
        .transpose()
        .map_err(usage)?;
    if let Some(start) = a.value("--start") {
        let mut span = parse_span(start, base).map_err(usage)?;
        if span.end.is_none()
            && let Some(end) = a.value("--end")
        {
            span.end = Some(parse_side(end, base).map_err(usage)?);
        }
        // Moved without a new end: it keeps its length (or the default one when it changes
        // between all-day and timed).
        let keep = (span.start.time.is_some() != cur_all_day).then_some(cur_end - cur_start);
        let length = duration.or(keep.map(|ms| ms / MINUTE));
        let times = span
            .resolve(base, length, ctx.default_minutes)
            .map_err(usage)?;
        times.put(&mut args);
    } else if let Some(end) = a.value("--end") {
        let side = parse_side(end, base).map_err(usage)?;
        let end = end_of(&side, cur_start, cur_all_day).map_err(usage)?;
        args["end"] = json!(end);
    } else if let Some(minutes) = duration {
        args["end"] = json!(if cur_all_day {
            clock::format_date(base + chrono::Days::new(days_of(minutes)))
        } else {
            clock::iso_local(cur_start + minutes * MINUTE)
        });
    }
    event_options(ctx, a, &mut args)?;
    if a.has("--future") {
        args["span"] = json!("future");
    }
    if args.as_object().is_some_and(|o| o.len() <= 1) {
        return Err(usage(
            "nothing to change: give e.g. --title, --start or --calendar",
        ));
    }
    let v = ctx.tool("update_event", args)?;
    if w.json {
        w.raw(&v)?;
    } else {
        let e = &v["updated"];
        w.line(&format!(
            "Updated “{}” · {} · {}",
            title(e),
            w.when(e, true),
            str_of(&e["calendar"])
        ))?;
    }
    Ok(0)
}

/// An `--end` of an event starting at `start`: a time on the start's day (or the next one
/// when it would end before it starts), a day (all-day: the last day) or both.
fn end_of(side: &Side, start: i64, all_day: bool) -> Result<String, String> {
    let start_day = clock::local_date(start);
    match (side.day, side.time) {
        (day, Some(t)) => {
            let mut e = at(day.unwrap_or(start_day), t)?;
            if day.is_none() && e <= start {
                e = at(start_day + chrono::Days::new(1), t)?;
            }
            Ok(clock::iso_local(e))
        }
        (Some(day), None) if all_day => {
            if day < start_day {
                return Err("the end is before the start".into());
            }
            Ok(clock::format_date(day + chrono::Days::new(1)))
        }
        (Some(_), None) => Err("give the end a time too, e.g. `fri 17:00`".into()),
        (None, None) => Err("missing end".into()),
    }
}

// ───────────────────────────── when ─────────────────────────────

/// One end of a `<when>`: a day, a time or both.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Side {
    pub day: Option<NaiveDate>,
    pub time: Option<NaiveTime>,
}

/// A parsed `<when>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct When {
    pub start: Side,
    pub end: Option<Side>,
}

/// Start and end as the tools take them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Times {
    pub start: String,
    pub end: String,
    pub all_day: bool,
}

impl Times {
    fn put(&self, args: &mut Value) {
        args["start"] = json!(self.start);
        args["end"] = json!(self.end);
        args["all_day"] = json!(self.all_day);
    }
}

fn days_of(minutes: i64) -> u64 {
    u64::try_from(((minutes + 24 * 60 - 1) / (24 * 60)).max(1)).unwrap_or(1)
}

/// Milliseconds of `time` on local `day` (the first such instant, for DST changes).
fn at(day: NaiveDate, time: NaiveTime) -> Result<i64, String> {
    Local
        .from_local_datetime(&day.and_time(time))
        .earliest()
        .map(|t| t.timestamp_millis())
        .ok_or_else(|| format!("{} {} doesn't exist here", day, time.format("%H:%M")))
}

impl When {
    /// Start and end: a missing day is `base` (the end's: the start's), a timed event without
    /// an end lasts `minutes` (else `default_minutes`), an all-day one `minutes` rounded up to
    /// days (else one day). A time-only end before the start is on the next day.
    pub fn resolve(
        &self,
        base: NaiveDate,
        minutes: Option<i64>,
        default_minutes: i64,
    ) -> Result<Times, String> {
        let first = self.start.day.unwrap_or(base);
        match self.start.time {
            None => {
                let end = match self.end {
                    Some(Side { time: Some(_), .. }) => {
                        return Err("an all-day event's end is a day, not a time".into());
                    }
                    Some(Side {
                        day: Some(last), ..
                    }) => {
                        if last < first {
                            return Err("the end is before the start".into());
                        }
                        last + chrono::Days::new(1)
                    }
                    _ => first + chrono::Days::new(minutes.map_or(1, days_of)),
                };
                Ok(Times {
                    start: clock::format_date(first),
                    end: clock::format_date(end),
                    all_day: true,
                })
            }
            Some(t) => {
                let s = at(first, t)?;
                let e = match self.end {
                    Some(Side {
                        day,
                        time: Some(et),
                    }) => {
                        let mut e = at(day.unwrap_or(first), et)?;
                        if day.is_none() && e <= s {
                            e = at(first + chrono::Days::new(1), et)?;
                        }
                        if e <= s {
                            return Err("the end is before the start".into());
                        }
                        e
                    }
                    Some(Side { day: Some(_), .. }) => {
                        return Err("give the end a time too, e.g. `fri 17:00`".into());
                    }
                    _ => s + minutes.unwrap_or(default_minutes).max(1) * MINUTE,
                };
                Ok(Times {
                    start: clock::iso_local(s),
                    end: clock::iso_local(e),
                    all_day: false,
                })
            }
        }
    }
}

/// Words of a `<when>`: `9:00-10:30` and `mon–wed` split into their parts.
fn words(s: &str, today: NaiveDate) -> Vec<String> {
    let mut out = vec![];
    for w in s.split_whitespace() {
        let w = w.replace(['–', '—'], "-");
        if w != "-"
            && parse_day(&w, today).is_err()
            && parse_datetime(&w, today).is_none()
            && let Some((a, b)) = w.split_once('-')
            && !a.is_empty()
            && !b.is_empty()
        {
            out.extend([a.to_owned(), "-".to_owned(), b.to_owned()]);
            continue;
        }
        out.push(w);
    }
    out
}

/// Parses a `<when>`: `[day] [time] [(- | to | until) [day] [time]]`; a second time without
/// a separator is the end (`fri 9:00 10:00`).
pub fn parse_span(s: &str, today: NaiveDate) -> Result<When, String> {
    let mut sides = [Side::default(), Side::default()];
    let mut i = 0;
    let mut has_end = false;
    for w in words(s, today) {
        let lower = w.to_lowercase();
        if matches!(lower.as_str(), "-" | "to" | "until" | "till") {
            if i == 1 || sides[0] == Side::default() {
                return Err(format!("can't read “{s}” as a day or a time"));
            }
            i = 1;
            has_end = true;
            continue;
        }
        if let Some((d, t)) = parse_datetime(&w, today) {
            if sides[i] != Side::default() {
                return Err(format!("can't read “{s}”: “{w}” comes too late"));
            }
            sides[i] = Side {
                day: Some(d),
                time: Some(t),
            };
        } else if let Ok(d) = parse_day(&w, today) {
            if sides[i].day.is_some() || sides[i].time.is_some() {
                return Err(format!("can't read “{s}”: put the day before the time"));
            }
            sides[i].day = Some(d);
        } else if let Some(t) = parse_time(&w) {
            if sides[i].time.is_some() {
                if i == 1 {
                    return Err(format!("can't read “{s}”: too many times"));
                }
                i = 1;
                has_end = true;
            }
            sides[i].time = Some(t);
        } else {
            return Err(format!("can't read “{w}” as a day or a time"));
        }
    }
    if sides[0] == Side::default() {
        return Err("missing day or time".into());
    }
    if has_end && sides[1] == Side::default() {
        return Err(format!("“{s}” has no end after the dash"));
    }
    Ok(When {
        start: sides[0],
        end: has_end.then_some(sides[1]),
    })
}

/// One end alone (`--end`): a day, a time or both.
fn parse_side(s: &str, base: NaiveDate) -> Result<Side, String> {
    let w = parse_span(s, base)?;
    if w.end.is_some() {
        return Err(format!("“{s}” is a range; give one day or time"));
    }
    Ok(w.start)
}

/// `today`, `tomorrow`, `yesterday`, a weekday (the next one, today included), `+N` or
/// `YYYY-MM-DD`.
pub fn parse_day(s: &str, today: NaiveDate) -> Result<NaiveDate, String> {
    let lower = s.trim().to_lowercase();
    let add = |n: u64| today + chrono::Days::new(n);
    match lower.as_str() {
        "today" | "tod" => return Ok(today),
        "tomorrow" | "tom" => return Ok(add(1)),
        "yesterday" => return Ok(today - chrono::Days::new(1)),
        _ => {}
    }
    if let Some(n) = lower.strip_prefix('+')
        && let Ok(n) = n.trim_end_matches('d').parse::<u64>()
    {
        return Ok(add(n));
    }
    if let Some(d) = clock::parse_date(&lower) {
        return Ok(d);
    }
    let weekdays = [
        "monday",
        "tuesday",
        "wednesday",
        "thursday",
        "friday",
        "saturday",
        "sunday",
    ];
    if lower.len() >= 3
        && let Some(i) = weekdays.iter().position(|d| d.starts_with(&lower))
    {
        let now = today.weekday().num_days_from_monday();
        let ahead = (u32::try_from(i).unwrap_or(0) + 7 - now) % 7;
        return Ok(add(u64::from(ahead)));
    }
    Err(format!(
        "can't read “{s}” as a day (today, tomorrow, fri, +3, 2026-12-24)"
    ))
}

/// `9`, `09:30`, `9am`, `9:30pm`, `noon`, `midnight`.
pub fn parse_time(s: &str) -> Option<NaiveTime> {
    let lower = s.trim().to_lowercase().replace('.', ":");
    match lower.as_str() {
        "noon" => return NaiveTime::from_hms_opt(12, 0, 0),
        "midnight" => return Some(NaiveTime::MIN),
        _ => {}
    }
    let (body, pm) = if let Some(b) = lower.strip_suffix("am") {
        (b.trim(), Some(false))
    } else if let Some(b) = lower.strip_suffix("pm") {
        (b.trim(), Some(true))
    } else {
        (lower.as_str(), None)
    };
    let (h, m) = match body.split_once(':') {
        Some((h, m)) if m.len() == 2 => (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?),
        None if !body.is_empty() && body.len() <= 2 => (body.parse::<u32>().ok()?, 0),
        _ => return None,
    };
    let h = match pm {
        Some(pm) => {
            if !(1..=12).contains(&h) {
                return None;
            }
            (h % 12) + if pm { 12 } else { 0 }
        }
        None => h,
    };
    NaiveTime::from_hms_opt(h, m, 0)
}

/// `2026-12-04T09:00` or a full ISO 8601 time with an offset (in local time).
fn parse_datetime(s: &str, today: NaiveDate) -> Option<(NaiveDate, NaiveTime)> {
    let (d, t) = s.split_once('T')?;
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        let local = dt.with_timezone(&Local);
        return Some((local.date_naive(), local.time()));
    }
    Some((parse_day(d, today).ok()?, parse_time(t)?))
}

/// Minutes in `90`, `45m`, `1h`, `1h30m`, `1h30`, `2d`.
pub fn parse_duration(s: &str) -> Result<i64, String> {
    let bad = || format!("can't read “{s}” as a duration (e.g. 30, 45m, 1h30m, 2d)");
    let lower = s.trim().to_lowercase();
    if let Ok(n) = lower.parse::<i64>() {
        return if n >= 0 { Ok(n) } else { Err(bad()) };
    }
    let mut total = 0;
    let mut num = String::new();
    let mut last_unit = ' ';
    for c in lower.chars() {
        if c.is_ascii_digit() {
            num.push(c);
            continue;
        }
        let n: i64 = num.parse().map_err(|_| bad())?;
        num.clear();
        total += match c {
            'd' => n * 24 * 60,
            'h' => n * 60,
            'm' => n,
            _ => return Err(bad()),
        };
        last_unit = c;
    }
    if !num.is_empty() {
        // `1h30`: the minutes after hours.
        if last_unit != 'h' {
            return Err(bad());
        }
        total += num.parse::<i64>().map_err(|_| bad())?;
    }
    if lower.is_empty() {
        return Err(bad());
    }
    Ok(total)
}

// ───────────────────────────── output ─────────────────────────────

fn str_of(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

fn title(e: &Value) -> String {
    let t = str_of(&e["title"]).trim();
    if t.is_empty() {
        "(No title)".into()
    } else {
        t.into()
    }
}

/// Start and end in ms (all-day: local midnights, the end exclusive).
fn bounds(e: &Value) -> Option<(i64, i64)> {
    Some((
        clock::parse_iso(e["start"].as_str()?)?,
        clock::parse_iso(e["end"].as_str()?)?,
    ))
}

fn hours_minutes(minutes: i64) -> String {
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m}m"),
        (h, 0) => format!("{h}h"),
        (h, m) => format!("{h}h {m}m"),
    }
}

/// `Today · Fri 4 Dec`, `Mon 7 Dec`, `Thu 1 Jan 2027`.
fn day_heading(date: NaiveDate, today: NaiveDate, dates: clock::DateStyle) -> String {
    let base = if date.year() == today.year() {
        dates.format_day(date, false, "%a %-d %b")
    } else {
        dates.format_day(date, true, "%a %-d %b %Y")
    };
    let rel = match (date - today).num_days() {
        0 => Some("Today"),
        1 => Some("Tomorrow"),
        -1 => Some("Yesterday"),
        _ => None,
    };
    match rel {
        Some(r) => format!("{r} · {base}"),
        None => base,
    }
}

#[allow(clippy::struct_field_names, clippy::struct_excessive_bools)]
struct Out<'a> {
    out: &'a mut dyn Write,
    json: bool,
    color: bool,
    h12: bool,
    dates: clock::DateStyle,
    ids: bool,
}

impl Out<'_> {
    fn raw(&mut self, v: &Value) -> Result<(), Fail> {
        let text = serde_json::to_string_pretty(v).map_err(|e| Fail::from(e.to_string()))?;
        writeln!(self.out, "{text}").map_err(io)
    }

    fn line(&mut self, s: &str) -> Result<(), Fail> {
        writeln!(self.out, "{s}").map_err(io)
    }

    fn styled(&mut self, code: &str, s: &str) -> Result<(), Fail> {
        if self.color {
            writeln!(self.out, "\x1b[{code}m{s}\x1b[0m").map_err(io)
        } else {
            self.line(s)
        }
    }

    fn heading(&mut self, s: &str) -> Result<(), Fail> {
        self.styled("1", s)
    }

    fn dim_line(&mut self, s: &str) -> Result<(), Fail> {
        self.styled("2", s)
    }

    fn dim(&self, s: &str) -> String {
        if self.color {
            format!("\x1b[2m{s}\x1b[0m")
        } else {
            s.to_owned()
        }
    }

    fn time(&self, ms: i64) -> String {
        let t = DateTime::from_timestamp_millis(ms)
            .unwrap_or_default()
            .with_timezone(&Local);
        if self.h12 {
            t.format("%-I:%M%P").to_string()
        } else {
            t.format("%H:%M").to_string()
        }
    }

    /// Width of a `start–end` column.
    fn range_width(&self) -> usize {
        if self.h12 { 15 } else { 11 }
    }

    /// `09:00–09:30`, `all day`, or the days of a multi-day all-day event.
    fn span(&self, e: &Value) -> String {
        let Some((s, en)) = bounds(e) else {
            return String::new();
        };
        if e["all_day"].as_bool().unwrap_or(false) {
            return "all day".into();
        }
        format!("{}–{}", self.time(s), self.time(en))
    }

    /// `Fri 4 Dec 09:00–09:30`, `Fri 4 Dec, all day`, `Fri 4 Dec – Sun 6 Dec`.
    fn when(&self, e: &Value, with_year: bool) -> String {
        let Some((s, en)) = bounds(e) else {
            return String::new();
        };
        let fmt = if with_year {
            "%a %-d %b %Y"
        } else {
            "%a %-d %b"
        };
        let on = |date: NaiveDate| self.dates.format_day(date, with_year, fmt);
        let day = |ms: i64| on(clock::local_date(ms));
        if e["all_day"].as_bool().unwrap_or(false) {
            let last = clock::local_date(en) - chrono::Days::new(1);
            if last <= clock::local_date(s) {
                return format!("{}, all day", day(s));
            }
            return format!("{} – {}", day(s), on(last));
        }
        if clock::local_date(s) == clock::local_date(en - 1) || en <= s {
            format!("{} {}–{}", day(s), self.time(s), self.time(en))
        } else {
            format!(
                "{} {} – {} {}",
                day(s),
                self.time(s),
                day(en),
                self.time(en)
            )
        }
    }

    fn marks(e: &Value) -> String {
        let mut m = vec![];
        if e["status"] == "cancelled" {
            m.push("cancelled");
        }
        if e["my_status"] == "declined" {
            m.push("declined");
        }
        if m.is_empty() {
            String::new()
        } else {
            format!(" ({})", m.join(", "))
        }
    }

    /// One event of a day in `agenda`: its times on that day (`…` where it runs over).
    fn agenda_line(&mut self, e: &Value, ds: i64, de: i64) -> Result<(), Fail> {
        let (s, en) = bounds(e).unwrap_or((ds, ds));
        let when = if e["all_day"].as_bool().unwrap_or(false) {
            "all day".to_owned()
        } else {
            let from = if s < ds {
                "…".to_owned()
            } else {
                self.time(s)
            };
            let to = if en > de {
                "…".to_owned()
            } else {
                self.time(en)
            };
            format!("{from}–{to}")
        };
        let mut text = format!(
            "  {when:<w$}  {}{}",
            title(e),
            Self::marks(e),
            w = self.range_width()
        );
        let mut rest = vec![str_of(&e["calendar"]).to_owned()];
        if let Some(l) = e["location"].as_str() {
            rest.push(l.to_owned());
        }
        if self.ids {
            rest.push(str_of(&e["id"]).to_owned());
        }
        text.push_str(&self.dim(&format!("  · {}", rest.join(" · "))));
        self.line(&text)
    }

    /// One event with its date (search results).
    fn list_line(&mut self, e: &Value) -> Result<(), Fail> {
        let mut text = format!("{}  {}{}", self.when(e, true), title(e), Self::marks(e));
        let mut rest = vec![str_of(&e["calendar"]).to_owned()];
        if self.ids {
            rest.push(str_of(&e["id"]).to_owned());
        }
        text.push_str(&self.dim(&format!("  · {}", rest.join(" · "))));
        self.line(&text)
    }

    fn show(&mut self, e: &Value) -> Result<(), Fail> {
        if self.json {
            return self.raw(e);
        }
        self.heading(&format!("{}{}", title(e), Self::marks(e)))?;
        let mut when = self.when(e, true);
        let tz = str_of(&e["time_zone"]);
        if !tz.is_empty() && !e["all_day"].as_bool().unwrap_or(false) {
            when = format!("{when} ({tz})");
        }
        self.line(&when)?;
        let mut rows: Vec<(&str, String)> = vec![("Calendar", str_of(&e["calendar"]).into())];
        let mut add = |k: &'static str, v: &Value| {
            if let Some(s) = v.as_str().filter(|s| !s.trim().is_empty()) {
                rows.push((k, s.trim().to_owned()));
            }
        };
        add("Location", &e["location"]);
        add("Join", &e["conference_link"]);
        add("URL", &e["url"]);
        add("Repeats", &e["repeat"]);
        add("My reply", &e["my_status"]);
        if e["availability"] == "free" {
            rows.push(("Show as", "free".into()));
        }
        if let Some(alerts) = e["alerts_minutes_before"].as_array()
            && !alerts.is_empty()
        {
            let list: Vec<String> = alerts
                .iter()
                .filter_map(Value::as_i64)
                .map(|m| match m {
                    0 => "at the start".to_owned(),
                    m if m < 0 => format!("{} after", hours_minutes(-m)),
                    m => format!("{} before", hours_minutes(m)),
                })
                .collect();
            rows.push(("Alerts", list.join(", ")));
        }
        if let Some(o) = e["organizer"].as_object() {
            rows.push(("Organizer", person(o)));
        }
        let guests: Vec<String> = e["attendees"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_object)
            .map(|a| {
                format!(
                    "{} — {}",
                    person(a),
                    a["status"].as_str().unwrap_or("unknown")
                )
            })
            .collect();
        if !e["writable"].as_bool().unwrap_or(true) {
            rows.push(("Read-only", "yes".into()));
        }
        rows.push(("ID", str_of(&e["id"]).into()));
        for (k, v) in rows {
            let label = self.dim(&format!("{k:<10}"));
            self.line(&format!("{label} {v}"))?;
        }
        if !guests.is_empty() {
            let label = self.dim(&format!("{:<10}", "Guests"));
            self.line(&format!("{label} {}", guests[0]))?;
            for g in &guests[1..] {
                self.line(&format!("{:<10} {g}", ""))?;
            }
        }
        let notes = str_of(&e["notes"]).trim();
        if !notes.is_empty() {
            self.line("")?;
            for l in notes.lines() {
                self.line(l)?;
            }
        }
        Ok(())
    }

    fn calendars(&mut self, v: &Value) -> Result<(), Fail> {
        if self.json {
            return self.raw(v);
        }
        for acc in v["accounts"].as_array().into_iter().flatten() {
            self.heading(str_of(&acc["account"]))?;
            for c in acc["calendars"].as_array().into_iter().flatten() {
                let mut notes = vec![];
                if !c["writable"].as_bool().unwrap_or(false) {
                    notes.push("read-only");
                }
                if c["visible"] == false {
                    notes.push("hidden");
                }
                let mut text = format!("  {}", str_of(&c["title"]));
                if !notes.is_empty() {
                    text.push_str(&self.dim(&format!("  ({})", notes.join(", "))));
                }
                if self.ids {
                    text.push_str(&self.dim(&format!("  {}", str_of(&c["id"]))));
                }
                self.line(&text)?;
            }
        }
        Ok(())
    }
}

fn person(p: &serde_json::Map<String, Value>) -> String {
    let name = p.get("name").and_then(Value::as_str).unwrap_or_default();
    let email = p.get("email").and_then(Value::as_str).unwrap_or_default();
    match (name.is_empty(), email.is_empty()) {
        (false, false) if name != email => format!("{name} <{email}>"),
        (false, _) => name.to_owned(),
        (true, _) => email.to_owned(),
    }
}

#[cfg(test)]
mod tests;
