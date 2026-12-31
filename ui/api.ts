// Typed bindings for horin's Tauri commands and events (SPEC.md §13).

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type Mode = "system" | "light" | "dark";
export type View = "day" | "week" | "month" | "year";
export type MenubarStyle = "event_and_countdown" | "countdown" | "icon" | "off";
export type Span = "this" | "future";
export type WeatherUnit = "celsius" | "fahrenheit";
export type Access = "not-determined" | "denied" | "restricted" | "write-only" | "granted";

export interface Config {
  app: { show_in_dock: boolean; launch_at_login: boolean; global_shortcut: string; keep_window_alive: boolean; open_events_in: { name: string; url: string } };
  ui: { theme: string; mode: Mode; language: "system" | "en" | "zh-CN"; sidebar_visible: boolean; sidebar_width: number; details_visible: boolean; details_width: number; show_upcoming: boolean; group_upcoming: boolean; upcoming_side: "left" | "right"; calendars_side: "left" | "right"; today_style: "rounded" | "circle"; time_zones: string[]; show_weather: boolean; weather_unit: WeatherUnit | "system"; transparency: boolean; zoom: number; sidebar_text_size: number; calendar_text_size: number; show_shortcuts: boolean };
  view: {
    default_view: View;
    first_day_of_week: "system" | "monday" | "sunday" | "saturday";
    time_format: "12h" | "24h";
    date_format: "system" | "YYYY-MM-DD" | "DD.MM.YYYY" | "DD/MM/YYYY" | "MM/DD/YYYY" | "D MMM YYYY" | "MMM D, YYYY";
    show_weekends: boolean;
    show_week_numbers: boolean;
    show_declined: boolean;
    week_layout: "week" | "centered";
    week_step: "week" | "day";
    expand_all_day: boolean;
    all_day_sort: "title" | "created";
    day_start_hour: number;
    hour_height: number;
    /** Hours the Day and Week views fit in their height (4–24); 0: `hour_height` instead. */
    visible_hours: number;
    /** Calendar color behind timed events, in percent (0–100); 0: none. */
    event_fill: number;
    /** Opacity of past events, in percent (20–100). */
    past_event_opacity: number;
    secondary_timezone: string;
  };
  calendars: {
    hidden: string[];
    excluded: string[];
    default: string;
    busy_all_day: string[];
    /** Left out while there are none. */
    groups?: CalendarGroup[];
  };
  events: { default_duration: number; default_alert: number; snap_minutes: number };
  menubar: {
    style: MenubarStyle;
    calendars: string[];
    max_title_length: number;
    soon_minutes: number;
    lookahead_hours: number;
    today_only: boolean;
    skip_free: boolean;
  };
  mcp: { enabled: boolean; port: number; allow_changes: boolean; calendars: string[] };
  window: { width: number; height: number; x: number; y: number };
  updates: { check_automatically: boolean };
  notifications: { enabled: boolean };
  session: { last_view?: string; last_date?: string; skipped_version?: string; last_seen_version?: string; last_update_check?: number; latest_version?: string };
}

export interface ThemeFile {
  light: Record<string, string>;
  dark: Record<string, string>;
}

/** A named set of calendars that can be shown at once. */
export interface CalendarGroup {
  name: string;
  /** Calendar ids, from any account. */
  calendars: string[];
}

export interface Calendar {
  id: string;
  title: string;
  color: string;
  writable: boolean;
  /** Shown in the sidebar and the views: not hidden there nor turned off in Settings. */
  visible: boolean;
  /** Turned off in Settings → Accounts: left out of the sidebar. */
  excluded: boolean;
  account_id: string;
  account: string;
}

export interface Account {
  id: string;
  title: string;
  kind: string;
  calendars: Calendar[];
}

export interface Participant {
  name: string;
  email: string;
  status: string;
  role: string;
  me: boolean;
}

export interface Repeat {
  freq: "never" | "daily" | "weekdays" | "weekly" | "biweekly" | "monthly" | "yearly";
  until?: number | null;
}

export interface CalEvent {
  id: string;
  external_id: string;
  title: string;
  start: number;
  end: number;
  all_day: boolean;
  calendar_id: string;
  calendar: string;
  color: string;
  writable: boolean;
  location: string;
  url: string;
  notes: string;
  availability: string;
  status: string;
  my_status: string | null;
  organizer: Participant | null;
  attendees: Participant[];
  i_organize: boolean;
  has_guests: boolean;
  recurring: boolean;
  repeat: Repeat | null;
  repeat_summary: string;
  alarms: number[];
  conference: string | null;
  time_zone: string;
  /** When the event was created (ms); 0 when unknown. */
  created: number;
}

/** A place suggested for a location field (name, and its address unless the name is one). */
/** The sidebar's weather (`weather` command): current conditions, or why there are none. */
export type WeatherReport =
  | {
      kind: "current";
      place: string;
      temperature: number;
      high: number | null;
      low: number | null;
      /** WMO weather interpretation code. */
      code: number;
      is_day: boolean;
      unit: WeatherUnit;
    }
  | { kind: "no-location"; denied: boolean }
  | { kind: "failed"; error: string };

/** Whether horin may use the Mac's location (`location_access` command). */
export type LocationAccess = "allowed" | "not-determined" | "denied" | "services-off" | "unknown";

export interface Place {
  name: string;
  address: string;
}

export interface Draft {
  title: string;
  start: number;
  end: number;
  all_day: boolean;
  calendar_id?: string | null;
  location?: string;
  url?: string;
  notes?: string;
  alerts?: number[] | null;
  repeat?: Repeat | null;
  availability?: "busy" | "free" | null;
}

export type Patch = Partial<{
  title: string;
  start: number;
  end: number;
  all_day: boolean;
  calendar_id: string;
  location: string;
  url: string;
  notes: string;
  alerts: number[];
  repeat: Repeat;
  availability: string;
}>;

export interface Block {
  id: string;
  day: number;
  top_min: number;
  height_min: number;
  col: number;
  cols: number;
  span: number;
  continued_before: boolean;
  continued_after: boolean;
}

export interface Bar {
  id: string;
  start_day: number;
  end_day: number;
  row: number;
}

export interface RangeView {
  bounds: number[];
  events: CalEvent[];
  blocks: Block[];
  bars: Bar[];
}

export interface Boot {
  config: Config;
  theme: ThemeFile | null;
  theme_error: string | null;
  appearance: "light" | "dark";
  access: Access;
  version: string;
  today: string;
  time_zone: string;
  /** The Mac's language and region, e.g. "de-DE". */
  locale: string;
  /** horin's folder: "~/.horin" or "~/.config/horin". */
  config_dir: string;
}

export interface AccessInfo {
  access: Access;
  has_calendars: boolean;
}

export interface Next {
  event: CalEvent;
  phase: "soon" | "in-progress" | "upcoming";
  relative: string;
}

export interface PopoverData {
  next: Next | null;
  today: CalEvent[];
  tomorrow: CalEvent[];
  now: number;
}

export interface McpInfo {
  running: boolean;
  port: number;
  url: string;
  error: string | null;
  /** The client that last introduced itself. */
  client: string | null;
  /** When a client last made a request (ms since the epoch). */
  last_seen: number | null;
  /** Only while the server is enabled. */
  token: string | null;
}

export type McpClientKind = "claude_code" | "claude_desktop" | "http";

export interface Activity {
  time: number;
  client: string;
  tool: string;
  summary: string;
}

export type MainRequest =
  | { kind: "event"; id: string }
  | { kind: "date"; date: string }
  | { kind: "new" }
  | { kind: "settings" };

export interface ContextMenuItem {
  id: string | null;
  label?: string;
  enabled?: boolean;
}

export interface ChangelogEntry {
  version: string;
  body: string;
  page: string;
  published_at: string;
}

/** When horin last checked for updates and what it found (`update_status` command). */
export interface UpdateStatus {
  last_checked: number | null;
  /** The newer version that check found, if any. */
  available: string | null;
  /** That version was skipped (Skip This Version). */
  skipped: boolean;
  current: string;
}

export const api = {
  boot: () => invoke<Boot>("boot"),
  takePending: () => invoke<MainRequest[]>("take_pending"),
  accessStatus: () => invoke<AccessInfo>("access_status"),
  requestAccess: () => invoke<Access>("request_access"),
  setCalendarMenu: (enabled: boolean) => invoke<void>("set_calendar_menu", { enabled }),
  listAccounts: () => invoke<Account[]>("list_accounts"),
  setCalendarVisible: (id: string, visible: boolean) => invoke<void>("set_calendar_visible", { id, visible }),
  setCalendarExcluded: (id: string, excluded: boolean) => invoke<void>("set_calendar_excluded", { id, excluded }),
  setVisibleOnly: (all: string[], visible: string[]) => invoke<void>("set_visible_only", { all, visible }),
  saveCalendarGroup: (name: string, calendars: string[]) => invoke<void>("save_calendar_group", { name, calendars }),
  setDefaultCalendar: (id: string) => invoke<void>("set_default_calendar", { id }),
  defaultCalendar: () => invoke<string | null>("default_calendar"),
  eventsInRange: (start: string, days: number) => invoke<RangeView>("events_in_range", { start, days }),
  dayCounts: (start: string, days: number) => invoke<number[]>("day_counts", { start, days }),
  event: (id: string) => invoke<CalEvent | null>("event", { id }),
  createEvent: (draft: Draft) => invoke<CalEvent>("create_event", { draft }),
  updateEvent: (id: string, patch: Patch, span?: Span) => invoke<CalEvent>("update_event", { id, patch, span }),
  deleteEvent: (id: string, span?: Span) => invoke<void>("delete_event", { id, span }),
  undo: () => invoke<string | null>("undo"),
  redo: () => invoke<string | null>("redo"),
  searchEvents: (query: string, seq: number) => invoke<{ seq: number; events: CalEvent[] }>("search_events", { query, seq }),
  refresh: () => invoke<void>("refresh"),
  openUrl: (url: string) => invoke<void>("open_url", { url }),
  join: (url: string) => invoke<void>("join", { url }),
  openLocation: (location: string) => invoke<void>("open_location", { location }),
  searchPlaces: (query: string) => invoke<Place[]>("search_places", { query }),
  openInCalendar: (id: string) => invoke<void>("open_in_calendar", { id }),
  weather: (unit: string) => invoke<WeatherReport>("weather", { unit }),
  locationAccess: (ask: boolean) => invoke<LocationAccess>("location_access", { ask }),
  openSystemSettings: (pane: "privacy" | "location" | "accounts" | "notifications") => invoke<void>("open_system_settings", { pane }),
  getConfig: () => invoke<Config>("get_config"),
  setConfig: (cfg: Config) => invoke<void>("set_config", { cfg }),
  setSession: (view: string, date: string) => invoke<void>("set_session", { view, date }),
  openConfigFile: () => invoke<void>("open_config_file"),
  getTheme: (name: string) => invoke<ThemeFile>("get_theme", { name }),
  listThemes: () => invoke<string[]>("list_themes"),
  systemAppearance: () => invoke<"light" | "dark">("system_appearance"),
  showWindow: () => invoke<void>("show_window"),
  hideWindow: () => invoke<void>("hide_window"),
  showContextMenu: (items: ContextMenuItem[]) => invoke<void>("show_context_menu", { items }),
  menubarData: () => invoke<PopoverData>("menubar_data"),
  menubarResize: (height: number) => invoke<void>("menubar_resize", { height }),
  menubarAction: (action: "open" | "hide" | "quit", request?: MainRequest) =>
    invoke<void>("menubar_action", { action, request: request ?? null }),
  quit: () => invoke<void>("quit"),
  mcpStatus: () => invoke<McpInfo>("mcp_status"),
  mcpRegenerateToken: () => invoke<void>("mcp_regenerate_token"),
  mcpActivity: () => invoke<Activity[]>("mcp_activity"),
  mcpClientConfig: (kind: McpClientKind) => invoke<string>("mcp_client_config", { kind }),
  checkForUpdates: () => invoke<void>("check_for_updates"),
  cliStatus: () => invoke<boolean>("cli_status"),
  installCli: () => invoke<string>("install_cli"),
  uninstallCli: () => invoke<string>("uninstall_cli"),
  answerUpdate: (answer: string) => invoke<void>("answer_update", { answer }),
  getChangelog: () => invoke<ChangelogEntry[]>("get_changelog"),
  markChangelogSeen: (version: string) => invoke<void>("mark_changelog_seen", { version }),
  restartApp: () => invoke<void>("restart_app"),
  updateStatus: () => invoke<UpdateStatus>("update_status"),
  defaultConfig: () => invoke<Config>("default_config"),
  /** "denied": notifications are off for horin in System Settings. */
  testNotification: () => invoke<"sent" | "denied">("test_notification"),
};

/** Listens to a backend event; returns the function that stops listening. */
export function on<T>(event: string, cb: (payload: T) => void): Promise<UnlistenFn> {
  return listen<T>(event, (e) => cb(e.payload));
}

/** Error text from a failed command. */
export function message(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : String(e);
}
