import { onThemeChange, pageIsDark } from "./theme.js";

const reducedMotion = matchMedia("(prefers-reduced-motion: reduce)").matches;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const $ = (id) => document.getElementById(id);

// ---------------------------------------------------------------------------------------------
// Theme palettes of the window preview: the base tokens of the built-in `horin` palette
// (SPEC.md §9) and of the bundled themes (themes/*.toml). Nord is dark only.
const DARK = {
  horin: { bg: "#0f0f10", side: "#161618", text: "#ededed", muted: "#8a8a8f", border: "#2a2a2e", accent: "#ff6369" },
  "1984": { bg: "#0d0f31", side: "#070825", text: "#f1f1f1", muted: "#7b7f86", border: "#181a1f", accent: "#46bdff" },
  ayu: { bg: "#10141c", side: "#0d1017", text: "#bfbdb6", muted: "#5a6378", border: "#1b1f29", accent: "#e6b450" },
  bluloco: { bg: "#282c34", side: "#22252a", text: "#abb2bf", muted: "#636d83", border: "#3d434f", accent: "#3691ff" },
  catppuccin: { bg: "#1e1e2e", side: "#181825", text: "#cdd6f4", muted: "#9399b2", border: "#313244", accent: "#cba6f7" },
  everforest: { bg: "#2d353b", side: "#232a2e", text: "#d3c6aa", muted: "#859289", border: "#3d484d", accent: "#a7c080" },
  flexoki: { bg: "#100f0f", side: "#1c1b1a", text: "#cecdc3", muted: "#878580", border: "#282726", accent: "#4385be" },
  github: { bg: "#0d1117", side: "#010409", text: "#e6edf3", muted: "#7d8590", border: "#30363d", accent: "#2f81f7" },
  gruvbox: { bg: "#282828", side: "#1d2021", text: "#ebdbb2", muted: "#928374", border: "#3c3836", accent: "#83a598" },
  kanagawa: { bg: "#1f1f28", side: "#181820", text: "#dcd7ba", muted: "#727169", border: "#2a2a37", accent: "#7fb4ca" },
  modus: { bg: "#000000", side: "#1e1e1e", text: "#ffffff", muted: "#989898", border: "#303030", accent: "#2fafff" },
  nord: { bg: "#2e3440", side: "#3b4252", text: "#d8dee9", muted: "#7b88a1", border: "#434c5e", accent: "#88c0d0" },
  "rose-pine": { bg: "#191724", side: "#1f1d2e", text: "#e0def4", muted: "#908caa", border: "#26233a", accent: "#c4a7e7" },
  solarized: { bg: "#002b36", side: "#073642", text: "#839496", muted: "#586e75", border: "#073642", accent: "#268bd2" },
  "tokyo-night": { bg: "#1a1b26", side: "#16161e", text: "#c0caf5", muted: "#737aa2", border: "#292e42", accent: "#7aa2f7" },
  vitesse: { bg: "#121212", side: "#121212", text: "#dbd7ca", muted: "#959da5", border: "#191919", accent: "#4d9375" },
  white: { bg: "#000000", side: "#000000", text: "#ffffff", muted: "#a8a8b1", border: "#1e1d27", accent: "#7d46fc" },
  zenwritten: { bg: "#191919", side: "#202020", text: "#bbbbbb", muted: "#6d6d6d", border: "#2c2c2c", accent: "#6099c0" },
};
const LIGHT = {
  horin: { bg: "#ffffff", side: "#f7f7f8", text: "#171717", muted: "#737373", border: "#ebebeb", accent: "#e5484d" },
  "1984": { bg: "#e4e5f5", side: "#dfe0f0", text: "#19152c", muted: "#585d74", border: "#dcddec", accent: "#ff16b0" },
  ayu: { bg: "#fcfcfc", side: "#f8f9fa", text: "#5c6166", muted: "#828e9f", border: "#e1e5e9", accent: "#f29718" },
  bluloco: { bg: "#f9f9f9", side: "#e8e8e8", text: "#383a42", muted: "#a0a1a7", border: "#d5d7d8", accent: "#0099e1" },
  catppuccin: { bg: "#eff1f5", side: "#e6e9ef", text: "#4c4f69", muted: "#6c6f85", border: "#ccd0da", accent: "#8839ef" },
  everforest: { bg: "#fdf6e3", side: "#efebd4", text: "#5c6a72", muted: "#939f91", border: "#e6e2cc", accent: "#8da101" },
  flexoki: { bg: "#fffcf0", side: "#f2f0e5", text: "#100f0f", muted: "#6f6e69", border: "#e6e4d9", accent: "#205ea6" },
  github: { bg: "#ffffff", side: "#f6f8fa", text: "#1f2328", muted: "#656d76", border: "#d0d7de", accent: "#0969da" },
  gruvbox: { bg: "#fbf1c7", side: "#ebdbb2", text: "#3c3836", muted: "#928374", border: "#d5c4a1", accent: "#076678" },
  kanagawa: { bg: "#f2ecbc", side: "#e5ddb0", text: "#545464", muted: "#8a8980", border: "#dcd5ac", accent: "#6693bf" },
  modus: { bg: "#ffffff", side: "#f2f2f2", text: "#000000", muted: "#595959", border: "#e0e0e0", accent: "#0031a9" },
  "rose-pine": { bg: "#faf4ed", side: "#fffaf3", text: "#575279", muted: "#797593", border: "#f2e9e1", accent: "#907aa9" },
  solarized: { bg: "#fdf6e3", side: "#eee8d5", text: "#657b83", muted: "#93a1a1", border: "#eee8d5", accent: "#268bd2" },
  "tokyo-night": { bg: "#e1e2e7", side: "#e9e9ed", text: "#3760bf", muted: "#68709a", border: "#c4c8da", accent: "#2e7de9" },
  vitesse: { bg: "#ffffff", side: "#ffffff", text: "#393a34", muted: "#6a737d", border: "#f0f0f0", accent: "#1c6b48" },
  white: { bg: "#ffffff", side: "#ffffff", text: "#000000", muted: "#6b7a88", border: "#e7ecf2", accent: "#004bff" },
  zenwritten: { bg: "#eeeeee", side: "#e5e5e5", text: "#353535", muted: "#8e8e8e", border: "#d8d8d8", accent: "#286486" },
};

const win = $("win");
let themeName = "horin";

function applyWinTheme() {
  const dark = pageIsDark() || !LIGHT[themeName];
  const t = dark ? DARK[themeName] : LIGHT[themeName];
  const vars = {
    "--t-bg": t.bg, "--t-side": t.side, "--t-fg": t.text, "--t-muted": t.muted,
    "--t-border": t.border, "--t-accent": t.accent, "--t-alpha": dark ? "28%" : "18%",
  };
  for (const [k, v] of Object.entries(vars)) win.style.setProperty(k, v);
}

const picker = $("theme-picker");
for (const [i, name] of ["horin", ...Object.keys(DARK).filter((n) => n !== "horin")].entries()) {
  if (i === 9) picker.append(document.createElement("br")); // two lines of 9, see .theme-picker
  const chip = document.createElement("button");
  chip.type = "button";
  chip.className = "theme-chip";
  chip.setAttribute("role", "radio");
  chip.setAttribute("aria-checked", String(name === themeName));
  chip.style.setProperty("--a", DARK[name].accent);
  chip.innerHTML = `<i></i>${name}`;
  chip.addEventListener("click", () => {
    themeName = name;
    picker.querySelectorAll(".theme-chip").forEach((c) => c.setAttribute("aria-checked", String(c === chip)));
    applyWinTheme();
  });
  picker.append(chip);
}
onThemeChange(applyWinTheme);

// ---------------------------------------------------------------------------------------------
// The week in the preview is the visitor's current week (Monday first), today highlighted, with
// the now line at the current time and world clocks ticking.
const FROM = 8;
const TO = 19;
const now = new Date();
const today = new Date(now.getFullYear(), now.getMonth(), now.getDate());
const todayIdx = (today.getDay() + 6) % 7;
const monday = new Date(today);
monday.setDate(today.getDate() - todayIdx);
const dayAt = (i) => new Date(monday.getFullYear(), monday.getMonth(), monday.getDate() + i);

const fmt = (h) => `${String(Math.floor(h)).padStart(2, "0")}:${String(Math.round((h % 1) * 60)).padStart(2, "0")}`;
const monthName = (d) => d.toLocaleDateString("en-GB", { month: "long" });

// [day (0 = Monday), start hour, duration in hours, title, calendar, badge]
const EVENTS = [
  [0, 9, 0.5, "Standup", "blue"], [0, 11, 1.5, "Design review", "purple"], [0, 14, 1, "1:1 with Anna", "green"], [0, 16, 1.5, "Write release notes", "orange"],
  [1, 9, 0.5, "Standup", "blue"], [1, 10, 2, "Focus: MCP bridge", "orange"], [1, 13, 1, "Lunch", "green"], [1, 15, 1, "Interview", "red"],
  [2, 9, 0.5, "Standup", "blue"], [2, 12, 1, "Lunch with Tom", "green"], [2, 13.5, 1.5, "Sprint planning", "blue"], [2, 16, 1, "Dentist", "orange"],
  [3, 9, 0.5, "Standup", "blue"], [3, 10.5, 1, "Product sync", "purple"], [3, 14, 1.5, "Write blog post", "green", "added by Claude"], [3, 16.5, 1.5, "Gym", "green"],
  [4, 9, 0.5, "Standup", "blue"], [4, 11, 1, "Ship 0.2.1", "red"], [4, 13, 1.25, "Deep work", "orange"], [4, 15, 1, "Design review", "purple"],
  [5, 10, 3, "Kitesurfing", "green"], [6, 11, 1.5, "Brunch", "orange"],
];

// On narrow screens three days show: today and its neighbours.
const firstShown = Math.min(Math.max(todayIdx - 1, 0), 4);
const far = (i) => (i < firstShown || i > firstShown + 2 ? " far" : "");

function buildWeek() {
  win.style.setProperty("--hours", TO - FROM);

  $("heads").innerHTML = "<div></div>" + Array.from({ length: 7 }, (_, i) => {
    const d = dayAt(i);
    const wd = d.toLocaleDateString("en-GB", { weekday: "short" });
    return `<div class="${i === todayIdx ? "today" : ""}${far(i)}">${wd} <b>${d.getDate()}</b></div>`;
  }).join("");

  const gutter = Array.from({ length: TO - FROM - 1 }, (_, i) =>
    `<span style="top:calc(var(--hh) * ${i + 1})">${String(FROM + i + 1).padStart(2, "0")}:00</span>`).join("");
  const cols = Array.from({ length: 7 }, (_, d) => {
    const evs = EVENTS.filter((e) => e[0] === d).map(([, s, dur, title, cal, badge]) =>
      `<div class="hw-ev${dur < 0.75 ? " short" : ""}" style="--c:var(--cal-${cal});--s:${s - FROM};--d:${dur}">` +
      `<div class="t">${title}</div><div class="s">${fmt(s)} – ${fmt(s + dur)}</div>` +
      `${badge ? `<span class="badge">${badge}</span>` : ""}</div>`).join("");
    const nowLine = d === todayIdx ? '<div class="hw-now" id="now"></div>' : "";
    return `<div class="hw-col${d > 4 ? " weekend" : ""}${d === todayIdx ? " is-today" : ""}${far(d)}">${evs}${nowLine}</div>`;
  }).join("");
  $("grid").innerHTML = `<div class="hw-gutter">${gutter}</div>${cols}`;

  // Mini month of the current month, Monday first, the current week shaded.
  const first = new Date(today.getFullYear(), today.getMonth(), 1);
  const start = new Date(first);
  start.setDate(1 - ((first.getDay() + 6) % 7));
  const cells = ["M", "T", "W", "T", "F", "S", "S"].map((d) => `<div class="dow">${d}</div>`);
  for (let i = 0; i < 42; i++) {
    const d = new Date(start.getFullYear(), start.getMonth(), start.getDate() + i);
    if (i >= 35 && d.getMonth() !== today.getMonth()) break;
    const inWeek = d >= monday && d < dayAt(7);
    const cls = ["d"];
    if (d.getMonth() !== today.getMonth()) cls.push("out");
    if (+d === +today) cls.push("today");
    else if (inWeek) cls.push("week", i % 7 === 0 ? "first" : "", i % 7 === 6 ? "last" : "");
    cells.push(`<div class="${cls.join(" ")}">${d.getDate()}</div>`);
  }
  $("mm").innerHTML = cells.join("");
  $("mm-month").textContent = monthName(today);
  $("mm-year").textContent = today.getFullYear();

  $("grid").addEventListener("click", (e) => {
    const ev = e.target.closest(".hw-ev");
    const was = ev?.classList.contains("sel");
    $("grid").querySelectorAll(".hw-ev.sel").forEach((x) => x.classList.remove("sel"));
    if (ev && !was) ev.classList.add("sel");
  });
}

const CLOCKS = [["Warsaw", "Europe/Warsaw"], ["New York", "America/New_York"], ["Tokyo", "Asia/Tokyo"]];
function tick() {
  const t = new Date();
  const h = t.getHours() + t.getMinutes() / 60;
  const line = $("now");
  line.hidden = h < FROM || h > TO;
  line.style.top = `calc(var(--hh) * ${h - FROM})`;
  $("clocks").innerHTML = CLOCKS.map(([city, tz]) =>
    `<div><span>${city}</span><b>${t.toLocaleTimeString("en-GB", { timeZone: tz, hour: "2-digit", minute: "2-digit" })}</b></div>`).join("");
}

buildWeek();
tick();
setTimeout(() => { tick(); setInterval(tick, 60_000); }, (60 - now.getSeconds()) * 1000);

// ---------------------------------------------------------------------------------------------
// View switcher: Day, Week, Month and Year, by a click on the segment or D / W / M / Y while the
// preview is on screen. Week and day show this week's events; any other week repeats the same
// routine, with a day's events thinned out by a hash of its date so the month and year vary.
const hash = (n) => {
  let h = Math.imul(n ^ 0x9e3779b9, 0x85ebca6b);
  h = Math.imul(h ^ (h >>> 13), 0xc2b2ae35);
  return (h ^ (h >>> 16)) >>> 0;
};
function eventsOn(d) {
  const w = (d.getDay() + 6) % 7;
  const list = EVENTS.filter((e) => e[0] === w);
  if (d >= monday && d < dayAt(7)) return list;
  const seed = d.getFullYear() * 400 + d.getMonth() * 32 + d.getDate();
  const busy = hash(seed >> 3) % 5; // busier and quieter stretches
  return list
    .filter((e, k) => e[3] === "Standup" || hash(seed * 8 + k) % 6 < 1 + busy)
    .map(([day, ...rest]) => [day, ...rest.slice(0, 4)]); // the badge is this week's only
}

// The month view reads like a real month in the app: one or two meetings on most days (the daily
// standup left out), a few all-day bars, and everything before now dimmed.
const ALL_DAY = { "0-1": ["New Year's Day", "red"], "11-24": ["Christmas Eve", "red"], "11-25": ["Christmas Day", "red"], "11-26": ["Boxing Day", "red"], "11-31": ["New Year's Eve", "red"] };
function monthEventsOn(d) {
  const w = (d.getDay() + 6) % 7;
  const seed = d.getFullYear() * 400 + d.getMonth() * 32 + d.getDate();
  const out = [];
  const holiday = ALL_DAY[`${d.getMonth()}-${d.getDate()}`];
  if (holiday) out.push({ title: holiday[0], cal: holiday[1] });
  if (d.getDate() === 18) out.push({ title: "Anna's birthday", cal: "green" });
  const pool = EVENTS.filter((e) => e[0] === w && e[3] !== "Standup");
  const count = holiday ? 0 : w > 4 ? hash(seed) % 2 : [1, 1, 2, 2, 0][hash(seed) % 5];
  const picked = pool.filter((_, k) => hash(seed * 8 + k) % pool.length < count).slice(0, count);
  const nowH = now.getHours() + now.getMinutes() / 60;
  for (const [, s, dur, title, cal] of picked) {
    out.push({ s, title, cal, past: d < today || (sameDate(d, today) && s + dur <= nowH) });
  }
  if (d < today) out.forEach((e) => { e.past = true; });
  return out;
}

const sameDate = (a, b) => +a === +b;
let view = "week";
let monthAnchor = new Date(today.getFullYear(), today.getMonth(), 1);

function buildMonth() {
  const first = new Date(monthAnchor);
  first.setDate(1 - ((first.getDay() + 6) % 7));
  const inMonth = monthAnchor.getMonth() === today.getMonth() && monthAnchor.getFullYear() === today.getFullYear();
  const dows = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
    .map((d, i) => `<div class="${inMonth && i === todayIdx ? "today" : ""}">${d}</div>`).join("");
  const cells = Array.from({ length: 42 }, (_, i) => {
    const d = new Date(first.getFullYear(), first.getMonth(), first.getDate() + i);
    const cls = ["hw-cell"];
    if (i % 7 > 4) cls.push("weekend");
    if (d.getMonth() !== monthAnchor.getMonth()) cls.push("other");
    if (sameDate(d, today)) cls.push("today");
    return `<div class="${cls.join(" ")}" data-i="${i}"><span class="n">${d.getDate()}</span></div>`;
  }).join("");
  $("month").innerHTML = `<div class="hw-mdows">${dows}</div><div class="hw-mgrid">${cells}</div>`;

  // How many chips fit is read once the grid is laid out, as in the app.
  const cellEls = $("month").querySelectorAll(".hw-cell");
  const fit = Math.max(1, Math.floor((cellEls[0].clientHeight - 26) / 20));
  cellEls.forEach((cell, i) => {
    const d = new Date(first.getFullYear(), first.getMonth(), first.getDate() + i);
    const list = monthEventsOn(d);
    const shown = list.length > fit ? fit - 1 : list.length;
    cell.insertAdjacentHTML("beforeend", list.slice(0, shown).map(({ s, title, cal, past }) =>
      `<div class="hw-chip${s == null ? " allday" : ""}${past ? " past" : ""}" style="--c:var(--cal-${cal})">` +
      `${s == null ? "" : `<span class="tm">${fmt(s)}</span>`}<span class="t">${title}</span></div>`).join("") +
      (list.length > shown ? `<span class="hw-more">+${list.length - shown} more</span>` : ""));
  });
}

function buildYear() {
  const year = today.getFullYear();
  const months = Array.from({ length: 12 }, (_, m) => {
    const month = new Date(year, m, 1);
    const first = new Date(month);
    first.setDate(1 - ((month.getDay() + 6) % 7));
    const cells = ["M", "T", "W", "T", "F", "S", "S"].map((d) => `<div class="dow">${d}</div>`);
    for (let i = 0; i < 42; i++) {
      const d = new Date(first.getFullYear(), first.getMonth(), first.getDate() + i);
      if (i % 7 === 0 && i > 0 && d.getMonth() !== m) break; // a week wholly in the next month
      if (d.getMonth() !== m) { cells.push("<div></div>"); continue; }
      const n = eventsOn(d).length;
      const heat = n <= 0 ? 0 : n <= 1 ? 1 : n <= 3 ? 2 : n <= 5 ? 3 : 4;
      const cls = ["d"];
      if (i % 7 > 4) cls.push("weekend");
      if (sameDate(d, today)) cls.push("today");
      cells.push(`<div class="${cls.join(" ")}"${heat ? ` data-heat="${heat}"` : ""} title="${n} ${n === 1 ? "event" : "events"}">${d.getDate()}</div>`);
    }
    const current = m === today.getMonth() ? " current" : "";
    return `<section><button type="button" class="hw-ym-title${current}" data-month="${m}">${monthName(month)}</button><div class="hw-ym-grid">${cells.join("")}</div></section>`;
  }).join("");
  $("year").innerHTML = `<div class="hw-ygrid">${months}</div>`;
}

function setView(next) {
  view = next;
  win.dataset.view = view;
  $("seg").querySelectorAll("button").forEach((b) => b.setAttribute("aria-checked", String(b.dataset.view === view)));
  const shown = view === "month" ? monthAnchor : today;
  $("period").innerHTML = view === "year"
    ? String(today.getFullYear())
    : `${monthName(shown)} <span>${shown.getFullYear()}</span>`;
  if (view === "month") buildMonth();
  if (view === "year") buildYear();
}

$("seg").addEventListener("click", (e) => {
  const b = e.target.closest("button");
  if (!b) return;
  monthAnchor = new Date(today.getFullYear(), today.getMonth(), 1);
  setView(b.dataset.view);
});
$("today-btn").addEventListener("click", () => {
  monthAnchor = new Date(today.getFullYear(), today.getMonth(), 1);
  setView(view);
});
// A month's name in the year view opens that month.
$("year").addEventListener("click", (e) => {
  const title = e.target.closest(".hw-ym-title");
  if (!title) return;
  monthAnchor = new Date(today.getFullYear(), Number(title.dataset.month), 1);
  setView("month");
});
$("month").addEventListener("click", (e) => {
  const chip = e.target.closest(".hw-chip");
  const was = chip?.classList.contains("sel");
  $("month").querySelectorAll(".hw-chip.sel").forEach((x) => x.classList.remove("sel"));
  if (chip && !was) chip.classList.add("sel");
});
// The month grid fits as many chips as its cells hold, so it is redrawn when the window resizes.
let resizeTimer;
addEventListener("resize", () => {
  clearTimeout(resizeTimer);
  resizeTimer = setTimeout(() => { if (view === "month") buildMonth(); }, 150);
});

let previewOnScreen = false;
new IntersectionObserver(([entry]) => { previewOnScreen = entry.isIntersecting; }, { threshold: 0.4 }).observe(win);
const KEYS = { d: "day", w: "week", m: "month", y: "year" };
addEventListener("keydown", (e) => {
  const next = KEYS[e.key.toLowerCase()];
  if (!next || !previewOnScreen || e.metaKey || e.ctrlKey || e.altKey || e.repeat) return;
  if (e.target.closest?.("input, textarea, [contenteditable], dialog")) return;
  monthAnchor = new Date(today.getFullYear(), today.getMonth(), 1);
  setView(next);
});

setView("week");

// Menu bar mock: today's date.
$("mb-clock").innerHTML = `${today.toLocaleDateString("en-GB", { weekday: "short", day: "numeric", month: "short" })}&nbsp; 14:48`;
$("mb-date").textContent = today.toLocaleDateString("en-GB", { weekday: "long", day: "numeric", month: "long" });

// ---------------------------------------------------------------------------------------------
// Install command: a click copies it.
document.querySelectorAll(".install-cmd").forEach((button) => {
  const label = button.ariaLabel;
  let timer;
  button.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(button.querySelector("code").textContent);
    } catch {
      return;
    }
    button.classList.add("copied");
    button.ariaLabel = "Copied";
    clearTimeout(timer);
    timer = setTimeout(() => {
      button.classList.remove("copied");
      button.ariaLabel = label;
    }, 1500);
  });
});

// ---------------------------------------------------------------------------------------------
// Promo video: plays in a modal. The YouTube embed (privacy-enhanced mode) is created on open
// and removed on close, so nothing loads from YouTube until asked and playback stops on close.
const modal = document.querySelector(".video-modal");
if (modal) {
  const frame = modal.querySelector(".video-frame");

  document.querySelectorAll("[data-video]").forEach((link) => {
    link.addEventListener("click", (event) => {
      if (event.metaKey || event.ctrlKey || event.shiftKey || event.button !== 0) return;
      event.preventDefault();
      const iframe = document.createElement("iframe");
      iframe.src = `https://www.youtube-nocookie.com/embed/${link.dataset.video}?autoplay=1&rel=0&playsinline=1`;
      iframe.title = "horin promo video";
      iframe.allow = "autoplay; encrypted-media; picture-in-picture; fullscreen";
      iframe.referrerPolicy = "strict-origin-when-cross-origin";
      frame.replaceChildren(iframe);
      modal.showModal();
    });
  });

  modal.querySelector(".video-close").addEventListener("click", () => modal.close());
  // A click on the backdrop (the dialog itself, outside the frame) closes it.
  modal.addEventListener("click", (event) => {
    if (event.target === modal) modal.close();
  });
  modal.addEventListener("close", () => frame.replaceChildren());
}

// ---------------------------------------------------------------------------------------------
// Scroll reveal, staggered within each section.
document.querySelectorAll("section").forEach((section) => {
  section.querySelectorAll(".reveal").forEach((el, i) => {
    el.style.setProperty("--delay", `${Math.min(i, 6) * 70}ms`);
  });
});

const observer = new IntersectionObserver(
  (entries) => {
    for (const entry of entries) {
      if (entry.isIntersecting) {
        entry.target.classList.add("in");
        entry.target.addEventListener("transitionend", () => entry.target.classList.add("done"), { once: true });
        observer.unobserve(entry.target);
      }
    }
  },
  { threshold: 0.12, rootMargin: "0px 0px -40px 0px" },
);
document.querySelectorAll(".reveal").forEach((el) => observer.observe(el));
observer.observe(document.querySelector(".showcase"));

// ---------------------------------------------------------------------------------------------
// Hero tagline types itself out.
const typed = document.querySelector(".typed");
const caret = document.querySelector(".caret-line");
if (typed && !reducedMotion) {
  const text = typed.dataset.type;
  typed.textContent = "";
  (async () => {
    await sleep(700);
    for (const ch of text) {
      typed.textContent += ch;
      await sleep(55 + Math.random() * 70);
    }
    await sleep(1600);
    caret.style.visibility = "hidden";
  })();
} else {
  caret.style.visibility = "hidden";
}
