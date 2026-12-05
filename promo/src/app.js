const THEMES = {
  horin:        { bg: "#0f0f10", "bg-sidebar": "#161618", text: "#ededed", "text-muted": "#8a8a8f", border: "#2a2a2e", accent: "#ff6369" },
  "1984":       { bg: "#0d0f31", "bg-sidebar": "#070825", text: "#f1f1f1", "text-muted": "#7b7f86", border: "#181a1f", accent: "#46bdff" },
  ayu:          { bg: "#10141c", "bg-sidebar": "#0d1017", text: "#bfbdb6", "text-muted": "#5a6378", border: "#1b1f29", accent: "#e6b450" },
  bluloco:      { bg: "#282c34", "bg-sidebar": "#22252a", text: "#abb2bf", "text-muted": "#636d83", border: "#3d434f", accent: "#3691ff" },
  catppuccin:   { bg: "#1e1e2e", "bg-sidebar": "#181825", text: "#cdd6f4", "text-muted": "#9399b2", border: "#313244", accent: "#cba6f7" },
  everforest:   { bg: "#2d353b", "bg-sidebar": "#232a2e", text: "#d3c6aa", "text-muted": "#859289", border: "#3d484d", accent: "#a7c080" },
  flexoki:      { bg: "#100f0f", "bg-sidebar": "#1c1b1a", text: "#cecdc3", "text-muted": "#878580", border: "#282726", accent: "#4385be" },
  github:       { bg: "#0d1117", "bg-sidebar": "#010409", text: "#e6edf3", "text-muted": "#7d8590", border: "#30363d", accent: "#2f81f7" },
  gruvbox:      { bg: "#282828", "bg-sidebar": "#1d2021", text: "#ebdbb2", "text-muted": "#928374", border: "#3c3836", accent: "#83a598" },
  kanagawa:     { bg: "#1f1f28", "bg-sidebar": "#181820", text: "#dcd7ba", "text-muted": "#727169", border: "#2a2a37", accent: "#7fb4ca" },
  modus:        { bg: "#000000", "bg-sidebar": "#1e1e1e", text: "#ffffff", "text-muted": "#989898", border: "#303030", accent: "#2fafff" },
  nord:         { bg: "#2e3440", "bg-sidebar": "#3b4252", text: "#d8dee9", "text-muted": "#7b88a1", border: "#434c5e", accent: "#88c0d0" },
  "rose-pine":  { bg: "#191724", "bg-sidebar": "#1f1d2e", text: "#e0def4", "text-muted": "#908caa", border: "#26233a", accent: "#c4a7e7" },
  solarized:    { bg: "#002b36", "bg-sidebar": "#073642", text: "#839496", "text-muted": "#586e75", border: "#073642", accent: "#268bd2" },
  "tokyo-night":{ bg: "#1a1b26", "bg-sidebar": "#16161e", text: "#c0caf5", "text-muted": "#737aa2", border: "#292e42", accent: "#7aa2f7" },
  vitesse:      { bg: "#121212", "bg-sidebar": "#121212", text: "#dbd7caee", "text-muted": "#959da5", border: "#191919", accent: "#4d9375" },
  white:        { bg: "#000000", "bg-sidebar": "#000000", text: "#ffffff", "text-muted": "#a8a8b1", border: "#1e1d27", accent: "#7d46fc" },
  zenwritten:   { bg: "#191919", "bg-sidebar": "#202020", text: "#bbbbbb", "text-muted": "#6d6d6d", border: "#2c2c2c", accent: "#6099c0" },
};

const LIGHT = {
"1984": { "bg": "#e4e5f5", "bg-sidebar": "#dfe0f0", "text": "#19152c", "text-muted": "#585d74", "border": "#dcddec", "accent": "#ff16b0" },
"ayu": { "bg": "#fcfcfc", "bg-sidebar": "#f8f9fa", "text": "#5c6166", "text-muted": "#828e9f", "border": "#6b7d8f1f", "accent": "#f29718" },
"bluloco": { "bg": "#f9f9f9", "bg-sidebar": "#e8e8e8", "text": "#383a42", "text-muted": "#a0a1a7", "border": "#d5d7d8", "accent": "#0099e1" },
"catppuccin": { "bg": "#eff1f5", "bg-sidebar": "#e6e9ef", "text": "#4c4f69", "text-muted": "#6c6f85", "border": "#ccd0da", "accent": "#8839ef" },
"everforest": { "bg": "#fdf6e3", "bg-sidebar": "#efebd4", "text": "#5c6a72", "text-muted": "#939f91", "border": "#e6e2cc", "accent": "#8da101" },
"flexoki": { "bg": "#fffcf0", "bg-sidebar": "#f2f0e5", "text": "#100f0f", "text-muted": "#6f6e69", "border": "#e6e4d9", "accent": "#205ea6" },
"github": { "bg": "#ffffff", "bg-sidebar": "#f6f8fa", "text": "#1f2328", "text-muted": "#656d76", "border": "#d0d7de", "accent": "#0969da" },
"gruvbox": { "bg": "#fbf1c7", "bg-sidebar": "#ebdbb2", "text": "#3c3836", "text-muted": "#928374", "border": "#d5c4a1", "accent": "#076678" },
"kanagawa": { "bg": "#f2ecbc", "bg-sidebar": "#e5ddb0", "text": "#545464", "text-muted": "#8a8980", "border": "#dcd5ac", "accent": "#6693bf" },
"modus": { "bg": "#ffffff", "bg-sidebar": "#f2f2f2", "text": "#000000", "text-muted": "#595959", "border": "#e0e0e0", "accent": "#0031a9" },
"rose-pine": { "bg": "#faf4ed", "bg-sidebar": "#fffaf3", "text": "#575279", "text-muted": "#797593", "border": "#f2e9e1", "accent": "#907aa9" },
"solarized": { "bg": "#fdf6e3", "bg-sidebar": "#eee8d5", "text": "#657b83", "text-muted": "#93a1a1", "border": "#eee8d5", "accent": "#268bd2" },
"tokyo-night": { "bg": "#e1e2e7", "bg-sidebar": "#e9e9ed", "text": "#3760bf", "text-muted": "#68709a", "border": "#c4c8da", "accent": "#2e7de9" },
"vitesse": { "bg": "#ffffff", "bg-sidebar": "#ffffff", "text": "#393a34", "text-muted": "#6a737d", "border": "#f0f0f0", "accent": "#1c6b48" },
"white": { "bg": "#ffffff", "bg-sidebar": "#ffffff", "text": "#000000", "text-muted": "#6b7a88", "border": "#e7ecf2", "accent": "#004bff" },
"zenwritten": { "bg": "#eeeeee", "bg-sidebar": "#e5e5e5", "text": "#353535", "text-muted": "#8e8e8e", "border": "#d8d8d8", "accent": "#286486" },
};

// Week of Mon 30 Nov – Sun 6 Dec 2026; today is Friday 4 December.
const EVENTS = [
  [0, 9, .5, "Standup", "blue"], [0, 11, 1.5, "Design review", "purple"], [0, 14, 1, "1:1 with Anna", "green"], [0, 16, 1.5, "Write release notes", "orange"],
  [1, 9, .5, "Standup", "blue"], [1, 10, 2, "Focus: MCP bridge", "orange"], [1, 13, 1, "Lunch", "green"], [1, 15, 1, "Interview", "red"],
  [2, 9, .5, "Standup", "blue"], [2, 12, 1, "Lunch with Tom", "green"], [2, 13.5, 1.5, "Sprint planning", "blue"], [2, 16, 1, "Dentist", "orange"],
  [3, 9, .5, "Standup", "blue"], [3, 10.5, 1, "Product sync", "purple"], [3, 16.5, 1.5, "Gym", "green"],
  [4, 9, .5, "Standup", "blue"], [4, 11, 1, "Ship 0.1.2", "red"], [4, 13, 1.25, "Deep work", "orange"], [4, 15, 1, "Design review", "purple"],
  [5, 10, 3, "Kitesurfing", "green"], [6, 11, 1.5, "Brunch", "orange"],
];
const fmt = h => `${String(Math.floor(h)).padStart(2, "0")}:${String(Math.round((h % 1) * 60)).padStart(2, "0")}`;

function win({ theme = "horin", light = false, w = 1100, h = 700, from = 8, to = 19, now = 14.33, extra = [], hot = null, overlay = "" } = {}) {
  const t = light ? LIGHT[theme] : THEMES[theme];
  const vars = Object.entries(t).map(([k, v]) => `--${k}:${v}`).join(";");
  const headH = 44 + 41 + 36;
  const hh = (h - headH) / (to - from);
  const days = ["Mon 30", "Tue 1", "Wed 2", "Thu 3", "Fri 4", "Sat 5", "Sun 6"];
  const mm = [];
  ["M", "T", "W", "T", "F", "S", "S"].forEach(d => mm.push(`<div class="dow">${d}</div>`));
  const cells = [30, ...Array.from({ length: 31 }, (_, i) => i + 1), 1, 2, 3];
  cells.forEach((n, i) => {
    const out = i === 0 || i > 31;
    const cls = ["d", out ? "out" : "", n === 4 && !out ? "today" : (i < 7 ? "week" : "")].join(" ");
    mm.push(`<div class="${cls}">${n}</div>`);
  });
  const evs = [...EVENTS, ...extra].filter(e => !(hot && e === hot.replace));
  const cols = days.map((_, d) => {
    const inner = evs.filter(e => e[0] === d).map(([, s, dur, title, cal, badge]) => {
      const short = dur * hh < 34;
      const isHot = hot && hot.title === title;
      return `<div class="ev ${short ? "short" : ""} ${isHot ? "hot" : ""}" style="--c:var(--cal-${cal});top:${(s - from) * hh + 1}px;height:${dur * hh - 3}px">
        <div class="t">${title}</div><div class="s">${fmt(s)} – ${fmt(s + dur)}</div>${badge ? `<span class="badge">${badge}</span>` : ""}</div>`;
    }).join("");
    const nowLine = d === 4 ? `<div class="now" style="top:${(now - from) * hh}px"></div>` : "";
    return `<div class="col ${d > 4 ? "weekend" : ""}" style="--hh:${hh}px">${inner}${nowLine}</div>`;
  }).join("");
  const gut = Array.from({ length: to - from - 1 }, (_, i) => `<span style="top:${(i + 1) * hh}px">${String(from + i + 1).padStart(2, "0")}:00</span>`).join("");
  return `<div class="win" style="${vars};--w:${w}px;--h:${h}px">
    <aside class="side">
      <div class="lights"><b></b><b></b><b></b></div>
      <div><div class="mm-title">December <span>2026</span></div><div class="mm">${mm.join("")}</div></div>
      <div class="cals">
        <h4>Google</h4>
        <div style="--c:var(--cal-blue)"><i></i>Work</div>
        <div style="--c:var(--cal-purple)"><i></i>Team</div>
        <h4>iCloud</h4>
        <div style="--c:var(--cal-green)"><i></i>Personal</div>
        <div style="--c:var(--cal-orange)"><i></i>Home</div>
        <div style="--c:var(--cal-red)"><i></i>Releases</div>
      </div>
      <div class="clocks"><div><span>Warsaw</span><b>14:20</b></div><div><span>New York</span><b>08:20</b></div><div><span>Tokyo</span><b>22:20</b></div></div>
    </aside>
    <div class="main">
      <div class="tbar"><div class="seg"><span>Day</span><span class="on">Week</span><span>Month</span><span>Year</span></div><span class="tbtn">Today</span><span class="arrow">‹</span><span class="arrow">›</span></div>
      <div class="period">December <span>2026</span></div>
      <div class="heads"><div></div>${days.map((d, i) => { const [a, b] = d.split(" "); return `<div class="${i === 4 ? "today" : ""}">${a} <b>${b}</b></div>`; }).join("")}</div>
      <div class="grid"><div class="gutter">${gut}</div>${cols}</div>
      ${overlay}
    </div>
  </div>`;
}

