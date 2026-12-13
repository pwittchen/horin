# The `horin` command

horin comes with a command line tool. With it you can read your agenda, search events, find
free time and create, change or delete events, from a terminal or a script.

```sh
horin today
horin add "Deep work" tomorrow 9:00-11:00 --calendar Work
horin free 1h --days 3
horin next
```

## Installing

The command is the app itself (`horin.app/Contents/MacOS/horin`), so it always matches the app
version.

- **Homebrew:** `brew install --cask pwittchen/tap/horin` links `horin` for you.
- **DMG:** open horin and choose **horin → Install Command Line Tool…** (also in the command
  palette, `⌘K`). It links `/usr/local/bin/horin` to the app. macOS asks for your password when
  that folder isn't writable.

Check it with `horin version`.

## How it works

macOS gives Calendar access to apps, not to terminals, so the command asks the horin app to do
the work: it talks to it over a local socket (`~/.horin/app.sock`, readable only by you). When
horin isn't running, the command starts it in the background, without its window, and waits for
it. horin needs Calendar access first: open it once and allow it.

Changes go through the same code as the app's own. They show up in the open window right away,
and `⌘Z` in horin undoes them.

Reading commands show the calendars visible in horin's sidebar, unless you choose calendars with
`--calendar`. The MCP settings (Settings → MCP) don't apply: the command is you, not an agent.

## Naming things

**Days**: `today`, `tomorrow`, `yesterday`, a weekday (`fri`, `monday`: the next one, today
included), `+N` (N days from today) or `YYYY-MM-DD`.

**Times**: `9`, `09:30`, `9am`, `2:15pm`, `noon`, `midnight`. With `time_format = "12h"` in
`config.toml`, times are printed as `9:00am`. Days are printed in its `date_format`
(`Fri 04.12.` with `"DD.MM.YYYY"`); typed days stay as listed above.

**When** (for `add`, `--start`): a day, a time or both, optionally a range.

| You write | Means |
|-----------|-------|
| `tomorrow 9:30` | tomorrow at 9:30, for the default length (`[events] default_duration`) |
| `fri 14:00-15:30`, `fri 2pm to 3:30pm`, `fri 14:00 15:30` | Friday, 14:00 to 15:30 |
| `22:00-1:00` | today 22:00 to 01:00 the next day |
| `2026-12-24` | an all-day event |
| `mon - wed` | an all-day event, Monday to Wednesday (included) |
| `+3 9:00 --for 45m` | in three days at 9:00, for 45 minutes |

**Durations**: minutes (`90`), or `45m`, `1h`, `1h30m`, `2d`.

**Calendars** (`-c`, `--calendar`): a calendar's name, `Account/Name` when two accounts have a
calendar with the same name, or its id (`horin calendars --ids`).

**Events** (`<event>`): an event id (shown with `--ids`), or a title: the next event with exactly
that title (one in progress counts). When nothing matches exactly, horin lists the closest ones.

## Commands

### Agenda

| Command | Does |
|---------|------|
| `horin today` | today's events |
| `horin tomorrow` | tomorrow's events |
| `horin week` | today and the next 6 days |
| `horin agenda [day] [last day]` | events day by day; 7 days from today by default. `--days N` |
| `horin next` | the event the menu bar shows, with the time until it starts or ends |
| `horin search <text>` | events whose title, location or notes contain every word (a year back to a year ahead). `--from DAY`, `--to DAY` |
| `horin show <event>` | everything about an event: times, calendar, location, link, repeat, alerts, guests, notes |
| `horin free <duration>` | free slots of at least that long in the next 7 days, from now. `--from DAY`, `--days N`, `--hours 08:00-17:00` (default `09:00-18:00`; `any` for the whole day), `--weekends` |
| `horin calendars` | accounts and their calendars, read-only and hidden ones marked |

### Events

| Command | Does |
|---------|------|
| `horin add <title> <when>` | creates an event. `--for DURATION` and the event options below |
| `horin edit <event>` | changes an event: `--title`, `--start WHEN`, `--end WHEN`, `--for DURATION` and the event options; `--future` for this and the following events of a series |
| `horin delete <event>` | deletes an event; `--future`: this one and the following ones of a series |

An event moved with `--start` keeps its length unless you give `--end` or `--for`. A time-only
`--start` or `--end` stays on the event's day.

Event options:

| Option | Does |
|--------|------|
| `-c`, `--calendar <calendar>` | the event's calendar; new events go to your default calendar |
| `--location <text>` | location |
| `--notes <text>` | notes; `--notes -` reads them from stdin |
| `--url <url>` | URL |
| `--alert <minutes>` | an alert this long before the start (`10`, `1h`); repeat it for more; `--alert none` removes them. New events get `[events] default_alert` |
| `--repeat <rule>` | `never`, `daily`, `weekdays`, `weekly`, `biweekly` (every two weeks), `monthly` or `yearly` |
| `--until <day>` | the last day of the series (with `--repeat`) |
| `--free`, `--busy` | show as free or busy |

Attendees can't be added (EventKit can't).

### App

| Command | Does |
|---------|------|
| `horin open` | brings horin to the front (starts it if needed) |
| `horin open <day>` | opens horin on a day |
| `horin open <event>` | opens horin on an event |
| `horin mcp` | stdio bridge to horin's MCP server, for MCP clients that only speak stdio |
| `horin help` | usage |
| `horin version` | version |

## Options

| Option | Does |
|--------|------|
| `-c`, `--calendar <calendar>` | only these calendars (repeatable) |
| `--ids` | show event and calendar ids |
| `--json` | machine-readable output: the same JSON the MCP tools return |
| `-h`, `--help` | usage |

Options can go anywhere after the command. Use `--` before text that starts with `-`.
Output is plain text when it isn't a terminal, and when `NO_COLOR` is set.

## Exit codes

| Code | Meaning |
|------|---------|
| `0` | done |
| `1` | something failed (the message is on stderr) |
| `2` | wrong usage: an unknown command or option, a missing argument, a day or time horin can't read |

## Examples

Today's agenda when a terminal opens (e.g. in `~/.zshrc`):

```sh
horin today 2>/dev/null
```

The next meeting in a status bar (tmux, SketchyBar):

```sh
horin next --json | jq -r 'if .event then "\(.event.title) · \(.relative)" else "" end'
```

Block focus time every weekday morning for a month:

```sh
horin add "Focus" mon 9:00-11:00 --repeat weekdays --until +30 --busy
```

Find an hour for a call this week, within extended hours:

```sh
horin free 1h --hours 08:00-20:00
```

Move the next standup to 9:30, same day, same length:

```sh
horin edit Standup --start 9:30
```

Meeting notes from a file:

```sh
horin add "Planning" fri 14:00-15:00 --notes - < agenda.md
```

Every event of next week as CSV:

```sh
horin agenda mon --days 7 --json | jq -r '.events[] | [.start, .end, .title, .calendar] | @csv'
```
