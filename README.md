<p align="center">
  <img src="logo.png" alt="horin" width="128">
</p>

<h1 align="center">horin</h1>

<p align="center">time, on your terms. a minimalistic, fast, native calendar for macOS, built in Rust with Tauri.</p>

<p align="center">
  <a href="https://github.com/pwittchen/horin/actions/workflows/ci.yml"><img src="https://github.com/pwittchen/horin/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
</p>

## Install

Requires macOS 14 or newer, on Apple Silicon or Intel.

With [Homebrew](https://brew.sh):

```sh
brew install --cask pwittchen/tap/horin
```

Or download `horin-macos-aarch64.dmg` (Apple Silicon) or `horin-macos-x86_64.dmg` (Intel) from the
[latest release](https://github.com/pwittchen/horin/releases/latest) and drag horin into
Applications.

## Update

horin checks GitHub Releases for a new version shortly after launch and once a day, and offers
to install it. `Check for Updates…` in the app menu checks right away. If you installed it with Homebrew,
`brew upgrade --greedy` updates it too.

## Features

- No sign-in: Google, iCloud, Exchange and CalDAV accounts come from System Settings →
  Internet Accounts through EventKit; horin never talks to Google and holds no API keys
- Day, Week, Month and Year views, a mini month, and calendars grouped by account that you show or
  hide without touching other devices
- Create events by dragging on the grid or pressing `C`; move, resize, edit and delete them;
  alerts as macOS notifications
- `Join` button for Google Meet, Zoom, Teams, Webex and Slack links
- A menu bar item with your next event and a countdown (`Design review · in 12m`), with a
  popover for the rest of the day
- Keyboard-first: command palette (`⌘K`) with event search, single-key navigation, undo
- World clocks and an optional secondary time zone column
- An optional local MCP server, so AI agents can read your calendars, find free time and create
  events
- `~/.horin/config.toml`, applied live; a Settings window over the same file
- 17 bundled themes, light and dark modes following the system

The full behaviour is specified in [SPEC.md](SPEC.md).

## Build

Requires macOS 14+, Rust 1.98.1 (`rust-toolchain.toml`), Node.js and Xcode (for `actool`,
which compiles the app icon).

```sh
npm install                         # frontend and Tauri CLI dependencies
npm run tauri dev                   # run with hot reload
npm run app                         # debug build of horin.app, then open it
npm run tauri build                 # release build (target/release/bundle)
cargo test --workspace              # Rust tests
npm test                            # frontend tests (vitest)
cargo lint                          # clippy, pedantic, warnings as errors
cargo fmt --check                   # formatting check
cargo audit                         # dependency advisories
```

`npm run app` builds and opens a real app bundle (`target/debug/bundle/macos/horin.app`), with
its `Info.plist` and entitlements; `npm run tauri dev` runs the binary unbundled.

## MCP

The MCP server is off by default. Turn it on in Settings → MCP, which shows the token and the
command to connect, e.g.:

```sh
claude mcp add --transport http horin http://127.0.0.1:7387/mcp \
  --header "Authorization: Bearer <token>"
```

It listens on 127.0.0.1 only and needs the bearer token (kept in the Keychain). Tools:
`list_calendars`, `list_events`, `get_event`, `search_events`, `next_event`, `find_free_time`,
`create_event`, `update_event`, `delete_event` and `open_in_horin`. Turn off `Allow changes` to
make it read-only. Changes made by an agent show up in the window right away and can be undone
with `⌘Z`.
