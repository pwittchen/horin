use std::cell::RefCell;

use super::*;

fn d(s: &str) -> NaiveDate {
    clock::parse_date(s).unwrap()
}

fn t(h: u32, m: u32) -> NaiveTime {
    NaiveTime::from_hms_opt(h, m, 0).unwrap()
}

/// Friday 2026-12-04, 10:00 local.
fn now() -> i64 {
    at(d("2026-12-04"), t(10, 0)).unwrap()
}

#[test]
fn days_follow_the_date_format() {
    let today = d("2026-12-04");
    let dots = clock::DateStyle::from_config("DD.MM.YYYY");
    assert_eq!(day_heading(today, today, dots), "Today · Fri 04.12.");
    assert_eq!(day_heading(d("2027-01-01"), today, dots), "Fri 01.01.2027");
    assert_eq!(
        day_heading(d("2026-12-07"), today, clock::DateStyle::System),
        "Mon 7 Dec"
    );
}

fn strings(args: &[&str]) -> Vec<String> {
    args.iter().map(|s| (*s).to_owned()).collect()
}

/// Test times are written as `…+01:00`, meaning local time, so the tests pass in any zone.
fn local(s: &str) -> String {
    match s.strip_suffix("+01:00") {
        Some(naive) => clock::iso_local(clock::parse_iso(naive).unwrap()),
        None => s.to_owned(),
    }
}

fn ev(id: &str, title: &str, start: &str, end: &str) -> Value {
    let (start, end) = (local(start), local(end));
    json!({
        "id": id, "title": title, "calendar_id": "c1", "calendar": "Work",
        "all_day": !start.contains('T'), "start": start, "end": end,
        "availability": "busy", "writable": true,
    })
}

fn calendars() -> Value {
    json!({"accounts": [
        {"account": "iCloud", "calendars": [
            {"id": "c1", "title": "Work", "color": "#f00", "writable": true, "visible": true},
            {"id": "c2", "title": "Home", "color": "#0f0", "writable": true, "visible": false},
        ]},
        {"account": "Google", "calendars": [
            {"id": "c3", "title": "Work", "color": "#00f", "writable": true, "visible": true},
            {"id": "c4", "title": "Holidays", "color": "#000", "writable": false, "visible": true},
        ]},
    ]})
}

/// Runs the CLI against `answer` (tool, args → result); returns code, stdout, stderr and the
/// tool calls made.
fn run_with(
    args: &[&str],
    answer: impl Fn(&str, &Value) -> Result<Value, String>,
) -> (i32, String, String, Vec<(String, Value)>) {
    let calls = RefCell::new(vec![]);
    let mut call = |tool: &str, a: Value| {
        calls.borrow_mut().push((tool.to_owned(), a.clone()));
        answer(tool, &a)
    };
    let mut stdin = || Some("from stdin\n".to_owned());
    let mut ctx = Ctx {
        call: &mut call,
        stdin: &mut stdin,
        now: now(),
        h12: false,
        dates: clock::DateStyle::System,
        default_minutes: 30,
        color: false,
    };
    let (mut out, mut err) = (vec![], vec![]);
    let code = run(&strings(args), &mut ctx, &mut out, &mut err);
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
        calls.into_inner(),
    )
}

fn default_answer(tool: &str, a: &Value) -> Result<Value, String> {
    match tool {
        "list_calendars" => Ok(calendars()),
        "list_events" => Ok(json!({"events": [
            ev("e1@1", "Standup", "2026-12-04T09:00:00+01:00", "2026-12-04T09:15:00+01:00"),
            ev("e2@2", "Holiday", "2026-12-04", "2026-12-05"),
        ]})),
        "search_events" => Ok(json!({"events": [
            ev("e3@3", "Lunch with Ann", "2026-12-05T12:00:00+01:00", "2026-12-05T13:00:00+01:00"),
            ev("e4@4", "Lunch", "2026-12-08T12:00:00+01:00", "2026-12-08T13:00:00+01:00"),
            ev("e5@5", "Lunch", "2026-12-07T12:00:00+01:00", "2026-12-07T13:00:00+01:00"),
            ev("e6@6", "Lunch", "2026-12-01T12:00:00+01:00", "2026-12-01T13:00:00+01:00"),
        ]})),
        "get_event" => {
            let id = a["id"].as_str().unwrap_or_default();
            let start = match id {
                "e5@5" => "2026-12-07T12:00:00+01:00",
                _ => return Err("No event with that id.".into()),
            };
            Ok(ev(id, "Lunch", start, "2026-12-07T13:00:00+01:00"))
        }
        "create_event" => Ok(json!({"created": ev("n@1", a["title"].as_str().unwrap(),
            a["start"].as_str().unwrap(), a["end"].as_str().unwrap())})),
        "update_event" => Ok(json!({"updated": ev("e5@5", "Lunch",
            "2026-12-07T13:00:00+01:00", "2026-12-07T14:00:00+01:00")})),
        "delete_event" => Ok(json!({"deleted": a["id"]})),
        "next_event" => Ok(json!({"event": null})),
        _ => Ok(json!({})),
    }
}

fn run_default(args: &[&str]) -> (i32, String, String, Vec<(String, Value)>) {
    run_with(args, default_answer)
}

// ───────────────────────────── when ─────────────────────────────

#[test]
fn days() {
    let today = d("2026-12-04"); // a Friday
    assert_eq!(parse_day("today", today), Ok(today));
    assert_eq!(parse_day("Tomorrow", today), Ok(d("2026-12-05")));
    assert_eq!(parse_day("yesterday", today), Ok(d("2026-12-03")));
    assert_eq!(parse_day("fri", today), Ok(today));
    assert_eq!(parse_day("monday", today), Ok(d("2026-12-07")));
    assert_eq!(parse_day("thu", today), Ok(d("2026-12-10")));
    assert_eq!(parse_day("+3", today), Ok(d("2026-12-07")));
    assert_eq!(parse_day("+1d", today), Ok(d("2026-12-05")));
    assert_eq!(parse_day("2027-01-02", today), Ok(d("2027-01-02")));
    assert!(parse_day("mo", today).is_err());
    assert!(parse_day("soon", today).is_err());
}

#[test]
fn times() {
    assert_eq!(parse_time("9"), Some(t(9, 0)));
    assert_eq!(parse_time("09:30"), Some(t(9, 30)));
    assert_eq!(parse_time("9.30"), Some(t(9, 30)));
    assert_eq!(parse_time("9am"), Some(t(9, 0)));
    assert_eq!(parse_time("12am"), Some(t(0, 0)));
    assert_eq!(parse_time("12pm"), Some(t(12, 0)));
    assert_eq!(parse_time("2:15PM"), Some(t(14, 15)));
    assert_eq!(parse_time("noon"), Some(t(12, 0)));
    assert_eq!(parse_time("24"), None);
    assert_eq!(parse_time("13pm"), None);
    assert_eq!(parse_time("9:3"), None);
    assert_eq!(parse_time("930"), None);
}

#[test]
fn durations() {
    assert_eq!(parse_duration("90"), Ok(90));
    assert_eq!(parse_duration("45m"), Ok(45));
    assert_eq!(parse_duration("1h"), Ok(60));
    assert_eq!(parse_duration("1h30m"), Ok(90));
    assert_eq!(parse_duration("1h30"), Ok(90));
    assert_eq!(parse_duration("2d"), Ok(2 * 24 * 60));
    assert!(parse_duration("").is_err());
    assert!(parse_duration("soon").is_err());
    assert!(parse_duration("30x").is_err());
    assert!(parse_duration("-5").is_err());
}

#[test]
fn spans() {
    let today = d("2026-12-04");
    let side = |day: Option<&str>, time: Option<(u32, u32)>| Side {
        day: day.map(d),
        time: time.map(|(h, m)| t(h, m)),
    };
    assert_eq!(
        parse_span("tomorrow 9:30", today),
        Ok(When {
            start: side(Some("2026-12-05"), Some((9, 30))),
            end: None
        })
    );
    let range = When {
        start: side(Some("2026-12-07"), Some((14, 0))),
        end: Some(side(None, Some((15, 30)))),
    };
    assert_eq!(parse_span("mon 14:00-15:30", today), Ok(range));
    assert_eq!(parse_span("mon 14:00 - 15:30", today), Ok(range));
    assert_eq!(parse_span("mon 14:00–15:30", today), Ok(range));
    assert_eq!(parse_span("mon 2pm to 3:30pm", today), Ok(range));
    assert_eq!(parse_span("mon 14:00 15:30", today), Ok(range));
    assert_eq!(
        parse_span("mon - wed", today),
        Ok(When {
            start: side(Some("2026-12-07"), None),
            end: Some(side(Some("2026-12-09"), None)),
        })
    );
    assert_eq!(
        parse_span("2026-12-24", today),
        Ok(When {
            start: side(Some("2026-12-24"), None),
            end: None
        })
    );
    assert_eq!(
        parse_span("2026-12-24T18:00", today),
        Ok(When {
            start: side(Some("2026-12-24"), Some((18, 0))),
            end: None
        })
    );
    assert!(parse_span("", today).is_err());
    assert!(parse_span("9:00 tomorrow", today).is_err());
    assert!(parse_span("9:00 10:00 11:00", today).is_err());
    assert!(parse_span("9:00 -", today).is_err());
    assert!(parse_span("lunchtime", today).is_err());
}

#[test]
fn resolving() {
    let today = d("2026-12-04");
    let iso = |day: &str, h, m| clock::iso_local(at(d(day), t(h, m)).unwrap());
    let r = |s: &str, minutes| parse_span(s, today).unwrap().resolve(today, minutes, 30);
    // A time alone is today, with the default length.
    assert_eq!(
        r("9:00", None),
        Ok(Times {
            start: iso("2026-12-04", 9, 0),
            end: iso("2026-12-04", 9, 30),
            all_day: false
        })
    );
    assert_eq!(r("9:00", Some(90)).unwrap().end, iso("2026-12-04", 10, 30));
    // An end before the start is the next day.
    assert_eq!(
        r("fri 22:00-1:00", None).unwrap().end,
        iso("2026-12-05", 1, 0)
    );
    // A day alone is all-day; the last day of a range is included.
    assert_eq!(
        r("mon", None),
        Ok(Times {
            start: "2026-12-07".into(),
            end: "2026-12-08".into(),
            all_day: true
        })
    );
    assert_eq!(r("mon - wed", None).unwrap().end, "2026-12-10");
    assert_eq!(r("mon", Some(2 * 24 * 60)).unwrap().end, "2026-12-09");
    assert!(r("wed - mon", None).is_err());
    assert!(r("mon - 10:00", None).is_err());
    assert!(r("mon 9:00 - tue", None).is_err());
}

// ───────────────────────────── commands ─────────────────────────────

#[test]
fn help_and_usage_errors() {
    let (code, out, _, calls) = run_default(&[]);
    assert_eq!(code, 0);
    assert!(out.contains("Usage: horin"));
    assert!(calls.is_empty());
    let (code, out, ..) = run_default(&["version"]);
    assert_eq!(code, 0);
    assert!(out.starts_with("horin "));
    let (code, _, err, _) = run_default(&["frobnicate"]);
    assert_eq!(code, 2);
    assert!(err.contains("unknown command"));
    let (code, _, err, _) = run_default(&["today", "--bogus"]);
    assert_eq!(code, 2);
    assert!(err.contains("unknown option"));
    let (code, _, err, _) = run_default(&["add", "Lunch"]);
    assert_eq!(code, 2);
    assert!(err.contains("missing when"));
}

#[test]
fn today_lists_the_day() {
    let (code, out, _, calls) = run_default(&["today"]);
    assert_eq!(code, 0);
    assert_eq!(calls[0].0, "list_events");
    let bounds = clock::day_bounds(d("2026-12-04"), 1);
    assert_eq!(calls[0].1["start"], clock::iso_local(bounds[0]));
    assert_eq!(calls[0].1["end"], clock::iso_local(bounds[1]));
    assert!(out.starts_with("Today · Fri 4 Dec\n"), "{out}");
    assert!(out.contains("Standup"));
    assert!(out.contains("all day"));
    assert!(!out.contains("e1@1"));
    let (_, out, ..) = run_default(&["today", "--ids"]);
    assert!(out.contains("e1@1"));
}

#[test]
fn agenda_takes_days_and_calendars() {
    let (code, _, _, calls) = run_default(&["agenda", "mon", "--days", "3", "-c", "work"]);
    assert_eq!(code, 0);
    assert_eq!(calls[0].0, "list_calendars");
    let (tool, args) = &calls[1];
    assert_eq!(tool, "list_events");
    // Both calendars called Work.
    assert_eq!(args["calendar_ids"], json!(["c1", "c3"]));
    let bounds = clock::day_bounds(d("2026-12-07"), 3);
    assert_eq!(args["end"], clock::iso_local(bounds[3]));
    let (code, _, err, _) = run_default(&["agenda", "-c", "nope"]);
    assert_eq!(code, 1);
    assert!(err.contains("no calendar named"));
    let (code, ..) = run_default(&["agenda", "wed", "mon"]);
    assert_eq!(code, 2);
}

#[test]
fn json_passes_the_answer_through() {
    let (code, out, ..) = run_default(&["today", "--json"]);
    assert_eq!(code, 0);
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["events"][0]["id"], "e1@1");
}

#[test]
fn add_builds_the_event() {
    let (code, out, _, calls) = run_default(&[
        "add",
        "Deep work",
        "tomorrow",
        "9:00-11:00",
        "-c",
        "iCloud/Work",
        "--alert",
        "10",
        "--alert",
        "1h",
        "--notes",
        "-",
        "--free",
    ]);
    assert_eq!(code, 0, "{out}");
    let (tool, a) = calls.last().unwrap();
    assert_eq!(tool, "create_event");
    assert_eq!(a["title"], "Deep work");
    assert_eq!(
        a["start"],
        clock::iso_local(at(d("2026-12-05"), t(9, 0)).unwrap())
    );
    assert_eq!(
        a["end"],
        clock::iso_local(at(d("2026-12-05"), t(11, 0)).unwrap())
    );
    assert_eq!(a["all_day"], false);
    assert_eq!(a["calendar_id"], "c1");
    assert_eq!(a["alerts_minutes"], json!([10, 60]));
    assert_eq!(a["notes"], "from stdin");
    assert_eq!(a["availability"], "free");
    assert!(out.starts_with("Created “Deep work” · Sat 5 Dec 2026 09:00–11:00"));
}

#[test]
fn add_refuses_ambiguous_or_read_only_calendars() {
    let (code, _, err, calls) = run_default(&["add", "X", "mon", "-c", "Work"]);
    assert_eq!(code, 1);
    assert!(err.contains("iCloud/Work, Google/Work"), "{err}");
    assert!(calls.iter().all(|(t, _)| t != "create_event"));
    let (code, _, err, _) = run_default(&["add", "X", "mon", "-c", "holidays"]);
    assert_eq!(code, 1);
    assert!(err.contains("read-only"));
}

#[test]
fn events_by_title_are_the_next_one() {
    // "Lunch" matches e4 (8 Dec), e5 (7 Dec) and the past e6: the next is e5.
    let (code, out, _, calls) = run_default(&["show", "lunch"]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(calls.last().unwrap().1["id"], "e5@5");
    assert!(out.contains("Mon 7 Dec 2026 12:00–13:00"));
    assert!(out.contains("e5@5"));
    // An id is used as it is.
    let (_, _, _, calls) = run_default(&["delete", "e5@5", "--future"]);
    assert_eq!(calls[0].0, "get_event");
    assert_eq!(
        calls.last().unwrap(),
        &(
            "delete_event".to_owned(),
            json!({"id": "e5@5", "span": "future"})
        )
    );
    // No exact title: suggestions.
    let (code, _, err, _) = run_default(&["show", "lunch with"]);
    assert_eq!(code, 1);
    assert!(err.contains("Lunch with Ann"), "{err}");
}

#[test]
fn edit_keeps_the_length_when_moved() {
    let (code, _, _, calls) = run_default(&["edit", "Lunch", "--start", "13:00"]);
    assert_eq!(code, 0);
    let (tool, a) = calls.last().unwrap();
    assert_eq!(tool, "update_event");
    // On the event's own day, still an hour long.
    assert_eq!(
        a["start"],
        clock::iso_local(at(d("2026-12-07"), t(13, 0)).unwrap())
    );
    assert_eq!(
        a["end"],
        clock::iso_local(at(d("2026-12-07"), t(14, 0)).unwrap())
    );
    let (_, _, _, calls) = run_default(&["edit", "Lunch", "--for", "45m"]);
    assert_eq!(
        calls.last().unwrap().1["end"],
        clock::iso_local(at(d("2026-12-07"), t(12, 45)).unwrap())
    );
    let (code, _, err, _) = run_default(&["edit", "Lunch"]);
    assert_eq!(code, 2);
    assert!(err.contains("nothing to change"));
}

#[test]
fn free_starts_now_today() {
    let answer = |tool: &str, a: &Value| match tool {
        "find_free_time" => Ok(json!({"free": [
            {"start": a["start"], "end": clock::iso_local(at(d("2026-12-04"), t(12, 0)).unwrap()), "minutes": 120},
        ]})),
        _ => default_answer(tool, a),
    };
    let (code, out, _, calls) = run_with(&["free", "1h", "--hours", "any"], answer);
    assert_eq!(code, 0);
    let a = &calls[0].1;
    assert_eq!(a["start"], clock::iso_local(now()));
    assert_eq!(a["duration_minutes"], 60);
    assert_eq!(a["working_hours"], "any");
    assert_eq!(a["all_day_busy"], false);
    assert!(out.contains("10:00–12:00  2h"), "{out}");
    let (_, _, _, calls) = run_with(&["free", "1h", "--all-day"], answer);
    assert_eq!(calls[0].1["all_day_busy"], true);
}

#[test]
fn calendars_and_next() {
    let (_, out, ..) = run_default(&["calendars"]);
    assert!(out.contains("iCloud\n  Work\n  Home  (hidden)\n"), "{out}");
    assert!(out.contains("Holidays  (read-only)"));
    let (code, out, ..) = run_default(&["next"]);
    assert_eq!(code, 0);
    assert!(out.contains("Nothing coming up"));
}

#[test]
fn app_errors_exit_with_1() {
    let (code, _, err, _) = run_with(&["today"], |_, _| Err("horin is busy".into()));
    assert_eq!(code, 1);
    assert_eq!(err, "horin: horin is busy\n");
}

#[test]
fn cli_or_app() {
    assert!(wanted(&strings(&["today"])));
    assert!(!wanted(&strings(&["-psn_0_12345"])));
    assert!(!wanted(&strings(&["-NSDocumentRevisionsDebugMode", "YES"])));
}

#[test]
fn calendar_names() {
    let all = flatten_calendars(&calendars());
    let ids = |name: &str| {
        match_calendars(&all, name)
            .into_iter()
            .map(|c| c.id.as_str())
            .collect::<Vec<_>>()
    };
    assert_eq!(ids("c2"), vec!["c2"]);
    assert_eq!(ids("home"), vec!["c2"]);
    assert_eq!(ids("work"), vec!["c1", "c3"]);
    assert_eq!(ids("google/work"), vec!["c3"]);
    assert!(ids("nope").is_empty());
}
