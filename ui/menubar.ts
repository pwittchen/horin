// The menu bar popover (SPEC.md §7.3): the next event with Join, the rest of today, tomorrow,
// and Open / New Event / Settings / Quit. A second window, created hidden at startup.

import { api, on, type CalEvent, type Config, type MainRequest, type PopoverData, type ThemeFile } from "./api";
import { icons } from "./icons";
import { setLanguage, setSystemLocale } from "./i18n";
import { el } from "./state";
import { applyThemeColors, clearThemeColors, effectiveMode, onlyVariant, pickSection } from "./theme";
import { applyPrefs, formatTime, relative, setLocale } from "./time";

const root = document.getElementById("mb")!;
let cfg: Config | null = null;
let theme: ThemeFile | null = null;
let appearance: "light" | "dark" = "light";

function applyTheme(): void {
  if (!cfg) return;
  const mode = effectiveMode(cfg.ui.theme, cfg.ui.mode);
  let variant: "light" | "dark" = mode === "system" ? appearance : mode;
  if (theme) {
    variant = onlyVariant(theme) ?? variant;
    const { dark, colors } = pickSection(theme, variant);
    applyThemeColors(colors);
    variant = dark ? "dark" : "light";
  } else clearThemeColors();
  document.documentElement.dataset.theme = variant;
}

function act(action: "open" | "hide" | "quit", request?: MainRequest): void {
  void api.menubarAction(action, request);
}

function row(e: CalEvent): HTMLElement {
  const r = el("div", "mb-row");
  r.style.setProperty("--cal", e.color);
  r.append(el("span", "time", e.all_day ? "all-day" : formatTime(e.start, true)), el("span", "dot"), el("span", "title", e.title || "(No title)"));
  r.title = e.title;
  r.addEventListener("click", () => act("open", { kind: "event", id: e.id }));
  return r;
}

function card(data: PopoverData): HTMLElement {
  const next = data.next!;
  const e = next.event;
  const c = el("div", "mb-card");
  c.style.setProperty("--cal", e.color);
  const rel = el("div", `mb-rel${next.phase === "soon" ? " soon" : ""}`, relative(e.start, e.end, data.now));
  const title = el("div", "mb-title", e.title || "(No title)");
  const time = el("div", "mb-meta", `${formatTime(e.start)} – ${formatTime(e.end)}`);
  const cal = el("div", "mb-meta");
  cal.append(el("span", "d-dot"), e.calendar);
  c.append(rel, title, time, cal);
  if (e.location) c.append(el("div", "mb-meta", e.location));
  if (e.conference) {
    const join = el("button", "btn primary join", "Join");
    join.type = "button";
    join.insertAdjacentHTML("afterbegin", icons.video);
    join.addEventListener("click", (ev) => {
      ev.stopPropagation();
      void api.join(e.conference!);
      act("hide");
    });
    c.append(join);
  }
  c.addEventListener("click", () => act("open", { kind: "event", id: e.id }));
  return c;
}

function footer(): HTMLElement {
  const foot = el("div", "mb-foot");
  const item = (label: string, key: string, run: () => void) => {
    const b = el("button");
    b.type = "button";
    b.append(el("span", "", label), el("kbd", "", key));
    b.addEventListener("click", run);
    foot.append(b);
  };
  item("Open horin", "⌘O", () => act("open"));
  item("New Event…", "⌘N", () => act("open", { kind: "new" }));
  item("Settings…", "⌘,", () => act("open", { kind: "settings" }));
  item("Quit", "⌘Q", () => act("quit"));
  return foot;
}

let seq = 0;
async function load(): Promise<void> {
  const mine = ++seq;
  let data: PopoverData;
  try {
    data = await api.menubarData();
  } catch (e) {
    if (mine !== seq) return;
    root.replaceChildren(el("div", "mb-empty", String(e)), footer());
    fit();
    return;
  }
  if (mine !== seq) return;
  const parts: HTMLElement[] = [];
  if (data.next) parts.push(card(data));
  parts.push(el("div", "mb-heading", data.next ? "Rest of today" : "Today"));
  if (data.today.length) parts.push(...data.today.map(row));
  else parts.push(el("div", "mb-empty", data.next ? "Nothing else today" : "Nothing left today"));
  if (data.tomorrow.length) {
    parts.push(el("div", "mb-heading", "Tomorrow"));
    parts.push(...data.tomorrow.map(row));
  }
  parts.push(footer());
  root.replaceChildren(...parts);
  fit();
}

function fit(): void {
  requestAnimationFrame(() => void api.menubarResize(Math.ceil(root.getBoundingClientRect().height)));
}

document.addEventListener("keydown", (e) => {
  const meta = e.metaKey || e.ctrlKey;
  if (e.key === "Escape") act("hide");
  else if (meta && e.key === "o") act("open");
  else if (meta && e.key === "n") act("open", { kind: "new" });
  else if (meta && e.key === ",") act("open", { kind: "settings" });
  else if (meta && e.key === "q") act("quit");
  else return;
  e.preventDefault();
});

async function start(): Promise<void> {
  const b = await api.boot();
  cfg = b.config;
  theme = b.theme;
  appearance = b.appearance;
  setLocale(b.locale);
  setSystemLocale(b.locale);
  setLanguage(cfg.ui.language);
  applyPrefs(cfg);
  applyTheme();
  await load();
  await Promise.all([
    on("menubar://opened", () => {
      root.focus();
      void load();
    }),
    on("menubar://changed", () => void load()),
    on("clock://minute", () => void load()),
    on<Config>("config://changed", async (next) => {
      const themeChanged = next.ui.theme !== cfg?.ui.theme;
      cfg = next;
      setLanguage(next.ui.language);
      applyPrefs(next);
      if (themeChanged) theme = next.ui.theme === "horin" ? null : await api.getTheme(next.ui.theme).catch(() => null);
      applyTheme();
      void load();
    }),
    on<"light" | "dark">("theme://changed", (a) => {
      appearance = a;
      applyTheme();
    }),
  ]);
}

void start();
