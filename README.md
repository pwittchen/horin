<p align="center">
  <img src="logo.png" alt="horin" width="128">
</p>

<h1 align="center">horin</h1>

<p align="center">a minimalistic, fast, native calendar for macOS</p>

<p align="center">time, on your terms.</p>

<p align="center"><a href="https://wittchen.io/p/horin/"><b>wittchen.io/p/horin</b></a></p>

<p align="center">
  <a href="https://www.producthunt.com/products/horin?embed=true&amp;utm_source=badge-top-post-badge&amp;utm_medium=badge&amp;utm_campaign=badge-horin" target="_blank" rel="noopener noreferrer"><img alt="horin - a minimalistic, fast, native calendar for macOS | Product Hunt" width="250" height="54" src="https://api.producthunt.com/widgets/embed-image/v1/top-post-badge.svg?post_id=1345447&amp;theme=neutral&amp;period=daily&amp;t=1797158778731"></a>
</p>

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
  hide without touching other devices, one by one or as named groups
- Create events by dragging on the grid or pressing `C`; move, resize, edit and delete them;
  alerts as macOS notifications
- `Join` button for Google Meet, Zoom, Teams, Webex and Slack links
- A menu bar item with your next event and a countdown (`Design review · in 12m`), with a
  popover for the rest of the day
- Keyboard-first: command palette (`⌘K`) with event search, single-key navigation, undo
- World clocks and an optional secondary time zone column
- Optional weather at your current location in the sidebar (off by default)
- An optional local MCP server, so AI agents can read your calendars, find free time and create
  events
- A `horin` command for the terminal: agenda, search, free time, create / edit / delete events
- `~/.horin/config.toml` (or [`~/.config/horin`](#config-folder)), applied live; a Settings window
  over the same file
- 17 bundled themes, light and dark modes following the system

The full behaviour is specified in [SPEC.md](SPEC.md).

### Config folder

horin keeps its files in `~/.horin`. If `~/.config/horin` exists, it uses that folder instead, so
moving the folder is all it takes:

```sh
mkdir -p ~/.config && mv ~/.horin ~/.config/horin
```

If you keep the folder in a dotfiles repository, ignore `mcp.json` (it holds the MCP token while
the server runs) and `app.sock`.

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

Before pushing, run every check CI runs in one go:

```sh
scripts/test.sh
```

It runs `cargo lint`, `cargo fmt --check`, `cargo audit`, `npm audit`, a TypeScript type check
(`tsc --noEmit`), `cargo test` and `npm test`, the same way CI does. Every check runs even if
an earlier one fails, and a summary at the end lists what failed (exit code 1 then). Needs
`cargo-audit` (`cargo install cargo-audit`).

## MCP

The MCP server is off by default. Turn it on in Settings → MCP and use **Copy client config**.
For Claude Code:

```sh
claude mcp add --scope user horin -- /Applications/horin.app/Contents/MacOS/horin mcp
```

`horin mcp` is a stdio bridge to the running app: it reads the port and token from
`~/.horin/mcp.json` (readable by you only, present while the server runs), so the client's
config never holds the token. Claude Desktop uses the same command. Clients that connect over
HTTP get a config with the token (`Authorization: Bearer <token>`) instead.

It listens on 127.0.0.1 only, refuses requests from browsers (any `Origin`) and from other
host names (DNS rebinding), and needs the bearer token, kept in the Keychain. While it runs, a
plug icon sits at the bottom left of the sidebar; a green dot on it means a client was active in
the last 5 minutes. Tools:
`list_calendars`, `list_events`, `get_event`, `search_events`, `next_event`, `find_free_time`,
`create_event`, `update_event`, `delete_event` and `open_in_horin`. Turn off `Allow changes` to
make it read-only. Changes made by an agent show up in the window right away and can be undone
with `⌘Z`.

## Command line

The app binary doubles as the `horin` command. The Homebrew cask links it; with the DMG, use
**horin → Install Command Line Tool…** or **Settings → Terminal** (links `/usr/local/bin/horin`;
Uninstall is offered there once it's installed).

```sh
horin today                                         # today's agenda
horin week                                          # the next 7 days
horin next                                          # what the menu bar shows
horin free 1h --days 3                              # free slots of an hour
horin free 1h --all-day                             # ... with all-day events as busy
horin add "Deep work" tomorrow 9:00-11:00 -c Work   # create an event
horin edit Standup --start 9:30                     # move the next "Standup"
horin search dentist --json                         # machine-readable output
```

The command asks the running app to do the work over a local socket (starting it in the
background when needed), because macOS gives Calendar access to horin, not to your terminal.
See [docs/cli.md](docs/cli.md) for every command.
