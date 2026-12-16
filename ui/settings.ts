// Settings (SPEC.md §10): a panel of controls for `~/.horin/config.toml`, each change applied
// right away. Tabs: General, Appearance, Calendar, Menu Bar, MCP, Terminal, Accounts.

import { api, message, type Config, type LocationAccess, type McpClientKind, type McpInfo, type MenubarStyle } from "./api";
import { confirm } from "./dialog";
import { DEFAULT_ALERT_CHOICES } from "./alerts";
import { Dropdown, type DropdownOption } from "./dropdown";
import { icons } from "./icons";
import { el, state, writableCalendars } from "./state";
import { effectiveMode, isLegacyTheme } from "./theme";
import { addDays, formatDay, formatTime, sameDay } from "./time";
import { maskToken, mcpActivityText } from "./mcp";

export interface SettingsCallbacks {
  exit: () => void;
  editFile: () => void;
  /** A control changed: `edit` updates a copy of the config, which is then saved and applied. */
  change: (edit: (cfg: Config) => void) => void;
  checkUpdates: () => void;
  /** Shows a sample event alert through Notification Center. */
  testAlert: () => void;
  /** Location access was just granted: fetch the weather again. */
  locationAllowed: () => void;
  toast: (text: string) => void;
  /** Install / Uninstall Command Line Tool…; settles once it's done (or failed, with a toast). */
  installCli: () => Promise<void>;
  uninstallCli: () => Promise<void>;
}

const TABS: [name: string, icon: string][] = [
  ["General", icons.general],
  ["Appearance", icons.appearance],
  ["Calendar", icons.calendar],
  ["Menu Bar", icons.menubar],
  ["MCP", icons.plug],
  ["Terminal", icons.terminal],
  ["Accounts", icons.account],
];

export const STYLES: [MenubarStyle, string][] = [
  ["event_and_countdown", "Event and countdown"],
  ["countdown", "Countdown"],
  ["icon", "Icon only"],
  ["off", "Off"],
];

interface NumberSpec {
  min: number;
  max: number;
  step: number;
}

/** The sizes of `[ui] zoom`, in percent; `⌘+` / `⌘-` step through them. */
export const ZOOM = { min: 70, max: 160, step: 10 };

/** `[ui] sidebar_text_size` and `calendar_text_size`, in percent. */
const TEXT_SIZES = { min: 80, max: 140, step: 10 };

/** `[view] visible_hours` besides 0 (off). */
export const VISIBLE_HOURS = { min: 4, max: 24 };

function textSizes(): DropdownOption[] {
  return range(TEXT_SIZES.min, TEXT_SIZES.max, TEXT_SIZES.step).map((z) => [String(z), z === 100 ? "100% (default)" : `${z}%`]);
}

/** The quick choices beside the default duration, in minutes. */
const QUICK_DURATIONS = [15, 30, 60];

export class Settings {
  private syncs: (() => void)[] = [];
  private dropdowns: Dropdown[] = [];
  private tab = 0;
  private themes: string[] = [];
  /** Reloads the MCP tab's status in place (keeps the token shown or hidden). */
  private mcpReload: (() => Promise<void>) | null = null;
  /** Reloads the General tab's update status in place. */
  private updatesReload: (() => Promise<void>) | null = null;
  /** The config before anything is changed: what "Reset to default" goes back to. */
  private defaults: Config | null = null;
  /** The panel glides to its new height when the content changes (a tab switch, accounts or
   *  MCP status loading in) instead of jumping, as in zora; it stays centered in the scrim. */
  private readonly panel: HTMLElement;
  private readonly resize = new ResizeObserver(() => this.glide());
  private height: number | null = null;
  private glideAnim: Animation | null = null;

  constructor(
    private readonly root: HTMLElement,
    private readonly body: HTMLElement,
    private readonly cb: SettingsCallbacks,
  ) {
    this.panel = root.querySelector<HTMLElement>(".panel")!;
    root.addEventListener("click", (e) => {
      if (e.target === root) this.cb.exit();
    });
    document.addEventListener("keydown", (e) => {
      if (this.open && e.key === "Escape" && !e.defaultPrevented) {
        e.preventDefault();
        this.cb.exit();
      }
    });
  }

  get open(): boolean {
    return !this.root.hidden;
  }

  hide(): void {
    for (const d of this.dropdowns) d.hide();
    this.root.hidden = true;
    this.resize.disconnect();
    this.glideAnim?.cancel();
    this.glideAnim = null;
    this.height = null;
  }

  /** Opens the panel, on `tab` when given (e.g. "MCP"). `defaults` is the untouched config;
   *  without it no setting offers a reset. */
  show(themes: string[], tab?: string, defaults: Config | null = null): void {
    this.themes = themes;
    this.defaults = defaults;
    if (tab) this.tab = Math.max(0, TABS.findIndex(([n]) => n === tab));
    this.draw();
    this.root.hidden = false;
    this.root.focus();
  }

  /** Brings the controls up to date after the config changed elsewhere. */
  sync(): void {
    if (this.open) for (const s of this.syncs) s();
  }

  /** Redraws the shown tab (the account list or MCP status changed). */
  refresh(tab: string): void {
    if (!this.open || TABS[this.tab][0] !== tab) return;
    if (tab === "MCP" && this.mcpReload) void this.mcpReload();
    else if (tab === "General" && this.updatesReload) void this.updatesReload();
    else this.draw();
  }

  private draw(): void {
    for (const d of this.dropdowns) d.hide();
    this.syncs = [];
    this.dropdowns = [];
    this.mcpReload = null;
    this.updatesReload = null;
    const tabs = el("div", "settings-tabs");
    tabs.setAttribute("role", "tablist");
    TABS.forEach(([name, icon], i) => {
      const t = el("button", "settings-tab");
      t.type = "button";
      t.setAttribute("role", "tab");
      t.setAttribute("aria-selected", String(i === this.tab));
      t.innerHTML = icon;
      t.append(name);
      t.addEventListener("click", () => {
        this.tab = i;
        this.draw();
      });
      tabs.append(t);
    });
    const section = el("div", "settings-section");
    section.append(...this.content(TABS[this.tab][0]));
    this.body.replaceChildren(tabs, section);
    for (const s of this.syncs) s();
    this.resize.disconnect();
    this.resize.observe(section);
  }

  /** Animates the panel from the height it last showed to its natural one. Runs from the
   *  ResizeObserver, after layout and before paint, so the new height never flashes. */
  private glide(): void {
    if (!this.open) return;
    let from = this.height;
    if (this.glideAnim) {
      from = this.panel.getBoundingClientRect().height;
      this.glideAnim.cancel();
      this.glideAnim = null;
    }
    const to = this.panel.getBoundingClientRect().height;
    this.height = to;
    // No glide for the first placement (the panel pops in) or with Reduce Motion on.
    if (from === null || Math.abs(from - to) < 1 || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    const anim = this.panel.animate([{ height: `${from}px` }, { height: `${to}px` }], {
      duration: 240,
      easing: "cubic-bezier(0.2, 0.8, 0.2, 1)",
    });
    anim.onfinish = () => {
      if (this.glideAnim === anim) this.glideAnim = null;
    };
    this.glideAnim = anim;
  }

  private get cfg(): Config {
    return state.cfg;
  }

  private content(tab: string): HTMLElement[] {
    switch (tab) {
      case "General":
        return this.general();
      case "Appearance":
        return this.appearance();
      case "Calendar":
        return this.calendar();
      case "Menu Bar":
        return this.menubar();
      case "MCP":
        return this.mcp();
      case "Terminal":
        return this.terminal();
      default:
        return this.accounts();
    }
  }

  private general(): HTMLElement[] {
    const updates = el("button", "btn small", "Check Now…");
    updates.type = "button";
    updates.title = "Look for a new version of horin now";
    updates.addEventListener("click", () => this.cb.checkUpdates());
    // When horin last checked and what it found, beside the button.
    const status = el("span", "status-line", "…");
    const load = async () => {
      try {
        const s = await api.updateStatus();
        status.className = `status-line ${s.last_checked === null || s.available ? "" : "on"}`;
        status.textContent = updateStatusText(s.last_checked, s.available, state.now);
      } catch (e) {
        status.className = "status-line error";
        status.textContent = message(e);
      }
    };
    this.updatesReload = load;
    void load();
    const updatesBox = el("span", "token-row");
    updatesBox.append(status, updates);
    return [
      this.toggle("Show in Dock", (c) => c.app.show_in_dock, (c, v) => (c.app.show_in_dock = v)),
      this.toggle("Launch at login", (c) => c.app.launch_at_login, (c, v) => (c.app.launch_at_login = v)),
      this.text("Global shortcut", "e.g. Ctrl+Alt+Cmd+C", (c) => c.app.global_shortcut, (c, v) => (c.app.global_shortcut = v)),
      this.toggle(
        "Keep window in memory when hidden",
        (c) => c.app.keep_window_alive,
        (c, v) => (c.app.keep_window_alive = v),
      ),
      this.toggle(
        "Check for updates automatically",
        (c) => c.updates.check_automatically,
        (c, v) => (c.updates.check_automatically = v),
      ),
      settingsRow("Updates", updatesBox),
      this.fileNote(),
    ];
  }

  private appearance(): HTMLElement[] {
    return [
      this.select(
        "Theme",
        ["horin", ...this.themes.filter((t) => t !== "horin")].map((t) => [t, t]),
        (c) => (isLegacyTheme(c.ui.theme) ? "horin" : c.ui.theme),
        (c, theme) => {
          c.ui.mode = effectiveMode(c.ui.theme, c.ui.mode);
          c.ui.theme = theme;
        },
      ),
      this.select(
        "Appearance",
        [
          ["system", "System"],
          ["light", "Light"],
          ["dark", "Dark"],
        ],
        (c) => effectiveMode(c.ui.theme, c.ui.mode),
        (c, v) => (c.ui.mode = v as Config["ui"]["mode"]),
      ),
      this.select(
        "Text size",
        range(ZOOM.min, ZOOM.max, ZOOM.step).map((z) => [String(z), z === 100 ? "100% (default)" : `${z}%`]),
        (c) => String(c.ui.zoom),
        (c, v) => (c.ui.zoom = Number(v)),
      ),
      this.select("Sidebar text size", textSizes(), (c) => String(c.ui.sidebar_text_size), (c, v) => (c.ui.sidebar_text_size = Number(v))),
      this.select("Calendar text size", textSizes(), (c) => String(c.ui.calendar_text_size), (c, v) => (c.ui.calendar_text_size = Number(v))),
      this.toggle("Transparency", (c) => c.ui.transparency, (c, v) => (c.ui.transparency = v)),
      this.toggle("Show sidebar", (c) => c.ui.sidebar_visible, (c, v) => (c.ui.sidebar_visible = v)),
      this.toggle("Show right pane", (c) => c.ui.details_visible, (c, v) => (c.ui.details_visible = v)),
      this.toggle("Show weather in the sidebar", (c) => c.ui.show_weather, (c, v) => (c.ui.show_weather = v)),
      this.locationAccess(),
      this.select(
        "Temperature unit",
        [
          ["system", "System"],
          ["celsius", "Celsius (°C)"],
          ["fahrenheit", "Fahrenheit (°F)"],
        ],
        (c) => c.ui.weather_unit,
        (c, v) => (c.ui.weather_unit = v as Config["ui"]["weather_unit"]),
      ),
      this.select(
        "Calendar list in",
        [
          ["left", "Sidebar"],
          ["right", "Right pane"],
        ],
        (c) => c.ui.calendars_side,
        (c, v) => (c.ui.calendars_side = v as Config["ui"]["calendars_side"]),
      ),
      this.toggle("Show upcoming events", (c) => c.ui.show_upcoming, (c, v) => (c.ui.show_upcoming = v)),
      this.select(
        "Upcoming events in",
        [
          ["left", "Sidebar"],
          ["right", "Right pane"],
        ],
        (c) => c.ui.upcoming_side,
        (c, v) => (c.ui.upcoming_side = v as Config["ui"]["upcoming_side"]),
      ),
      this.toggle(
        "Group upcoming events by day",
        (c) => c.ui.group_upcoming,
        (c, v) => (c.ui.group_upcoming = v),
      ),
      this.toggle("Show useful shortcuts", (c) => c.ui.show_shortcuts, (c, v) => (c.ui.show_shortcuts = v)),
      this.select(
        "Today marker",
        [
          ["rounded", "Rounded square"],
          ["circle", "Circle"],
        ],
        (c) => c.ui.today_style,
        (c, v) => (c.ui.today_style = v as Config["ui"]["today_style"]),
      ),
      this.select(
        "Visible hours",
        [["0", "Off (use hour height)"], ...range(VISIBLE_HOURS.min, VISIBLE_HOURS.max, 1).map((h): DropdownOption => [String(h), `${h} hours`])],
        (c) => String(c.view.visible_hours),
        (c, v) => (c.view.visible_hours = Number(v)),
      ),
      this.hourHeight(),
      this.fileNote(),
    ];
  }

  private calendar(): HTMLElement[] {
    const cals: DropdownOption[] = writableCalendars().map((c) => [c.id, c.title, c.account]);
    const hours: DropdownOption[] = [...Array(24).keys()].map((h) => [String(h), formatTime(new Date(2026, 0, 1, h).getTime())]);
    return [
      this.select(
        "Default view",
        [
          ["day", "Day"],
          ["week", "Week"],
          ["month", "Month"],
          ["year", "Year"],
        ],
        (c) => c.view.default_view,
        (c, v) => (c.view.default_view = v as Config["view"]["default_view"]),
      ),
      this.select(
        "First day of week",
        [
          ["system", "System"],
          ["monday", "Monday"],
          ["sunday", "Sunday"],
          ["saturday", "Saturday"],
        ],
        (c) => c.view.first_day_of_week,
        (c, v) => (c.view.first_day_of_week = v as Config["view"]["first_day_of_week"]),
      ),
      this.select(
        "Time format",
        [
          ["24h", "24-hour (14:00)"],
          ["12h", "AM/PM (2:00 PM)"],
        ],
        (c) => c.view.time_format,
        (c, v) => (c.view.time_format = v as Config["view"]["time_format"]),
      ),
      this.select(
        "Date format",
        [
          ["system", "System"],
          ["YYYY-MM-DD", "YYYY-MM-DD (2026-12-31)"],
          ["DD.MM.YYYY", "DD.MM.YYYY (31.12.2026)"],
          ["DD/MM/YYYY", "DD/MM/YYYY (31/12/2026)"],
          ["MM/DD/YYYY", "MM/DD/YYYY (12/31/2026)"],
          ["D MMM YYYY", "D MMM YYYY (31 Dec 2026)"],
          ["MMM D, YYYY", "MMM D, YYYY (Dec 31, 2026)"],
        ],
        (c) => c.view.date_format,
        (c, v) => (c.view.date_format = v as Config["view"]["date_format"]),
      ),
      this.select(
        "Week view shows",
        [
          ["week", "The calendar week"],
          ["centered", "3 days before and after"],
        ],
        (c) => c.view.week_layout,
        (c, v) => (c.view.week_layout = v as Config["view"]["week_layout"]),
      ),
      this.select(
        "Week view moves by",
        [
          ["week", "A week"],
          ["day", "A day"],
        ],
        (c) => c.view.week_step,
        (c, v) => (c.view.week_step = v as Config["view"]["week_step"]),
      ),
      this.toggle("Always expand the all-day area", (c) => c.view.expand_all_day, (c, v) => (c.view.expand_all_day = v)),
      this.select(
        "Sort all-day events",
        [
          ["title", "Alphabetically"],
          ["created", "By creation date"],
        ],
        (c) => c.view.all_day_sort,
        (c, v) => (c.view.all_day_sort = v as Config["view"]["all_day_sort"]),
      ),
      this.toggle("Show weekends", (c) => c.view.show_weekends, (c, v) => (c.view.show_weekends = v)),
      this.toggle("Show week numbers", (c) => c.view.show_week_numbers, (c, v) => (c.view.show_week_numbers = v)),
      this.toggle("Show declined events", (c) => c.view.show_declined, (c, v) => (c.view.show_declined = v)),
      this.select("Scroll to hour", hours, (c) => String(c.view.day_start_hour), (c, v) => (c.view.day_start_hour = Number(v))),
      this.text(
        "Second time zone",
        "e.g. America/New_York",
        (c) => c.view.secondary_timezone,
        (c, v) => (c.view.secondary_timezone = v),
        (v) => !v || validZone(v),
      ),
      ...(cals.length
        ? [this.select("Default calendar", cals, (c) => c.calendars.default || (cals[0]?.[0] ?? ""), (c, v) => (c.calendars.default = v), false)]
        : []),
      this.duration(),
      this.defaultAlert(),
      this.toggle("Show notifications for event alerts", (c) => c.notifications.enabled, (c, v) => (c.notifications.enabled = v)),
      this.calendarFilter(
        "All-day events block free time",
        (c) => c.calendars.busy_all_day,
        (c, v) => (c.calendars.busy_all_day = v),
        "None",
      ),
      this.select(
        "Snap to",
        [
          ["5", "5 minutes"],
          ["10", "10 minutes"],
          ["15", "15 minutes"],
          ["30", "30 minutes"],
        ],
        (c) => String(c.events.snap_minutes),
        (c, v) => (c.events.snap_minutes = Number(v)),
      ),
    ];
  }

  private menubar(): HTMLElement[] {
    const grid = el("div", "styles-grid");
    grid.setAttribute("role", "radiogroup");
    for (const [style, label] of STYLES) {
      const card = el("button", "style-card");
      card.type = "button";
      card.setAttribute("role", "radio");
      card.append(mockBar(style), el("span", "label", label));
      card.addEventListener("click", () => this.cb.change((c) => (c.menubar.style = style)));
      this.syncs.push(() => card.setAttribute("aria-checked", String(this.cfg.menubar.style === style)));
      grid.append(card);
    }
    return [
      el("div", "settings-heading", "Style"),
      grid,
      el("div", "settings-heading", "Next event"),
      this.number("Title length", { min: 8, max: 60, step: 1 }, (c) => c.menubar.max_title_length, (c, v) => (c.menubar.max_title_length = v)),
      this.number("“Soon” window (min)", { min: 1, max: 120, step: 1 }, (c) => c.menubar.soon_minutes, (c, v) => (c.menubar.soon_minutes = v)),
      this.number("Look ahead (hours)", { min: 1, max: 48, step: 1 }, (c) => c.menubar.lookahead_hours, (c, v) => (c.menubar.lookahead_hours = v)),
      this.toggle("Today only", (c) => c.menubar.today_only, (c, v) => (c.menubar.today_only = v)),
      this.toggle("Skip events marked free", (c) => c.menubar.skip_free, (c, v) => (c.menubar.skip_free = v)),
      this.calendarFilter("Calendars", (c) => c.menubar.calendars, (c, v) => (c.menubar.calendars = v)),
    ];
  }

  private mcp(): HTMLElement[] {
    const status = el("span", "status-line", "…");
    const info = el("div");
    const activity = el("ul", "activity");
    let revealed = false;
    const load = async () => {
      let m: McpInfo;
      try {
        m = await api.mcpStatus();
      } catch (e) {
        status.textContent = message(e);
        return;
      }
      status.className = `status-line ${m.running ? "on" : m.error ? "error" : ""}`;
      status.textContent = m.running ? `Running on ${m.url}${m.error ? ` · ${m.error}` : ""}` : (m.error ?? "Off");
      status.title = m.running ? mcpActivityText(m, state.now) : "";
      info.replaceChildren();
      if (this.cfg.mcp.enabled && m.token) {
        const token = m.token;
        const value = el("code", "token", revealed ? token : maskToken(token));
        const show = button(revealed ? "Hide" : "Show", () => {
          revealed = !revealed;
          value.textContent = revealed ? token : maskToken(token);
          show.textContent = revealed ? "Hide" : "Show";
        });
        const copy = button("Copy", () => void copyText(token, "Token copied", this.cb.toast));
        const regen = button("Regenerate", async () => {
          const ok = await confirm(
            "Regenerate the MCP token?",
            "Clients connected over HTTP stop working until they get the new token. Claude Code and Claude Desktop, set up through horin mcp, pick it up by themselves.",
            "Regenerate",
          );
          if (!ok) return;
          try {
            await api.mcpRegenerateToken();
            this.cb.toast("New MCP token");
            void load();
          } catch (e) {
            this.cb.toast(message(e));
          }
        });
        const tokenBox = el("span", "token-row");
        tokenBox.append(value, show, copy, regen);
        const clients = el("span", "token-row");
        for (const [kind, label, what] of CLIENTS) {
          clients.append(
            button(label, async () => {
              try {
                await copyText(await api.mcpClientConfig(kind), `${what} copied`, this.cb.toast);
              } catch (e) {
                this.cb.toast(message(e));
              }
            }),
          );
        }
        info.append(
          settingsRow("Token", tokenBox),
          settingsRow("Copy client config", clients),
          el(
            "p",
            "settings-para",
            "Claude Code and Claude Desktop run horin mcp, which reads the token from ~/.horin/mcp.json (readable by you only) while horin runs, so their config never holds it. Use HTTP for other clients; that config contains the token, so keep it private.",
          ),
        );
      }
      const items = await api.mcpActivity().catch(() => []);
      activity.replaceChildren(
        ...(items.length
          ? items
              .slice()
              .reverse()
              .map((a) => {
                const li = el("li");
                li.append(el("span", "t", formatTime(a.time)), el("span", "s", `${a.client} · ${a.tool}${a.summary ? ` — ${a.summary}` : ""}`));
                return li;
              })
          : [el("li", "", "No activity yet.")]),
      );
    };
    this.mcpReload = load;
    void load();
    return [
      el(
        "p",
        "settings-para",
        "A local MCP server lets AI clients such as Claude Code read your calendars and, if allowed, create and change events. It listens on 127.0.0.1 only, refuses browsers and needs a token kept in the Keychain.",
      ),
      this.toggle("Enable MCP server", (c) => c.mcp.enabled, (c, v) => (c.mcp.enabled = v)),
      settingsRow("Status", status),
      this.number("Port", { min: 1024, max: 65535, step: 1 }, (c) => c.mcp.port, (c, v) => (c.mcp.port = v)),
      this.toggle("Allow creating and changing events", (c) => c.mcp.allow_changes, (c, v) => (c.mcp.allow_changes = v)),
      this.calendarFilter("Calendars", (c) => c.mcp.calendars, (c, v) => (c.mcp.calendars = v)),
      info,
      el("div", "settings-heading", "Recent activity"),
      activity,
    ];
  }

  /** The horin command (SPEC.md §11.4). Its own tab, apart from MCP: it acts as the user, so
   *  the MCP limits don't apply to it. */
  private terminal(): HTMLElement[] {
    const box = el("span", "token-row");
    const draw = (installed: boolean) => {
      const run = (action: () => Promise<void>) => async () => {
        for (const b of box.querySelectorAll("button")) b.disabled = true;
        await action();
        draw(await api.cliStatus().catch(() => installed));
      };
      box.replaceChildren(
        ...(installed
          ? [el("span", "status-line on", "Installed in /usr/local/bin"), button("Uninstall Command Line Tool…", run(this.cb.uninstallCli))]
          : [button("Install Command Line Tool…", run(this.cb.installCli))]),
      );
    };
    void api.cliStatus().then(draw, () => draw(false));
    return [
      settingsRow("Command line", box),
      el(
        "p",
        "settings-para",
        "The horin command lists, searches, adds, changes and deletes events from Terminal. It acts as you, so the MCP limits don't apply to it, also for AI agents that run Terminal commands. Install it only if you're comfortable with that. MCP clients that start a command instead of connecting over HTTP can use “horin mcp”.",
      ),
    ];
  }

  private accounts(): HTMLElement[] {
    const list = el("ul", "acct-list");
    for (const a of state.accounts) {
      const li = el("li");
      li.append(el("strong", "", a.title), el("span", "note", `  ${a.kind}`));
      const cals = el("ul", "cals");
      for (const c of a.calendars) {
        const row = el("li", c.excluded ? "excluded" : "");
        const dot = el("span", "d-dot");
        row.style.setProperty("--cal", c.color);
        const name = el("span", "cal-title", c.title + (c.writable ? "" : " (read-only)"));
        const eye = el("button", "icon-btn eye");
        eye.type = "button";
        eye.innerHTML = c.excluded ? icons.eyeOff : icons.eye;
        const label = `${c.excluded ? "Show" : "Hide"} ${c.title}`;
        eye.title = label;
        eye.setAttribute("aria-label", label);
        eye.setAttribute("aria-pressed", String(!c.excluded));
        eye.addEventListener("click", () => {
          eye.disabled = true;
          void api.setCalendarExcluded(c.id, !c.excluded).catch((e) => {
            eye.disabled = false;
            this.cb.toast(message(e));
          });
        });
        row.append(dot, name, eye);
        cals.append(row);
      }
      li.append(cals);
      list.append(li);
    }
    if (!state.accounts.length) list.append(el("li", "note", "No accounts. Calendar access may be off."));
    const open = el("button", "btn small", "Open Internet Accounts…");
    open.type = "button";
    open.addEventListener("click", () => void api.openSystemSettings("accounts"));
    const privacy = el("button", "btn small", "Privacy Settings…");
    privacy.type = "button";
    privacy.addEventListener("click", () => void api.openSystemSettings("privacy"));
    const refresh = el("button", "btn small", "Refresh");
    refresh.type = "button";
    refresh.addEventListener("click", () => void api.refresh());
    const buttons = el("div", "form-buttons");
    buttons.style.justifyContent = "flex-start";
    buttons.append(open, privacy, refresh);
    return [
      el(
        "p",
        "settings-para",
        "horin shows the calendars of the accounts set up in System Settings → Internet Accounts. Add or remove accounts there; horin never asks you to sign in.",
      ),
      list,
      buttons,
    ];
  }

  /** The weather's location permission: its state, and a button to ask for it or to open
   *  System Settings where it was turned off. */
  private locationAccess(): HTMLElement {
    const status = el("span", "status-line", "…");
    const btn = el("button", "btn small");
    btn.type = "button";
    btn.hidden = true;
    const box = el("span", "token-row");
    box.append(status, btn);
    const row = settingsRow("Location access", box);
    let shown: LocationAccess | null = null;
    let polling = 0;

    const show = (a: LocationAccess) => {
      if (shown && shown !== "allowed" && a === "allowed") this.cb.locationAllowed();
      shown = a;
      const [text, cls] = LOCATION_TEXT[a];
      status.className = `status-line ${cls}`;
      status.textContent = text;
      btn.hidden = a === "allowed" || a === "unknown";
      btn.textContent = a === "not-determined" ? "Allow…" : "Open Location Settings…";
    };
    const load = async (ask = false) => {
      try {
        show(await api.locationAccess(ask));
      } catch (e) {
        status.className = "status-line error";
        status.textContent = message(e);
      }
    };
    // Watches for the answer to the prompt or a change in System Settings, while the row is
    // on screen, for up to two minutes.
    const watch = () => {
      const run = ++polling;
      const until = Date.now() + 120_000;
      const tick = () => {
        if (run !== polling || !row.isConnected || shown === "allowed" || Date.now() > until) return;
        void load().then(() => setTimeout(tick, 1000));
      };
      setTimeout(tick, 1000);
    };
    btn.addEventListener("click", () => {
      if (shown === "not-determined") void load(true);
      else void api.openSystemSettings("location").catch((e) => this.cb.toast(message(e)));
      watch();
    });
    void load();
    return row;
  }

  /** The hour height, which doesn't apply while a number of visible hours sizes them. */
  private hourHeight(): HTMLElement {
    const row = this.number("Hour height (px)", { min: 32, max: 96, step: 4 }, (c) => c.view.hour_height, (c, v) => (c.view.hour_height = v));
    const input = row.querySelector("input")!;
    this.syncs.push(() => {
      const fitted = this.cfg.view.visible_hours > 0;
      input.disabled = fitted;
      row.classList.toggle("disabled", fitted);
    });
    return row;
  }

  /** The default duration: a field for any length, with quick buttons for the usual ones. */
  private duration(): HTMLElement {
    const row = this.number("Default duration (min)", { min: 5, max: 480, step: 5 }, (c) => c.events.default_duration, (c, v) => (c.events.default_duration = v));
    const quick = el("span", "segmented");
    quick.setAttribute("role", "group");
    quick.setAttribute("aria-label", "Default duration");
    for (const minutes of QUICK_DURATIONS) {
      const b = el("button", "", String(minutes));
      b.type = "button";
      b.title = `${minutes} minutes`;
      b.addEventListener("click", () => this.cb.change((c) => (c.events.default_duration = minutes)));
      this.syncs.push(() => b.setAttribute("aria-pressed", String(this.cfg.events.default_duration === minutes)));
      quick.append(b);
    }
    row.querySelector("input")!.before(quick);
    return row;
  }

  /** The default alert, with a button that shows a sample of it. */
  private defaultAlert(): HTMLElement {
    const row = this.select("Default alert", DEFAULT_ALERT_CHOICES, (c) => String(c.events.default_alert), (c, v) => (c.events.default_alert = Number(v)));
    const test = button("Send Test Alert", () => this.cb.testAlert());
    test.title = "Show a sample notification now, to check that macOS lets horin's alerts through";
    row.querySelector(".settings-control")!.append(test);
    return row;
  }

  // ---- controls ----

  /** A setting's row. With `get` and `set` it has a "Reset to default" button, shown while the
   *  value differs from the default. */
  private row<T>(label: string, control: HTMLElement, get?: (c: Config) => T, set?: (c: Config, v: T) => void): HTMLElement {
    const row = settingsRow(label, control);
    const defaults = this.defaults;
    if (!defaults || !get || !set) return row;
    const reset = el("button", "icon-btn settings-reset");
    reset.type = "button";
    reset.innerHTML = icons.reset;
    reset.title = "Reset to default";
    reset.setAttribute("aria-label", `Reset ${label} to default`);
    reset.addEventListener("click", () => this.cb.change((c) => set(c, structuredClone(get(defaults)))));
    // Hidden, not removed, so the control doesn't move when it comes and goes.
    this.syncs.push(() => {
      const changed = JSON.stringify(get(this.cfg)) !== JSON.stringify(get(defaults));
      reset.style.visibility = changed ? "" : "hidden";
      reset.disabled = !changed;
    });
    control.before(reset);
    return row;
  }

  private fileNote(): HTMLElement {
    const file = el("div", "settings-file");
    const edit = el("button", "settings-link", "Edit as Text File");
    edit.type = "button";
    edit.title = "Open ~/.horin/config.toml in your text editor";
    edit.addEventListener("click", () => this.cb.editFile());
    file.append(el("span", "", "Saved to ~/.horin/config.toml"), edit);
    return file;
  }

  private toggle(label: string, get: (c: Config) => boolean, set: (c: Config, v: boolean) => void): HTMLElement {
    const input = el("input", "settings-switch");
    input.type = "checkbox";
    input.addEventListener("change", () => this.cb.change((c) => set(c, input.checked)));
    this.syncs.push(() => (input.checked = get(this.cfg)));
    return this.row(label, input, get, set);
  }

  /** `resettable = false` for a choice whose default isn't one of the options. */
  private select(label: string, options: DropdownOption[], get: (c: Config) => string, set: (c: Config, v: string) => void, resettable = true): HTMLElement {
    const dd = new Dropdown(options, (v) => this.cb.change((c) => set(c, v)));
    this.dropdowns.push(dd);
    this.syncs.push(() => (dd.value = get(this.cfg)));
    return resettable ? this.row(label, dd.el, get, set) : settingsRow(label, dd.el);
  }

  private number(label: string, spec: NumberSpec, get: (c: Config) => number, set: (c: Config, v: number) => void): HTMLElement {
    const input = el("input");
    input.type = "number";
    input.min = String(spec.min);
    input.max = String(spec.max);
    input.step = String(spec.step);
    input.addEventListener("change", () => {
      const raw = Number(input.value);
      if (!Number.isFinite(raw)) {
        input.value = String(get(this.cfg));
        return;
      }
      const v = Math.min(spec.max, Math.max(spec.min, Math.round(raw / spec.step) * spec.step));
      input.value = String(v);
      this.cb.change((c) => set(c, v));
    });
    this.syncs.push(() => {
      if (document.activeElement !== input) input.value = String(get(this.cfg));
    });
    return this.row(label, input, get, set);
  }

  private text(
    label: string,
    placeholder: string,
    get: (c: Config) => string,
    set: (c: Config, v: string) => void,
    valid: (v: string) => boolean = () => true,
  ): HTMLElement {
    const input = el("input");
    input.type = "text";
    input.placeholder = placeholder;
    input.spellcheck = false;
    input.addEventListener("keydown", (e) => {
      if (e.key === "Enter") input.blur();
    });
    input.addEventListener("change", () => {
      const v = input.value.trim();
      if (!valid(v)) {
        this.cb.toast(`“${v}” isn't valid`);
        input.value = get(this.cfg);
        return;
      }
      this.cb.change((c) => set(c, v));
    });
    this.syncs.push(() => {
      if (document.activeElement !== input) input.value = get(this.cfg);
    });
    return this.row(label, input, get, set);
  }

  /** A multi-choice list of calendars; none chosen means `noneLabel` (by default the visible ones). */
  private calendarFilter(
    label: string,
    get: (c: Config) => string[],
    set: (c: Config, v: string[]) => void,
    noneLabel = "Visible calendars",
  ): HTMLElement {
    const all: DropdownOption[] = [["", noneLabel], ...state.accounts.flatMap((a) => a.calendars.map((c): DropdownOption => [c.id, c.title, a.title]))];
    const dd = new Dropdown(
      all,
      (id) => {
        const cur = get(this.cfg);
        const next = id === "" ? [] : cur.includes(id) ? cur.filter((x) => x !== id) : [...cur, id];
        this.cb.change((c) => set(c, next));
      },
      {
        checked: (id) => (id === "" ? get(this.cfg).length === 0 : get(this.cfg).includes(id)),
        keepOpen: (id) => id !== "",
      },
    );
    this.dropdowns.push(dd);
    this.syncs.push(() => {
      const ids = get(this.cfg);
      dd.el.textContent = ids.length === 0 ? noneLabel : ids.length === 1 ? (state.calendars.get(ids[0])?.title ?? "1 calendar") : `${ids.length} calendars`;
    });
    return this.row(label, dd.el, get, set);
  }
}

function settingsRow(label: string, control: HTMLElement): HTMLElement {
  const row = el("div", "settings-row");
  const box = el("span", "settings-control");
  box.append(control);
  // What the setting does, on hover anywhere over its row.
  const hint = HINTS[label];
  if (hint) row.title = hint;
  row.append(el("label", "", label), box);
  return row;
}

/** Hover explanations of the settings, by the row's label. */
export const HINTS: Record<string, string> = {
  // General
  "Show in Dock": "Show horin's icon in the Dock while it runs.",
  "Launch at login": "Start horin when you log in to your Mac.",
  "Global shortcut": "Shows or hides the horin window from any app. Leave empty to turn it off.",
  "Keep window in memory when hidden":
    "The window opens instantly after you hide it, at the cost of some memory. Off, horin frees the window a while after you hide it.",
  "Check for updates automatically": "Look for a new version shortly after launch and once a day.",
  Updates: "When horin last looked for a new version, and what it found.",
  // Appearance
  Theme: "The color palette. Theme files in ~/.horin/themes appear here too.",
  Appearance: "Light or dark, or follow the Mac's appearance (System).",
  "Text size": "The size of everything in the window. ⌘+ and ⌘− change it too.",
  "Sidebar text size": "Text in the sidebar and the right pane, on top of the overall text size.",
  "Calendar text size": "Text in the calendar (the day, week, month and year views), on top of the overall text size.",
  Transparency: "Let the desktop show through the window: clearly in the side panes, slightly behind the calendar.",
  "Show sidebar": "The pane on the left with the mini month, calendars and time zones (⌘\\).",
  "Show right pane": "The pane on the right with event details, upcoming events and shortcuts (⌘⌥\\).",
  "Show weather in the sidebar": "Current weather where your Mac is, above the time zones. Needs location access.",
  "Location access": "Whether macOS lets horin know where your Mac is, for the weather.",
  "Temperature unit": "How the weather shows temperatures. System follows the Mac's setting.",
  "Calendar list in": "Show the list of calendars in the sidebar or at the top of the right pane.",
  "Show upcoming events": "List the next events while no event is selected.",
  "Upcoming events in": "Show the upcoming events in the right pane or in the sidebar.",
  "Group upcoming events by day": "Put upcoming events under headings such as Today, Tomorrow and Next week.",
  "Show useful shortcuts": "The list of keyboard shortcuts in the right pane, shown while no event is selected.",
  "Today marker": "The shape that marks today's date.",
  "Visible hours": "Fit this many hours into the height of the Day and Week views; the hours grow and shrink with the window. View → Taller Hours (⌘⌥=) and Shorter Hours (⌘⌥−) show one fewer or one more. Off, every hour is as tall as the hour height.",
  "Hour height (px)": "How tall one hour is in the Day and Week views. View → Taller Hours (⌘⌥=) and Shorter Hours (⌘⌥−) change it too. Not used while Visible hours is on.",
  // Calendar
  "Default view": "The view horin opens with the first time. After that it reopens the view you used last.",
  "First day of week": "The day weeks start on. System follows the Mac's region.",
  "Time format": "Show times as 24-hour (14:00) or with AM/PM (2:00 PM).",
  "Date format": "How dates are written, and how date fields read what you type. System follows the Mac's language and region.",
  "Week view shows": "The calendar week, or the chosen day with three days before and after it.",
  "Week view moves by": "How far the arrows and a swipe move the Week view. Hold Shift for the other step.",
  "Always expand the all-day area": "Show every row of all-day events instead of three and “+N more”.",
  "Sort all-day events": "The order of all-day events that start on the same day and last as long.",
  "Show weekends": "Show Saturday and Sunday in the calendar.",
  "Show week numbers": "Show ISO week numbers in the calendar and the mini month.",
  "Show declined events": "Show events you declined, dimmed.",
  "Scroll to hour": "The hour the Day and Week views scroll to when today isn't shown.",
  "Second time zone": "Another time zone's hours beside the time grid, e.g. America/New_York.",
  "Default calendar": "The calendar new events go to.",
  "Default duration (min)": "How long a new event is, unless you drag out its time.",
  "Default alert": "The alert new events get. Send Test Alert shows what one looks like.",
  "Show notifications for event alerts": "Show each event's alerts as macOS notifications when they come due.",
  "All-day events block free time":
    "Finding free time (horin free, or an AI client over MCP) skips all-day events such as birthdays. All-day events in the calendars chosen here, such as holidays or time off, take up their whole day instead.",
  "Snap to": "Dragging and resizing events moves their start and end in steps of this many minutes.",
  // Menu Bar
  "Title length": "Event titles in the menu bar are shortened to this many characters.",
  "“Soon” window (min)": "An event starting within this many minutes is shown in the menu bar even while another one is in progress.",
  "Look ahead (hours)": "How far ahead the menu bar looks for the next event.",
  "Today only": "Only show events of today in the menu bar.",
  "Skip events marked free": "Leave out events whose availability is Free.",
  Calendars: "Which calendars count here. None chosen: the calendars shown in the sidebar (for MCP: all of them).",
  // MCP
  "Enable MCP server": "Run a local server that AI clients such as Claude Code use to read your calendars.",
  Status: "Whether the MCP server runs, and where.",
  Port: "The local port the MCP server listens on (127.0.0.1 only).",
  "Allow creating and changing events": "Let MCP clients create, change and delete events. Off, they can only read.",
  Token: "The secret MCP clients send with each request. Keep it private.",
  "Copy client config": "Copy the setup for an MCP client to the clipboard.",
  // Terminal
  "Command line": "The horin command for Terminal: list, search, add, change and delete events.",
};

function range(from: number, to: number, step: number): number[] {
  const out: number[] = [];
  for (let v = from; v <= to; v += step) out.push(v);
  return out;
}

/** "Up to date · checked today at 14:05", "horin 0.6.0 is available · checked Mon, Dec 7 at
 *  9:00", or "Not checked yet". */
export function updateStatusText(lastChecked: number | null, available: string | null, now: number): string {
  if (lastChecked === null) return "Not checked yet";
  const day = sameDay(lastChecked, now) ? "today" : sameDay(lastChecked, addDays(new Date(now), -1)) ? "yesterday" : formatDay(lastChecked);
  const found = available ? `horin ${available} is available` : "Up to date";
  return `${found} · checked ${day} at ${formatTime(lastChecked)}`;
}

const LOCATION_TEXT: Record<LocationAccess, [text: string, cls: string]> = {
  allowed: ["Allowed", "on"],
  "not-determined": ["Not asked yet", ""],
  denied: ["Off for horin", "error"],
  "services-off": ["Location Services are off", "error"],
  unknown: ["Unknown", ""],
};

const CLIENTS: [kind: McpClientKind, label: string, what: string][] = [
  ["claude_code", "Claude Code", "Claude Code command"],
  ["claude_desktop", "Claude Desktop", "Claude Desktop config"],
  ["http", "HTTP", "HTTP config"],
];

function button(label: string, onClick: () => void): HTMLButtonElement {
  const b = el("button", "btn small", label);
  b.type = "button";
  b.addEventListener("click", onClick);
  return b;
}

async function copyText(text: string, done: string, toast: (t: string) => void): Promise<void> {
  try {
    await navigator.clipboard.writeText(text);
    toast(done);
  } catch (e) {
    toast(message(e));
  }
}

/** A preview of the menu bar item in `style`. */
export function mockBar(style: MenubarStyle): HTMLElement {
  const bar = el("div", "mock-bar");
  if (style === "off") {
    bar.classList.add("off");
    bar.textContent = "No menu bar item";
    return bar;
  }
  bar.innerHTML = icons.calendar;
  if (style === "event_and_countdown") bar.append("Design review · in 12m");
  else if (style === "countdown") bar.append("in 12m");
  return bar;
}

function validZone(zone: string): boolean {
  try {
    new Intl.DateTimeFormat(undefined, { timeZone: zone });
    return true;
  } catch {
    return false;
  }
}
