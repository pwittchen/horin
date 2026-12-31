# horin — Specification

> Time, on your terms — a minimalistic, fast, native calendar for macOS, built with Rust and Tauri.

## 1. Vision

horin is a quiet, fast calendar. It reads and writes the calendars that are already set up on the
Mac. Google, iCloud, Exchange and CalDAV accounts are added once in **System Settings → Internet
Accounts**, and horin sees them through Apple's **EventKit**. horin has no sign-in screen, no
OAuth, no API keys and no server of its own. macOS syncs the accounts, and horin shows them.

It works like Notion Calendar. You get a clean week grid, a sidebar of calendars you can show or
hide, keyboard-first navigation, and events you create by dragging on the grid. There is also a
small menu bar item that shows your next event and how long until it starts.

Design language: same family as **kayet**, **nox** and **zora**, i.e. macOS-native + Linear. That
means generous whitespace, a soft neutral palette, 1px hairlines, crisp system typography, quick
and restrained motion, and nothing on screen that doesn't need to be there. Light and dark
themes get equal care.

horin should look and feel like a sibling of those apps. That covers the same style, UI
components and interaction patterns: window chrome, sidebar, command palette, settings sheet,
dialogs, toasts, typography, spacing, colors and motion. The three projects live next to this
repo (`../kayet`, `../nox`, `../zora`). Use them as the reference implementation: reuse their
patterns, CSS tokens and components where possible instead of inventing new ones. Where this
spec is silent on a UI detail, do what those apps do.

## 2. Goals & Non-Goals

### Goals
- **Zero-login:** every calendar comes from EventKit (macOS Internet Accounts). Google accounts
  work without horin ever talking to Google.
- Browse events in Day, Week (default), Month and Year views, plus a mini month in the sidebar.
- Show / hide individual calendars, grouped by account, and keep that choice between launches.
- Create events quickly. Drag on the grid or press `C`. Fill in title, time, calendar, location,
  notes, URL, alerts and simple repeat; event alerts as macOS notifications.
- Edit, move, resize and delete events in writable calendars. Without this, a mistake made while
  creating an event couldn't be fixed.
- **Menu bar item** with the upcoming event, in four configurable styles (see 7): event +
  countdown, countdown only, icon only (details on click), or no item at all.
- Light and dark themes that follow the system by default. The kayet theme files are reused.
- Optional local **MCP server**, switched on/off in Settings, so AI agents (Claude Code, …) can
  read calendars, find free time and create events (see 11).
- Instant startup, smooth scrolling, low idle CPU (see 14).

### Non-Goals (v1)
- Signing in to Google / Microsoft / anything else, or calling any calendar web API.
- **Adding or editing invitees, and creating video-conference links (Meet / Zoom).** EventKit
  treats attendees as read-only and can't create Google Meet links. Existing attendees and
  conference links are *shown*.
- Replying to invitations (accept / decline). EventKit can't do this for CalDAV accounts. An
  event with a pending invitation offers `Open in Calendar` (context menu) to reply there.
- Reminders / tasks (`EKReminder`).
- Creating, renaming or deleting calendars or accounts. That is done in Calendar.app or System
  Settings.
- Scheduling links, availability sharing, team calendars.
- Built-in AI, natural-language event parsing (post-v1, see 17). horin runs no model and holds no
  API keys. The MCP server (11) lets external agents in, but horin isn't one itself.
- Multiple main windows.
- Platforms other than macOS (EventKit is Apple-only).

## 3. Tech Stack

| Layer              | Choice                                                                                   |
|--------------------|------------------------------------------------------------------------------------------|
| Language (core)    | Rust (edition 2024)                                                                      |
| App shell          | Tauri 2.x                                                                                |
| Calendar data      | EventKit via `objc2` + `objc2-event-kit` / `objc2-foundation` (no Swift helper)          |
| Frontend           | TypeScript, vanilla (no framework, like kayet), built with Vite                          |
| Date / time        | Rust: `chrono` + `chrono-tz`; frontend: small hand-written helpers in `ui/time.ts` on top of `Intl` (no moment / date-fns) |
| Menu bar           | Tauri `tray-icon` (`TrayIconBuilder`, template image + `set_title`)                       |
| MCP server         | `hyper` 1.x + `tokio` on 127.0.0.1, MCP Streamable HTTP (JSON-RPC via `serde_json`), token in Keychain (`security-framework`) |
| Config             | `serde` + TOML at `~/.horin/config.toml`                                                 |
| Paths              | `dirs`                                                                                   |
| Build / CI         | `cargo`, `tauri-cli`, GitHub Actions (signing + notarization on tag, as in kayet)        |

Targets: **Apple Silicon (`aarch64-apple-darwin`)** and **Intel (`x86_64-apple-darwin`)**, one
`.dmg` per architecture (`horin-macos-aarch64.dmg`, `horin-macos-x86_64.dmg`). Minimum macOS:
**14 Sonoma**, which has the full-access calendar permission API.

Keep dependencies minimal. The binary should be small and startup instant.

## 4. Core Concepts

### 4.1 Calendar access (EventKit)
- On first launch horin calls `EKEventStore.requestFullAccessToEventsWithCompletion`. The
  `Info.plist` contains `NSCalendarsFullAccessUsageDescription` ("horin shows and creates events
  in the calendars set up on this Mac."). The hardened runtime entitlement
  `com.apple.security.personal-information.calendars` is set.
- **Onboarding** (shown only while access isn't granted) is a single, centred screen with the
  logo, one sentence, and an `Allow Calendar Access` button.
  - When access is **denied / restricted**, the screen says how to fix it and has
    `Open Privacy Settings`
    (`x-apple.systempreferences:com.apple.preference.security?Privacy_Calendars`). horin
    re-checks the status every time the window is focused.
  - When access is **granted but no accounts exist**, it says: "Add a Google account in System
    Settings → Internet Accounts and turn on Calendars." It has `Open Internet Accounts`. Local
    "On My Mac" calendars still count as accounts.
- horin uses **one shared `EKEventStore`**, owned by the Rust core. The frontend never touches
  EventKit.
- **Live updates:** horin observes `EKEventStoreChangedNotification`. On a change it invalidates
  the cached ranges and emits `calendar://changed` to the frontend, which re-fetches only the
  visible range. Notifications are debounced to 250 ms. A change made by horin itself also causes
  a notification, and it's handled the same way.
- **Refresh:** `⌘R` / `View → Refresh` calls `refreshSourcesIfNecessary` so macOS pulls from the
  server now. Apart from that, horin relies on the system's own sync schedule.

### 4.2 Account (source)
- An `EKSource` is an account, e.g. `name@gmail.com` (CalDAV), `iCloud`, `On My Mac`,
  `Subscribed Calendars`, `Other`.
- The sidebar groups calendars under their account. Accounts are sorted: CalDAV / Exchange
  accounts alphabetically by title, then iCloud, On My Mac, Subscribed, Birthdays.

### 4.3 Calendar
- An `EKCalendar` has a title, a color (`CGColor`, converted to hex), a type and
  `allowsContentModifications`.
- **Visibility** is horin's own setting. It is stored in config by `calendarIdentifier`, so
  hiding a calendar in horin doesn't affect Calendar.app or other devices. New calendars are
  visible by default.
- A calendar that is **read-only** (subscribed, holidays, birthdays, shared read-only) is never
  offered when creating an event, and its events can't be dragged.
- **Default calendar for new events:** set in config. If it's unset or not writable, horin uses
  `defaultCalendarForNewEvents`.

### 4.4 Event
Fields horin reads from `EKEvent`:

| Field              | Source                                         | Notes                                     |
|--------------------|------------------------------------------------|-------------------------------------------|
| id                 | `calendarItemIdentifier` + occurrence start    | identifies one occurrence of a series      |
| external id        | `calendarItemExternalIdentifier`               | stable across devices (for deep links)    |
| title              | `title`                                        | "(No title)" in muted text when empty     |
| start / end        | `startDate` / `endDate`, `timeZone`            | floating events shown in local time        |
| all-day            | `isAllDay`                                     |                                           |
| calendar           | `calendar`                                     | color and visibility                      |
| location           | `location`, `structuredLocation`               |                                           |
| notes              | `notes`                                        | plain text; links detected                 |
| url                | `URL`                                          |                                           |
| availability       | `availability`                                 | busy / free / tentative                    |
| status             | `status`                                       | cancelled events struck through            |
| organizer          | `organizer`                                    | read-only                                  |
| attendees          | `attendees` (`EKParticipant`)                  | read-only: name, email, status, role       |
| my status          | the `EKParticipant` where `isCurrentUser`      | declined events dimmed (see 6.4)           |
| recurrence         | `hasRecurrenceRules`, `recurrenceRules`        |                                           |
| alarms             | `alarms`                                       |                                           |
| conference link    | detected (see 4.5)                             |                                           |

### 4.5 Conference links
horin looks for the first meeting URL in this order: `URL`, `location`, `notes`. It recognizes
Google Meet (`meet.google.com/…`), Zoom (`*.zoom.us/j/…`, `zoommtg://`), Microsoft Teams
(`teams.microsoft.com/l/meetup-join/…`, `teams.microsoft.com/meet/…`, `teams.live.com/meet/…`),
Webex and Slack huddles. Links wrapped by Outlook Safe Links
(`*.safelinks.protection.outlook.com/?url=…`) are recognized by the URL inside them, and open
still wrapped. When one is found, a `Join` button appears on the event (details panel, popover,
menu bar popover) and opens the URL with `open`. Zoom links are rewritten to
`zoommtg://` when the Zoom app is installed, unless they are wrapped.

### 4.6 Time zones
- Everything is shown in the **system time zone**. horin follows changes live
  (`NSSystemTimeZoneDidChangeNotification`).
- Optionally a **secondary time zone** gets its own narrow time column next to the primary one,
  as in Notion Calendar (`[view] secondary_timezone = "America/New_York"`, off by default).
- Events created in horin use the system time zone. All-day events are floating.

## 5. Window & Layout

```
┌───────────────┬──────────────────────────────────────────────────────┬───────────────┐
│ ● ● ●  ▯  ⌕ ✎ │                          Week ▾  Today  ‹  ›         │ ⌕ Search  ⌘K ▯│ ← pane tops
│               │ December 2026                                        │               │
│  Dec 2026 ‹ › │       Mon 30   Tue 1   Wed 2   Thu 3   Fri 4  Sat 5  │ Design review │
│ M T W T F S S │ all-day [ Offsite ─────────────── ]                  │ 14:00 – 15:00 │
│ …mini month…  ├──────────────────────────────────────────────────────┤ ○ Work        │
│               │ 09 │       │ ▌Standup│       │       │       │       │ [ Join Meet ] │
│ name@gmail    │ 10 │       │         │ ▌1:1  │       │       │       │ 📍 Room 3     │
│  ■ Work       │ 11 │───────┼─────────┼───────┼── now ●─────────────  │ 👥 4 guests   │
│  ■ Personal   │ 12 │       │         │       │       │       │       │ notes…        │
│  □ Holidays   │ 13 │       │         │       │       │       │       │               │
│ ⚙ Settings  ◐ │ 14 │       │         │ ▌Design review│       │       │               │
└───────────────┴──────────────────────────────────────────────────────┴───────────────┘
   sidebar (⌘\)                     calendar grid                       right pane (⌘⌥\)
```

The layout follows Notion Calendar. Three regions, left to right:
1. **Sidebar** (shown by default, toggle `⌘\`): mini month, then calendars grouped by account,
   then the time zones the user added, then `Settings` and the appearance switch at the bottom.
   While a check found a newer version (not skipped), an `Update` button shows there too; it
   offers the update again. Once one is installed, it reads `Restart`.
2. **Calendar grid** (always present).
3. **Right pane** (shown by default, toggle `⌘⌥\`, `[ui] details_visible`): the selected
   event's details. With no event selected it shows the upcoming events (unless `[ui] show_upcoming = false`)
   and useful shortcuts (unless `[ui] show_shortcuts = false`). The upcoming events sit under headings (unless `[ui] group_upcoming = false`):
   Today, Tomorrow, This weekend (the coming Saturday and Sunday), Later this week, Next week,
   Later this month, Later; under Today and Tomorrow a row shows only the time.
   `Esc` deselects. Its width is resizable by dragging its edge (`[ui] details_width`).

Two parts can change sides (Settings → Appearance): `[ui] upcoming_side = "left"` puts the
upcoming events in the sidebar under the mini month, and `[ui] calendars_side = "right"` puts
the calendar list at the top of the right pane.

### 5.1 Window chrome
- Tauri window with `titleBarStyle: "Overlay"`, `hiddenTitle: true`, `transparent: true` (as in
  kayet). Native traffic lights sit at the top-left of the sidebar.
- The sidebar uses native vibrancy (`NSVisualEffectView`, sidebar material). With Reduce
  Transparency on it is a solid `--bg-sidebar`.
- `[ui] transparency` (Settings → Appearance, off by default) makes the window see-through: the
  sidebar and the right pane paint 45% of `--bg-sidebar` over the material (as in zora), the grid only a little, so
  events stay readable. With Reduce Transparency on, macOS makes the material behind it solid.
- Each region has a 44px, draggable top row (`data-tauri-drag-region`), with no borders:
  - **Sidebar:** after the traffic lights, its toggle; on the right, search / command menu
    (`⌘K`) and New Event (`C`).
  - **Grid:** a toolbar on the right: a segmented view switch (`Day · Week · Month · Year`), `Today`, `‹`, `›`.
    Under it, the current period as a 20px title ("December 2026"; in Week view a week that
    spans two months shows "Nov – Dec 2026").
  - **Right pane:** a search field (opens the command menu) and the pane's toggle.
  - A hidden pane's toggle moves into the grid's toolbar (left end for the sidebar, right end
    for the right pane).
- Icons: 16px, 1.5px stroke, `--text-muted`, `--text` on hover.
- The window size, position, sidebar width and last view are restored at launch.
- Closing the window (`⌘W`) hides it. horin keeps running when the menu bar item is enabled
  (see 7). `⌘Q` quits.
- Dock icon: shown by default. `[app] show_in_dock = false` makes horin a menu-bar-only app
  (`ActivationPolicy::Accessory`). The window then opens from the menu bar or the global
  shortcut.

### 5.2 Sidebar
- **Mini month** at the top: 6×7 grid, today in a filled `--accent` rounded square, the shown
  day or week shaded subtly (not in Month view), days with events marked with a 3px dot (`--text-muted`). Clicking a day moves
  the main view there. `‹ ›` change the month.
- **Calendars** below, grouped by account. Each account heading is small and muted,
  and can be collapsed. Each row has a 14px rounded square in the calendar's color: filled when
  visible, outlined when hidden. Then the title. Clicking toggles visibility.
  - `⌥`-click shows *only* that calendar. `⌥`-click again restores the previous set.
  - Right-click (native context menu): `Show Only This`, `Show All`, `Hide All in Account`,
    `Set as Default for New Events` (writable only), `Copy Calendar ID`.
  - A read-only calendar shows a small lock glyph on hover.
- **Weather** under the calendars, above the time zones: off by default, turned on in
  Settings → Appearance (`[ui] show_weather`), or with `Toggle Weather` in the command palette. One row:
  a condition icon (sun or moon when clear), the place (from Apple's reverse geocoding), the
  condition with today's high and low ("Cloudy · H 9° L 3°") and the temperature now, in
  `[ui] weather_unit` (`system` follows the macOS temperature setting). The Mac's location comes
  from CoreLocation (asked for once, when the weather is turned on), rounded to 0.01° (about
  1 km) and sent to Open-Meteo (free, no API key) through the system `curl`. Refreshed every
  30 minutes (5 after a failure); a failed refresh keeps the last conditions for up to two hours.
  With Location access off it says so and offers `Open Settings` (Privacy → Location
  Services). Right-click: `Refresh Weather`, `Hide Weather`. Hovering shows when it was
  updated and credits Open-Meteo.
  Settings → Appearance has a `Location access` row: its state (Allowed / Not asked yet / Off for
  horin / Location Services are off) and a button that shows the macOS prompt when it was never
  asked, or opens Privacy → Location Services otherwise. The row watches for the answer and
  fetches the weather once access is granted.
- **Time zones** under the weather (`[ui] time_zones`): world clocks the user adds by hand.
  The heading's `+` (or `Add Time Zone…` in the command palette) opens a search field; typing
  matches IANA zones by city, region or name ("tokyo", "buenos", "europe/lis"), plus well-known
  cities that share another city's zone ("San Francisco" → `America/Los_Angeles`, saved as
  `"San Francisco=America/Los_Angeles"` and shown by that name), `↑ ↓` pick, `↵`
  adds, `Esc` cancels. Each row shows the city, a sun or moon (day is 06:00–17:59 there),
  its difference from local time ("+8h", "−5h 30m", "Same time") with "Tomorrow"/"Yesterday" when its date differs, and its current
  time in the user's time format, updated each minute. Rows are sorted on their own: clocks at
  local time ("Same time") on top, then the rest from earliest to latest (most behind to most
  ahead), ties by city name. Hovering a row shows `×` to remove it;
  right-click offers `Remove`. With no clocks, only the heading shows,
  and its `+` appears on hover.
- Sidebar width: 200–320px, drag the hairline to resize. Default 232px.

### 5.3 Command palette (`⌘K`)
Floating panel in the kayet style: centred near the top, fuzzy-filtered list. It contains:
- **Actions:** New Event, Open in Calendar (while an event is selected; see 8.4), Go to Today, Go to Date… (accepts `dec 24`, `2026-12-24`, `+3d`,
  `next mon`), Day / Week / Month / Year view, Toggle Sidebar, Refresh, Switch Theme…, Switch
  Appearance…, Settings…, Menu Bar Style…, Toggle Weather, Show / Hide calendar `<name>`,
  Show Group: `<name>`, Save Visible Calendars as Group….
- **Calendar groups** (`[[calendars.groups]]`): named sets of calendars, across accounts; a
  calendar can be in several. `Show Group: <name>` shows exactly the group's calendars, and
  choosing the same group again restores the previous set, like `⌥`-click in the sidebar. The
  group whose calendars are exactly the visible ones is marked `current`. Calendars that no
  longer exist or are turned off in Settings → Accounts are skipped; with none left, a toast says
  so and nothing changes. `Save Visible Calendars as Group…` asks for a name; an existing
  group's name replaces its calendars. Groups are renamed and deleted in `config.toml`.
- **Event search:** typing at least 2 characters also searches event titles, locations and
  notes from 1 year back to 1 year ahead, in visible calendars. Results show date, time and a
  calendar color dot. `Enter` jumps to the event and selects it. Search runs in Rust on a
  background thread and the frontend shows only the latest query.

### 5.4 Dialogs & notices
- No native alerts. Confirmations (delete a recurring event, discard changes) use an in-window
  sheet in the kayet style: 12px radius, dimmed backdrop, primary action on the right, `Esc`
  cancels.
- Errors (e.g. save failed because the calendar became read-only) are shown in a small,
  non-blocking toast at the bottom centre that disappears after 4 s.

## 6. Calendar Views

### 6.1 Common
- Navigation: `‹` / `›` or `J` / `K` (also `←` / `→` when nothing is focused) move by one
  period; `T` goes to today; `D`, `W`, `M`, `Y` switch view. Two-finger horizontal swipe on the grid
  moves by one period. The old period slides out as the new one slides in beside it (320 ms; in
  Week view moved by days, the columns travel that many columns in 240 ms); the hour gutter and
  the weekday names stay in place. No slide under Reduce Motion.
- First day of week, 12/24h clock and week numbers follow the system locale. Each can be
  overridden in config.
- Weekends are shaded slightly (`--bg-weekend`). `[view] show_weekends = false` hides them in
  Week view (5-day week).
- Only events from **visible** calendars are rendered.
- Fetching: the Rust core fetches the visible range plus one period before and after, so moving
  to the next period is instant. EventKit predicates are capped at 4 years, which is far more
  than horin ever asks for.

### 6.2 Week view (default) and Day view
- Time grid from 00:00 to 24:00. The hour height is configurable (default 48px; `⌘⌥+` /
  `⌘⌥-` change it between 32 and 96px). On open the grid scrolls so that the current time sits roughly a
  third of the way down. Going to a date in another week scrolls to `[view] day_start_hour`
  (default 8); moving with the arrows or a swipe keeps the scroll offset. In a window taller
  than the whole day at that height, the hours grow so that the grid fills it.
- **All-day lane** above the grid: multi-day bars span days, up to 3 rows, then "+N more"
  expands the lane. `[view] expand_all_day = true` shows every row from the start. Bars are
  placed by first day, longer ones first; those that start together and last as long are in
  alphabetical order, or oldest first with `[view] all_day_sort = "created"`.
- A timed event dragged up onto the all-day lane becomes an all-day event of the day it is
  dropped on (a bar in the lane shows where); its alert becomes the all-day default. An all-day
  bar follows the pointer from day to day, above the other bars.
- **Which days:** Week view shows the calendar week, or with `[view] week_layout = "centered"`
  the chosen day (today at first and after `T`) with three days on either side. `‹` / `›`,
  `J` / `K`, the arrow keys and a swipe move it by a week, or by a single day with
  `[view] week_step = "day"`; with Shift the keys do the other of the two. Moved by days, the
  calendar week starts on whatever day comes first until `T` or going to a date.
- With scroll bars always shown (macOS setting), the header and the all-day lane leave the
  same room as the grid's scroll bar, so the day columns line up; scroll bars are drawn slim.
- **Now line:** 1px `--accent` line with a 6px dot across today's column, plus a fainter line
  across the other days. It moves once a minute.
- **Event block:** no fill, only a 3px left border in the calendar color, on `--bg` (so hour
  lines don't run through the text). The selected event gets the calendar color at 18% (light)
  / 28% (dark) alpha as a fill. All-day bars (16px high, 10.5px text) keep that fill. Title in `--text` 11px/500, time below
  in `--text-muted` 10px. Blocks shorter than 30 min show title and time on one line.
  Overlapping events are laid out in columns (each cluster gets its column count from its
  widest overlap, and blocks expand right when the column next to them is free).
- **Event fill:** `[view] event_fill` (Settings → Appearance, 0–100, 0 by default) fills timed
  events with that percentage of the calendar color, mixed into `--bg` so it stays opaque. The
  selected event then also gets the 1.5px `--selected-outline` outline of chips and bars, and its fill is
  never lighter than the others'.
- Past events are rendered at 60% opacity; `[view] past_event_opacity` (Settings → Appearance,
  20–100) changes it in every view, and 100 doesn't fade them.
- **Day view** is the same grid with one column, plus the details panel shown for the selected
  event (or the next one).

### 6.3 Month view
- 6-week grid. Each day cell lists events as compact one-line chips (11px, 18px high): a 2px
  bar in the calendar color + time + title. All-day
  and multi-day events are colored bars. If the cell is full, "+N more" opens a popover with the
  whole day.
- Double-click on a day opens Day view for it.

**Year view** (as in macOS Calendar): twelve small months, four per row (three or two in a
narrow window). Today is filled with `--accent`; the current month's name is in `--accent`.
Each day is shaded with the accent by how many events it has (1 · 2–3 · 4–5 · 6+), counted by
the core over the whole year in one call (`day_counts`). A click on a busy day lists its events
in a popover (select, right-click as anywhere); a double-click opens Day view; a click on a
month's name opens Month view. `J` / `K` move by a year.

### 6.4 Event states
| State                          | Rendering                                                   |
|--------------------------------|-------------------------------------------------------------|
| Selected                       | tinted fill (1.5px `--selected-outline` outline on chips and bars, and on timed events with `event_fill`), details shown |
| Declined by me                 | title struck through, 40% opacity (hidden if `[view] show_declined = false`) |
| Invitation pending (needs reply) | dashed left border, calendar-color title                   |
| Tentative / maybe              | dotted left border (hatched fill on all-day bars)            |
| Free (availability)            | left border at half alpha (fill at half alpha)               |
| Cancelled                      | struck through                                              |
| Read-only calendar             | normal look; no drag handles                                 |

### 6.5 Details panel
- Width 300px, slides in from the right (150 ms, ease-out), hairline on its left.
- Contents in this order. Empty fields are left out.
  title (editable inline if writable) · date & time ("Tue, Dec 1 · 14:00 – 15:00 (1h)") ·
  repeat summary · calendar (color dot + name; a dropdown if writable) · **Join** button ·
  location (clickable → Maps) · URL · attendees (avatar initials, name, status icon; organizer
  first; "+N more") · alerts · notes (links clickable, plain text).
- Footer: `Open in Google Calendar` on its own line for events in a Google account (a CalDAV
  account named `…@gmail.com`, or an event whose UID ends in `@google.com`). An event created in
  Google, in the account's primary calendar, opens its own page
  (`calendar.google.com/calendar/event?eid=…`, the id from the UID plus the instance for a
  repeating event); anything else opens that day (`/calendar/r/day/Y/M/D`), with `authuser` set
  to the account. Then `Duplicate`, and `Delete` (writable only) in dimmed red. `Open in Calendar` (opens
  the event in Calendar.app via `ical://` / AppleScript fallback, or in another app, see 8.4) is in the event's context menu.
- `Esc` or clicking empty grid space closes it.

## 7. Menu Bar Item

The menu bar item shows the next event at a glance, like Notion Calendar's.

### 7.1 Styles
Picked in Settings → Menu Bar, in the command palette (`Menu Bar Style…`), or with
`[menubar] style`:

| Style                 | Menu bar shows                                   | Example                    |
|-----------------------|--------------------------------------------------|----------------------------|
| `event_and_countdown` (default) | icon + event title + time until it      | `▣ Design review · in 12m` |
| `countdown`           | icon + time only                                 | `▣ in 12m`                 |
| `icon`                | icon only; everything else is in the popover on click | `▣`                  |
| `off`                 | no menu bar item at all                          | —                          |

- In every style except `off`, **clicking the item opens the popover** (7.3).
- The **icon** is a monochrome template image (adapts to light/dark menu bars) of a small
  calendar page with **today's day number** drawn in it, as compact as the
  system's own menu bar icons (a 12 pt page: 1 pt outline, filled top band, thin digits). It is re-rendered at midnight.
  Rendered at 1× and 2×.
- With nothing to show (no qualifying event within the look-ahead), `event_and_countdown` and
  `countdown` fall back to the icon alone.

### 7.2 Which event and what text
Candidate events: from calendars that are visible (or from `[menubar] calendars` when set),
not all-day, not declined, not cancelled, and not marked free when `skip_free = true`.

Selection, evaluated each tick:
1. An event **starting within the next `soon_minutes`** (default 15) wins, even when another
   event is in progress, because it's what you need to get ready for.
2. Otherwise, an event **in progress** (the latest-started one, if several).
3. Otherwise, the **next upcoming event** that starts within `lookahead_hours` (default 12)
   and (with `today_only = true`, default) still today.

Text:
| Situation                    | Text                         |
|------------------------------|------------------------------|
| starts in ≥ 1 h              | `in 1h 25m` (`in 3h` when the minutes are 0) |
| starts in 1–59 min           | `in 12m`                     |
| starts in < 1 min            | `now`                        |
| in progress                  | `12m left` / `1h 5m left`    |

- In `event_and_countdown` the title is truncated to `max_title_length` (default 24) characters
  with an ellipsis and separated by ` · `. Font: system menu bar font. Digits use the
  monospaced variant (`monospacedDigitSystemFont`) so the width doesn't jitter. This needs an
  attributed title through `objc2-app-kit` on the `NSStatusItem` button, because Tauri's
  `set_title` can't do it.
- **Ticks** are aligned to the start of each minute. horin uses no per-second timer. The tick
  is also recomputed immediately on `calendar://changed`, wake from sleep
  (`NSWorkspaceDidWakeNotification`) and time zone change.
- The title keeps the default menu bar text color at all times, including the last
  `soon_minutes` before the start.

### 7.3 Popover
- A borderless, non-activating, rounded (12px) panel anchored under the item (positioned from
  the tray icon rect). Vibrancy background, 320px wide, height fits the content up to 480px.
  It closes on outside click or `Esc`.
- Contents:
  1. **Next / current event card:** title, time range, relative time ("in 12m" / "12m left"),
     calendar dot + name, location, and a prominent **Join** button when there's a conference
     link (4.5).
  2. **Rest of today:** compact list (time · color dot · title). Past events are hidden.
     "Nothing else today" when empty.
  3. **Tomorrow:** first 3 events, collapsed under a muted heading.
  4. Footer: `Open horin` (`⌘O`), `New Event…` (opens the main window with the new event sheet),
     `Settings…`, `Quit`.
- Clicking an event opens the main window, jumps to the event and selects it.
- The popover is a second Tauri webview window (`menubar`) built from the same frontend bundle
  with its own entry point. It's created hidden at startup so it opens instantly.

### 7.4 Global shortcut
`[app] global_shortcut` (default `⌃⌥⌘C`, empty disables) toggles the main window from anywhere,
via `tauri-plugin-global-shortcut`.

## 8. Creating & Editing Events

### 8.1 Creating
Entry points:
- **Drag** on the time grid. A ghost block snaps to 15 min (`⌥` while dragging: 5 min) and shows
  its range live. Releasing opens the new event sheet.
- **Click** on an empty grid slot creates a 30-min event (configurable `default_duration`) at
  that slot. In Month view and in the all-day lane it creates an all-day event (the sheet
  opens when the button is released, so its title field keeps the focus).
- `C` or `⌘N`: a new event at the next half hour today (or on the first day of the period when
  today isn't visible).
- Command palette → `New Event`, menu bar popover → `New Event…`.

**New event sheet** (a modal centred in the window, 560px, the title is focused; the ghost
block stays in the grid behind it). Every field is in view, each with a label:
- Title (single line, placeholder "Event title").
- Starts / Ends: date and time each (an event may span days), `All-day` toggle. Each date has
  its weekday before it (`Sun 13.12.2026`). Times accept
  typed input (`9`, `930`, `9:30p`, `14`). The end keeps the duration when the start changes.
- Calendar dropdown, writable calendars only, grouped by account, with a color dot. Defaults
  to the default calendar (4.3).
- Location, URL, notes, **alerts**: a list of up to 5, each a dropdown with `×` to remove it,
  and `+ Add alert` under them. Timed events: At time of event / 5, 10, 15, 30 min / 1, 2 h /
  1, 2 days / 1 week before. All-day events (counted from midnight): on the day at 9:00 / 1 day /
  2 days / 1 week before at 9:00. A new event starts with the default alert from config (all-day:
  on the day at 9:00); toggling All-day switches the presets. A value set in another app is kept
  and offered alongside the presets. Then repeat (Never /
  Daily / Weekdays / Weekly on `<day>` / Every 2 weeks on `<day>` / Monthly / Yearly, with an
  optional end date),
  availability (Busy / Free).
- `⌘Enter` or `Save` saves (`EKEventStore.saveEvent:span:commit:error:` with `commit = true`).
  Enter in the title saves too. `Esc` or `Cancel` **discards** the new event. A click beside
  the sheet discards an untouched one; once anything was typed it is ignored, so nothing typed
  is lost by a stray click.
- The new block is shown right away (optimistic) and replaced when the store confirms. If the
  save fails, the block is removed and a toast shows the error.

### 8.2 Editing
- Writable events only. Read-only ones show no handles, and their fields aren't editable.
- **Move:** drag the block (across days in Week view, across cells in Month view). **Resize:**
  drag the bottom edge (top edge with `⌥`). Both snap like creation.
- **Fields:** edited in the details panel. Each field saves on blur / `Enter`. Alerts use the
  same list as the new-event sheet and save on each add, change or removal.
- **Recurring events:** any change asks with a sheet: `This Event` (`EKSpan.thisEvent`) /
  `This and Following Events` (`EKSpan.futureEvents`) / `Cancel`. Changing the repeat rule itself
  always uses future events.
- **Events with attendees I organize:** horin warns once per event, "Guests won't get an update
  email from horin. Changes sync through your account." Google sends updates itself for
  CalDAV changes, but that's not guaranteed for every provider.
- **Undo:** `⌘Z` undoes the last create / move / resize / delete / field edit made in this
  session (kept in memory, 20 steps). Undoing a delete re-creates the event with the same fields.
  Attendees can't be restored, so for an event that had guests the undo is not offered and the
  delete sheet says so.

- **Duplicate** (details panel, context menu, `⌘D`): a confirmation sheet "Duplicate “<title>”?"
  naming the copy's time and calendar (the event's own, or the default one when it is read-only),
  `Duplicate` / `Cancel`. The copy can be undone with `⌘Z`.

### 8.3 Deleting
- `⌫` on a selected writable event, or `Delete` in the details panel / context menu.
- Single event: a confirmation sheet "Delete “<title>”?" (with its time and calendar; `Delete`
  in dimmed red, `Cancel`/`Esc` keeps it), then deleted (undo with `⌘Z`). Recurring: the span
  sheet as in 8.2, which is the confirmation.
- An event with other guests: a confirmation sheet "Delete event for everyone?"

### 8.4 Context menu (native) on an event
`Join` (when available) · `Open in Calendar` · `Duplicate` · `Copy Link` (conference / URL) ·
`Copy Event Details` (title, time, location, link as plain text) · `Delete`.

`Open in Calendar` shows the event in Calendar.app. Another calendar app with a URL scheme can
take its place with `[app] open_events_in` (Settings → Calendar), e.g. to add guests or a meeting
link there; the item then reads `Open in <name>`:

```toml
open_events_in = { name = "BusyCal", url = "busycalevent://find/{calendar}/{title}/{datetime}" }
```

`{calendar}`, `{title}`, `{date}` (`2026-12-24`), `{datetime}` (`2026-12-24T09:30:00+0100`,
only the date for all-day events) and `{start}` (the same, but midnight for all-day events, for
apps that read a bare date as UTC) are filled in percent-encoded. An empty `url` means
Calendar.app; `file:` URLs and text without a scheme are refused. Apps that look events up by
title and date, as BusyCal does, may pick the wrong one of several with the same name.

### 8.5 Notifications
- Each event's alerts (its EventKit alarms, whoever set them) are shown as macOS notifications
  when they come due: the title, then "In 10 minutes · 14:00–15:00" ("Now", "Started 5 minutes
  ago"; all-day: "Today · All day") and the first line of the location.
- Checked at every minute tick and on wake, for the calendars shown in the sidebar. Declined
  and cancelled events are skipped. Each alert is shown once; alerts missed by more than
  10 minutes (the Mac was asleep) are dropped rather than shown late.
- Sent through `UNUserNotificationCenter`, so horin is listed in System Settings →
  Notifications; clicking one brings horin forward, and they show while horin is in front too.
  macOS asks for permission at launch the first time (and when notifications are turned on).
  `Send Test Alert` explains when they are turned off and opens horin's Notifications settings.
  Development builds, which run outside an app bundle, fall back to `NSUserNotificationCenter`.
- `[notifications] enabled` (Settings → Calendar, "Show notifications for event alerts"), on by
  default. Calendar.app may notify for the same alerts; turn one of them off to avoid doubles.

## 9. Theming

Same model as kayet (see kayet SPEC §9). horin can load kayet theme files unchanged.

- `theme = "horin"` (default) is the built-in palette. Any other value is the name of a theme
  file, `~/.horin/themes/<name>.toml`, or a bundled one. The bundled themes are the same set as
  kayet's: `catppuccin`, `everforest`, `flexoki`, `gruvbox`, `kanagawa`, `nord`, `rose-pine`,
  `solarized`, `tokyo-night`, `zenwritten`, `modus`, `1984`, `ayu`, `bluloco`, `github`,
  `vitesse`, `white`.
- Base tokens come from the theme file (`bg`, `bg-sidebar`, `text`, `text-muted`, `border`,
  `accent`, `selection`). horin derives its own tokens from them (`--bg-weekend`,
  `--grid-line`, `--now-line`, `--event-alpha`). Syntax-highlight keys are ignored.
- A theme file may also set `selected-outline`, the outline of the selected event; without it
  the outline is `--text`. It is horin's own key, which the bundled themes leave out.
- `mode = "system" | "light" | "dark"`, default `system`, which follows macOS live.
  `⌘⇧L` lists the modes and `Switch Theme…` lists the palettes. Moving the highlight previews
  live, `Esc` reverts, `Enter` applies and saves.
- **Calendar colors are never themed.** They come from EventKit. In dark mode the fill alpha is
  higher and the text stays `--text`, so every calendar color stays readable (WCAG AA for event
  text).
- No flash of the wrong theme at launch: the theme is resolved in Rust and inlined before first
  paint.
- All colors are CSS custom properties. Components contain no hardcoded colors.

### Palette (built-in `horin`, indicative)

| Token            | Light       | Dark        |
|------------------|-------------|-------------|
| `--bg`           | `#FFFFFF`   | `#0F0F10`   |
| `--bg-sidebar`   | `#F7F7F8`   | `#161618`   |
| `--bg-weekend`   | `#FAFAFA`   | `#131315`   |
| `--text`         | `#171717`   | `#EDEDED`   |
| `--text-muted`   | `#737373`   | `#8A8A8F`   |
| `--border`       | `#EBEBEB`   | `#2A2A2E`   |
| `--grid-line`    | `#F2F2F2`   | `#1E1E21`   |
| `--accent`       | `#E5484D`   | `#FF6369`   |
| `--selection`    | `#17171714` | `#EDEDED1A` |

- Accent (now line, today marker, focus ring) is a soft red, a nod to the classic calendar.
  It's used only for small signals, never for button fills. Primary buttons are monochrome
  (`--text` fill, `--bg` text), as in zora.
- Typography: system font (`-apple-system`, SF Pro). Sizes: 11 / 12 / 13 / 15 / 20px. Weights:
  400 / 500 / 600. Tabular numerals for all times.
- Corners: 4px event blocks, 6px interactive elements, 12px floating panels.
- Motion: 120–150 ms ease-out. No bounce. Hover states are instant. Everything is disabled under
  Reduce Motion.
- Icons: 1.5px stroke line icons, monochrome.
- Respect Reduce Motion, Reduce Transparency and Increase Contrast (Increase Contrast forces
  `--border` / `--grid-line` to stronger values and uses full-alpha event outlines).

## 10. Configuration

Location: `~/.horin/config.toml`. Missing file or keys → defaults, written back.

**UI language:** `[ui] language = "system" | "en" | "zh-CN"`, default `system` (follows the Mac's
preferred language; Simplified Chinese selects `zh-CN`, while Traditional Chinese and everything
else fall back to English). The setting appears in Settings → Appearance once the UI is translated.
Messages use stable dotted IDs in `locales/en.json` (source of truth and fallback) and
`locales/zh-CN.json` (Simplified Chinese overrides only); both the TypeScript frontend and the Rust
core read the same files, so an untranslated ID always shows its English text.

**Folder:** when `~/.config/horin` exists (a folder, or a link to one), horin uses it instead of
`~/.horin` for everything: `config.toml`, `themes/`, `app.sock` and `mcp.json`. The two are never
merged, and horin doesn't create `~/.config/horin` or move anything there by itself. Wherever this
document says `~/.horin`, it means the folder in use. The path is fixed: `$XDG_CONFIG_HOME` isn't
read, because an app started from the Dock doesn't see it, so the app and the `horin` command could
end up in different folders.

```toml
[app]
show_in_dock = true
launch_at_login = false        # via SMAppService (tauri-plugin-autostart)
global_shortcut = "Ctrl+Alt+Cmd+C"
open_events_in = { name = "", url = "" }  # app for "Open in …" (8.4); empty url = Calendar.app

[ui]
theme = "horin"
mode = "system"                # "system" | "light" | "dark"
language = "system"            # "system" | "en" | "zh-CN"
sidebar_visible = true
sidebar_width = 232
details_visible = true        # the right pane (event details)
details_width = 320           # the right pane's width; drag its edge (260–480)
show_upcoming = true          # upcoming events, shown when no event is selected
group_upcoming = true         # group them under Today, Tomorrow, This weekend, Next week, ...
upcoming_side = "right"       # where the upcoming events are: "right" (right pane) | "left" (sidebar)
calendars_side = "left"       # where the calendar list is: "left" (sidebar) | "right" (right pane)
today_style = "rounded"       # today's marker: "rounded" (rounded square) | "circle"
time_zones = []               # world clocks in the sidebar, e.g. ["America/New_York", "San Francisco=America/Los_Angeles"]
show_weather = false          # current weather at the Mac's location, above the time zones
weather_unit = "system"       # "system" (macOS setting) | "celsius" | "fahrenheit"
transparency = false          # see-through window: side panes clearly, the middle slightly
zoom = 100                    # size of the whole interface in percent (70–160); ⌘+ / ⌘- / ⌘0
sidebar_text_size = 100       # text in the sidebar and the right pane, in percent of zoom (80–140)
calendar_text_size = 100      # text in the calendar views, in percent of zoom (80–140)
show_shortcuts = true         # "Useful shortcuts" in the right pane while no event is selected

[view]
default_view = "week"          # "day" | "week" | "month" | "year" — also the last-used view is restored
first_day_of_week = "system"   # "system" | "monday" | "sunday" | "saturday"
time_format = "24h"           # "24h" (default) | "12h" (AM/PM)
date_format = "system"        # "system" (the Mac's language and region) | "YYYY-MM-DD" | "DD.MM.YYYY" | "DD/MM/YYYY" | "MM/DD/YYYY" | "D MMM YYYY" | "MMM D, YYYY"
show_weekends = true
show_week_numbers = false
show_declined = true
week_layout = "week"           # Week view: "week" (the calendar week) | "centered" (3 days before and after the chosen day)
week_step = "week"             # arrows and swipe move Week view by a "week" | "day"; Shift picks the other
expand_all_day = false         # show every row of the all-day lane instead of 3 and "+N more"
all_day_sort = "title"         # all-day events of the same day and length: "title" (alphabetical) | "created" (oldest first)
day_start_hour = 8
hour_height = 48               # px; more when the whole day would not fill the window
visible_hours = 0              # hours the Day and Week views fit in their height (4–24); 0 = use hour_height
event_fill = 0                 # calendar color behind timed events, in percent (0–100); 0 = none
past_event_opacity = 60        # percent (20–100); 100 = past events are not faded
secondary_timezone = ""        # IANA name, e.g. "America/New_York"; empty = off

[calendars]
hidden = []                    # calendarIdentifier values hidden in horin
excluded = []                  # turned off in Settings → Accounts: not in the sidebar nor any view
default = ""                   # calendarIdentifier for new events; empty = system default
busy_all_day = []              # calendars whose all-day events block free time (holidays, time off)

# [[calendars.groups]]         # any number of named calendar sets (5.3); none by default
# name = "Family"
# calendars = ["<calendarIdentifier>", "<calendarIdentifier>"]

[events]
default_duration = 30          # minutes
default_alert = 10             # minutes before; -1 = none
snap_minutes = 15

[menubar]
style = "event_and_countdown"  # "event_and_countdown" | "countdown" | "icon" | "off"
calendars = []                 # empty = all visible calendars
max_title_length = 24
soon_minutes = 15
lookahead_hours = 12
today_only = true
skip_free = false

[mcp]
enabled = false                # local MCP server (see 11); token lives in the Keychain, not here
port = 7387
allow_changes = true           # write tools (create / update / delete); false = read-only
calendars = []                 # calendarIdentifier values agents can see; empty = all

[window]
width = 1200
height = 780
x = 0
y = 0

[updates]
check_automatically = true

[notifications]
enabled = true                # event alerts as macOS notifications (8.5)
```

- **Settings panel** (`⌘,`, title bar sliders icon, menu bar popover): centred sheet with tabs,
  in the kayet style. Tabs:
  - **General:** dock icon, launch at login, global shortcut, updates (`Check Now…`, with
    when horin last checked and whether it is up to date).
  - **Appearance:** theme, mode, text size (the whole window, then the sidebars and the
    calendar on their own), visible hours or hour height, useful shortcuts.
  - Each setting explains itself in a tooltip on hover.
  - **Calendar:** default view, first day of week, time format, weekends, week numbers,
    declined events, day start, secondary time zone, default calendar, duration (with quick
    buttons for 15, 30 and 60 minutes), alert (with `Send Test Alert`, which shows a sample
    notification), notifications, calendars whose all-day events block free time (none by
    default).
  - A setting that differs from its default has a `Reset to default` button beside it.
  - **Menu Bar:** style picker with a live preview of each style, then the calendars used, title
    length, "soon" threshold, look-ahead, today only.
  - **MCP:** enable switch, status, connection command, regenerate token, allow changes,
    calendars agents can see, activity log (see 11.1).
  - **Terminal:** the `horin` command (11.4): `Install Command Line Tool…`, or, once installed,
    "Installed in /usr/local/bin" and `Uninstall Command Line Tool…`, with a note that it acts
    as the user, so the MCP limits don't apply to it.
  - **Accounts:** read-only list of accounts and their calendars, plus `Open Internet Accounts…`
    with a one-line explanation that accounts are managed by macOS.
  Every change applies immediately and is saved. `Edit as Text File` opens `config.toml` in the
  default editor. External edits are reloaded when the horin window is focused.
- `[session]` (app-owned): last view and date, skipped update version, last-seen version.

## 11. MCP Server

horin can run a local **MCP server**, so that Claude Code, Claude Desktop or any other MCP
client can read the user's calendars and plan with them. Examples: "what's on my plate
tomorrow?", "find a free hour on Thursday", "block 2h for deep work every morning next week".
The client goes through horin, so EventKit permission and Google accounts stay with horin and
the client needs no Google access of its own.

### 11.1 Turning it on and off
- **Off by default.** Settings → **MCP** has a switch, `Enable MCP server`. It takes effect
  immediately: the server starts or stops without a restart. The switch is also in the command
  palette (`Toggle MCP Server`).
- When it's on, the MCP tab shows:
  - status: `Running on 127.0.0.1:7387` (or the error, e.g. no free port);
  - the **token**, masked (`3fa9c1••••0b7e`) with `Show`, `Copy` and `Regenerate` (asks first;
    the old token stops working at once);
  - **Copy client config**: `Claude Code` (a `claude mcp add --scope user horin -- <horin> mcp`
    command), `Claude Desktop` (a JSON snippet running `horin mcp`) and `HTTP` (a JSON snippet
    with the URL and the token). Nothing with the token is shown on screen; the two Claude
    configs don't contain it at all (§11.2);
  - `Allow changes`: lets clients create, edit and delete events. It's on by default once the
    server is enabled. When it's off, the server is **read-only** and write tools aren't listed
    at all;
  - `Calendars agents can see`: all calendars (default) or a chosen subset. This list is separate
    from the calendars hidden in the sidebar, because hiding is a display preference, not a
    privacy setting;
  - a short **activity log** of the last 50 tool calls (time, client name, tool, short summary,
    e.g. "created *Deep work* · Mon 09:00"), kept in memory only.
- The server runs only while horin is running. That includes horin running as a menu-bar-only
  app with no window open.
- While the server runs, a plug icon sits at the bottom left of the sidebar, next to Settings.
  A green dot on it means a client made a request in the last 5 minutes; the tooltip says
  which client and when. Clicking it opens Settings → MCP.

### 11.2 Transport & security
Same model as zora's MCP server:
- Listens on **127.0.0.1 only**, port `7387` (configurable; when it's taken, the next free one
  of the following 20). It uses MCP's **Streamable HTTP** transport (`POST /mcp`, plain JSON
  responses, no SSE stream).
- Every request must carry `Authorization: Bearer <token>`. The token is 32 random bytes,
  generated on first enable, stored in the **macOS Keychain** and compared in constant time.
  If the Keychain can't be used, a temporary token lives in memory until horin quits and the
  MCP tab says so. Requests without a valid token get `401`.
- Requests with any `Origin` header are refused (`403`): browsers send one, MCP clients don't,
  so no web page can reach the server. Requests whose `Host` isn't `127.0.0.1` or `localhost`
  are refused too, against DNS rebinding.
- **`horin mcp`**: the app binary run with `mcp` is a stdio bridge for MCP clients. While the
  server runs, horin writes `~/.horin/mcp.json` (mode 0600: port, token, pid) and removes it
  when the server stops or horin quits. The bridge reads it and forwards each JSON-RPC line
  from stdin as a POST, writing the answers to stdout, so clients configured with it never
  store the token. When a request fails because horin restarted, moved port or got a new
  token, it reads the file again and retries once; when horin isn't running, requests get an
  error answer, and the bridge exits with an error if horin isn't running when it starts.
- Requests are size-limited (1 MB) and concurrency-limited (a few at a time).
- **Event content is untrusted input.** Invitations can come from anyone, so titles, notes and
  locations may contain text aimed at the model. Tool descriptions say so, and the server
  never follows anything found in event content. Tool results return data, not instructions.
- **Limits on changes:**
  - Write tools only touch writable calendars the client is allowed to see.
  - Deleting or changing an event that has **other guests** is refused with an explanatory
    error. The user does that in horin.
  - Every change goes through the same code paths as the UI. It shows up immediately in the
    open window, gets a toast ("Deep work created by Claude Code"), and joins horin's undo stack
    (`⌘Z`).

### 11.3 Tools
| Tool              | Kind  | Purpose                                                                 |
|-------------------|-------|-------------------------------------------------------------------------|
| `list_calendars`  | read  | accounts and their calendars: id, title, color, writable                 |
| `list_events`     | read  | events in a range (`start`, `end`, optional `calendar_ids`); max 31 days per call |
| `get_event`       | read  | full details: notes, attendees with status, recurrence, alarms, conference link |
| `search_events`   | read  | text search over titles, locations and notes (default ±1 year)          |
| `next_event`      | read  | the event the menu bar would show (7.2), with time until it starts / ends |
| `find_free_time`  | read  | free slots of `duration` in a range, optionally within working hours (`09:00–18:00` default); busy = timed events that aren't free, cancelled or declined in the given calendars, plus all-day events of `[calendars] busy_all_day` (even when marked free; for the user also when hidden in the sidebar) or all of them with `all_day_busy` |
| `create_event`    | write | title, start, end / all-day, calendar (default calendar if omitted), location, notes, URL, alerts, simple repeat |
| `update_event`    | write | patch any of the create fields; `span` = `this` / `future` for recurring events |
| `delete_event`    | write | `span` as above                                                          |
| `open_in_horin`   | UI    | brings the window forward on a date or event (e.g. to show the user a proposal) |

- Times are exchanged as **ISO 8601 with offset** (`2026-12-03T09:00:00+01:00`). All-day events
  use plain dates. The server's `initialize` result tells the client the user's time zone and
  the current local time, so relative requests ("tomorrow") resolve correctly.
- Attendees can't be added (EventKit limit, see 2). `create_event` doesn't accept them, and
  that tool's description says so.
- Errors use MCP tool errors with a human-readable message (e.g. "Calendar *Holidays* is
  read-only").

### 11.4 Command line
The app binary doubles as the **`horin` command** (the full reference is
[docs/cli.md](docs/cli.md)). The Homebrew cask links it (`binary`); with the DMG,
`horin → Install Command Line Tool…` (menu, palette and Settings → Terminal) links
`/usr/local/bin/horin` to the running app's binary, asking for an administrator password when
the folder isn't writable. Once that link is the app's, the same places offer
`Uninstall Command Line Tool…`, which removes it (only when it leads to this app). The menu item
follows changes made from a terminal when the window gets focus.
- **App or CLI:** any argument means the CLI, except the ones macOS passes to apps (`-psn_…`,
  `-NS…`, `-Apple…`). Without arguments, the binary is the CLI (prints help) when started
  through a link or `$PATH`, the app when started by its own path (Finder, `open`, `tauri dev`).
- **Through the app:** Calendar access belongs to horin, not to the terminal, so the command
  never touches EventKit. It sends one JSON request (`{"tool", "args"}`) per connection to the
  app's **control socket** `~/.horin/app.sock` (mode 0600) and gets one JSON line back
  (`{"ok": …}` / `{"error": …}`). The app runs the request as one of the MCP tools (§11.3) **as
  the user**: every calendar, changes always allowed (`Allow changes` and `Calendars agents can
  see` don't apply), events with guests can be changed, nothing in the MCP activity log and no
  toast. Changes join the undo stack. Without a calendar choice, reading commands use the
  calendars visible in the sidebar (and `show_declined`).
- When nothing listens on the socket, the command starts horin with `open -g` and
  `HORIN_BACKGROUND=1`: the app starts without showing its window (menu bar item and socket
  only) and the command retries for up to 20 s. A request that reached the app is never sent
  twice. Before Calendar access is granted, requests fail with a message to open horin.
- Commands: `today`, `tomorrow`, `week`, `agenda`, `next`, `search`, `show`, `free`,
  `calendars`, `add`, `edit`, `delete`, `open`, `mcp`, `help`, `version`; `--json` prints the
  tool's JSON. Days and times are read in local time (`tomorrow 9:30`, `fri 14:00-15:30`,
  `mon - wed`, `+3`); an event is named by its id or its title (the next event with that title).
- Exit codes: `0` done, `1` failure (message on stderr), `2` wrong usage.

## 12. App Updates, About, Changelog
Same behavior as kayet (SPEC §4.5–4.7): a GitHub Releases check for `pwittchen/horin` ~10 s
after launch and daily, `Check for Updates…`, an Update / Skip / Later dialog, Developer ID team
verification before replacing the app, and What's New once after an update. The update swaps
the bundle's `Contents` and keeps the `.app` folder itself, so an app pinned in the Dock stays
one icon. About shows the
logo, version, `Check for Updates…`, tagline "Time, on your terms." and links (website, source
code); What's New is in the Help menu, not in About.

## 13. Architecture

```
horin/
├── core/                         # Rust, Tauri app crate (only Cargo workspace member)
│   ├── src/
│   │   ├── main.rs               # bootstrap, windows (main, menubar), activation policy
│   │   ├── commands.rs           # #[tauri::command] handlers
│   │   ├── eventkit/
│   │   │   ├── mod.rs            # EventStore wrapper: access, fetch, save, remove, refresh
│   │   │   ├── convert.rs        # EKEvent/EKCalendar/EKSource ⇄ model (NSDate, CGColor, rules)
│   │   │   └── observer.rs       # EKEventStoreChanged, wake, time-zone notifications
│   │   ├── model.rs              # Account, Calendar, Event, Attendee, Recurrence, Alarm (serde)
│   │   ├── cache.rs              # range cache keyed by (calendar set, day range), invalidation
│   │   ├── layout.rs             # overlap layout for time-grid blocks (pure, unit-tested)
│   │   ├── search.rs             # event search over ±1 year
│   │   ├── conference.rs         # meeting-link detection (pure, unit-tested)
│   │   ├── menubar.rs            # tray item, attributed title, tick scheduler, popover placement
│   │   ├── next_event.rs         # 7.2 selection + text formatting (pure, unit-tested)
│   │   ├── mcp/
│   │   │   ├── server.rs         # hyper on 127.0.0.1, auth, Origin check, start/stop on toggle
│   │   │   ├── tools.rs          # tool schemas + handlers (reuse commands / eventkit paths)
│   │   │   └── free_time.rs      # free-slot search (pure, unit-tested)
│   │   ├── cli.rs                # `horin <command>`: arguments, dates, output (11.4)
│   │   ├── control.rs            # control socket for the CLI, Install Command Line Tool
│   │   ├── config.rs             # ~/.horin/config.toml
│   │   ├── theme.rs              # theme files → tokens
│   │   ├── update.rs, menu.rs
│   ├── Info.plist                # NSCalendarsFullAccessUsageDescription
│   ├── entitlements.plist        # personal-information.calendars
│   └── tauri.conf.json
├── ui/                           # vanilla TS, Vite → dist/
│   ├── main.ts                   # main window entry
│   ├── menubar.ts                # popover entry
│   ├── api.ts                    # typed command bindings
│   ├── views/{week,day,month}.ts, minimonth.ts, sidebar.ts
│   ├── details.ts, create.ts, drag.ts, palette.ts, settings.ts, onboarding.ts
│   ├── time.ts                   # formatting, locale, week math
│   └── theme.css
├── themes/                       # bundled theme files (shared format with kayet)
└── SPEC.md, ARCH.md, CLAUDE.md
```

### Threading
- EventKit calls run on a dedicated **calendar thread** that owns the `EKEventStore`. Commands
  send requests to it over a channel and await the reply, so the UI thread never blocks on a
  fetch. `NSNotificationCenter` observers are registered on the main thread and forward to
  the calendar thread.
- Overlap layout and search run in Rust. The frontend gets positioned blocks
  (`{id, day, top_min, height_min, col, cols}`) and only renders them.

### Tauri commands (frontend → Rust)
| Command                          | Purpose                                                      |
|----------------------------------|--------------------------------------------------------------|
| `access_status()` / `request_access()` | permission state / prompt                              |
| `list_accounts()`                | accounts with their calendars, colors, writability, visibility |
| `set_calendar_visible(id, bool)` / `set_visible_only(ids)` | visibility (persisted)              |
| `events_in_range(start, end, view)` | events + layout for visible calendars                      |
| `day_counts(start, days)`        | events per day over up to 372 days, for Year view             |
| `event(id)`                      | full details (attendees, notes, rules)                        |
| `create_event(draft)`            | returns the new id                                            |
| `update_event(id, patch, span)`  | field / time changes                                          |
| `delete_event(id, span)`         |                                                               |
| `search_events(query, seq)`      | ±1 year search; `seq` lets stale results be dropped           |
| `refresh()`                      | `refreshSourcesIfNecessary`                                  |
| `open_in_calendar(id)`, `open_url(url)` |                                                       |
| `get_config()` / `set_config(patch)` |                                                         |

### Events (Rust → frontend)
`calendar://changed` (debounced store change) · `calendar://access` (permission changed) ·
`clock://minute` (aligned minute tick: now line, past dimming) · `config://changed` ·
`theme://changed` · `menubar://open-event` (jump to event from popover).

### Security & privacy
- **No network access** except the update check to `api.github.com` / release downloads. The
  CSP blocks everything else. The only network socket is the optional MCP server, which
  binds to 127.0.0.1 and requires the bearer token (see 11.2). The CLI's control socket is a
  Unix socket in `~/.horin/`, readable and writable only by the user (see 11.4).
- Event data stays in memory. Nothing from calendars is written to disk: no cache file, no
  logs with titles.
- Tauri capabilities expose only horin's own commands. There's no generic FS or shell access
  from the webview, and `open_url` accepts only `http(s)`, `mailto`, `tel`, `maps` and known
  meeting schemes.

## 14. Performance Targets
- Cold start to a painted week with events: **< 300 ms** on Apple Silicon (with ~2,000 events in
  the fetched range).
- Switching period / view: **< 16 ms** for a cached range, **< 80 ms** uncached.
- Scrolling the time grid and dragging events at a steady **60 fps** (120 fps on ProMotion).
  Blocks are absolutely positioned, there are no layout-triggering reads during drag, and only
  the visible days are rendered.
- Menu bar popover opens in **< 50 ms** (pre-created window).
- Idle: **~0% CPU** (one wake per minute), **< 80 MB** memory for the main window,
  **< 30 MB** when only the menu bar item is alive (main webview destroyed after 10 min hidden,
  rebuilt on open; `[app] keep_window_alive = true` disables this).
- Search over ±1 year: first results **< 100 ms**.

## 15. Keyboard Shortcuts (summary)

| Action                         | Shortcut                 |
|--------------------------------|--------------------------|
| New event                      | `C` / `⌘N`               |
| Today                          | `T`                      |
| Previous / next period         | `K` / `J`, `←` / `→`     |
| Day / Week / Month / Year view | `D` / `W` / `M` / `Y`    |
| Go to date                     | `G`                      |
| Command palette / search       | `⌘K`                     |
| Toggle sidebar                 | `⌘\`                     |
| Toggle details panel           | `⌘⌥\`                    |
| Refresh                        | `⌘R`                     |
| Text size bigger / smaller / reset | `⌘+` / `⌘-` / `⌘0`   |
| Taller / shorter hours         | `⌘⌥+` / `⌘⌥-`            |
| Save event (in popover)        | `⌘Enter`                 |
| Delete selected event          | `⌫`                      |
| Join meeting (selected/next)   | `⌘J`                     |
| Undo / redo                    | `⌘Z` / `⌘⇧Z`             |
| Close panel / popover          | `Esc`                    |
| Settings                       | `⌘,`                     |
| Switch appearance              | `⌘⇧L`                    |
| Hide window / quit             | `⌘W` / `⌘Q`              |
| Toggle window (global)         | `⌃⌥⌘C`                   |

Single-letter shortcuts are active only when no text field is focused.

## 16. Acceptance Criteria (v1)
1. On first launch horin asks for calendar access. Once it's granted, the Google account(s)
   configured in System Settings → Internet Accounts appear with their calendars, and horin
   never shows a login screen.
2. Week view opens on the current week with the now line. Day and Month views work. Navigation
   by buttons, keys and swipe works and is instant for adjacent periods.
3. Calendars can be shown / hidden from the sidebar (including `⌥`-click solo). The choice
   survives a restart and doesn't affect Calendar.app.
4. An event created in horin (by drag, click or `C`) appears in Calendar.app and, after system
   sync, in Google Calendar on the web. An event created on the web appears in horin without a
   restart.
5. Writable events can be moved, resized, edited and deleted. Recurring events ask for the
   span. Read-only events can't be changed.
6. The menu bar item works in all four styles, switchable live from Settings. Countdown text
   follows 7.2. The popover lists the next event with a working `Join` button and the rest of
   today. With `off`, no item is shown.
7. Light and dark themes follow the system live, kayet theme files load, and no wrong-theme
   flash appears at launch.
8. Denied access and no-accounts states show clear guidance with buttons to the right System
   Settings pane.
9. The MCP server is off by default. Turned on in Settings, it starts right away, and Claude
   Code connected with the copied command can list events, find free time and create an event
   that appears in horin and Calendar.app. With `Allow changes` off, only read tools are
   listed. Requests without the token get 401. Turning the switch off stops the server
   immediately.
10. Performance targets in 14 are met on an M1 MacBook Air.

## 17. Future Ideas (post-v1)
- Natural-language quick add ("Lunch with Ana tomorrow 1pm").
- A `Join` action on notifications for events with a conference link.
- Agenda / list view and a multi-day (N days) view.
- Reminders (`EKReminder`) in the sidebar.
- Time zone converter popover, more than one secondary time zone.
- Widgets (WidgetKit) and a Shortcuts / App Intents integration.
- Drag `.ics` files onto the window to import.
- MCP: stdio transport via a bundled `horin mcp` command, and MCP resources / prompts
  (e.g. "today's agenda" as a resource).
