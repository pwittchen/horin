// Line icons: 16px, 1.5px stroke, monochrome (currentColor), as in kayet / zora.

const svg = (body: string, size = 16) =>
  `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${body}</svg>`;

/** A Lucide icon (ISC; 24-unit grid, 2px stroke), drawn at 16px like the others. */
const lucide = (body: string, size = 16) =>
  `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${body}</svg>`;

export const icons = {
  chevronLeft: svg('<path d="M10 3.5 5.5 8l4.5 4.5"/>'),
  chevronRight: svg('<path d="M6 3.5 10.5 8 6 12.5"/>'),
  chevronDown: svg('<path d="M4 6l4 4 4-4"/>'),
  chevronUp: svg('<path d="M4 10l4-4 4 4"/>'),
  reset: svg('<path d="M2.75 8A5.25 5.25 0 1 0 4.3 4.3"/><path d="M3 2.25v2.5h2.5"/>'),
  refresh: svg('<path d="M13.25 8A5.25 5.25 0 1 1 11.7 4.3"/><path d="M13 2.25v2.5h-2.5"/>'),
  command: svg(
    '<path d="M5.5 5.5h5v5h-5z"/><path d="M5.5 5.5V4A1.5 1.5 0 1 0 4 5.5h1.5M10.5 5.5V4A1.5 1.5 0 1 1 12 5.5h-1.5M5.5 10.5V12A1.5 1.5 0 1 1 4 10.5h1.5M10.5 10.5V12a1.5 1.5 0 1 0 1.5-1.5h-1.5"/>',
  ),
  appearance: svg('<circle cx="8" cy="8" r="5.75"/><path d="M8 2.25v11.5A5.75 5.75 0 0 0 8 2.25z" fill="currentColor" stroke="none"/>'),
  sliders: svg(
    '<path d="M2.5 4.5h6M11.5 4.5h2M2.5 11.5h2M7.5 11.5h6"/><circle cx="10" cy="4.5" r="1.5"/><circle cx="6" cy="11.5" r="1.5"/>',
  ),
  sidebar: svg('<rect x="2" y="3" width="12" height="10" rx="2"/><path d="M6 3v10"/>'),
  search: svg('<circle cx="7" cy="7" r="4.25"/><path d="M10.25 10.25 13.5 13.5"/>'),
  compose: svg('<path d="M13 8.5V12a1.5 1.5 0 0 1-1.5 1.5h-7A1.5 1.5 0 0 1 3 12V5a1.5 1.5 0 0 1 1.5-1.5H8"/><path d="M11.6 2.4a1.2 1.2 0 0 1 1.7 1.7L8.5 8.9 6.5 9.5l.6-2z"/>'),
  sidebarRight: svg('<rect x="2" y="3" width="12" height="10" rx="2"/><path d="M10 3v10"/>'),
  eye: svg('<path d="M1.75 8S4 3.75 8 3.75 14.25 8 14.25 8 12 12.25 8 12.25 1.75 8 1.75 8z"/><circle cx="8" cy="8" r="2"/>'),
  eyeOff: svg(
    '<path d="M6.6 3.9A6.4 6.4 0 0 1 8 3.75C12 3.75 14.25 8 14.25 8a10.6 10.6 0 0 1-1.6 2.15M4.3 4.95A10.4 10.4 0 0 0 1.75 8S4 12.25 8 12.25a6.2 6.2 0 0 0 3.2-.9"/><path d="M6.6 6.6a2 2 0 0 0 2.8 2.8"/><path d="M2 2l12 12"/>',
  ),
  lock: svg('<rect x="3.5" y="7" width="9" height="6.5" rx="1.5"/><path d="M5.5 7V5a2.5 2.5 0 0 1 5 0v2"/>'),
  pin: svg('<path d="M8 14s4.5-4.1 4.5-7.5a4.5 4.5 0 0 0-9 0C3.5 9.9 8 14 8 14z"/><circle cx="8" cy="6.5" r="1.5"/>'),
  people: svg(
    '<circle cx="6" cy="5.5" r="2.25"/><path d="M2 13c0-2.2 1.8-3.75 4-3.75S10 10.8 10 13"/><path d="M10.5 3.5a2.25 2.25 0 0 1 0 4.25M11.5 9.4c1.5.4 2.5 1.7 2.5 3.6"/>',
  ),
  bell: svg('<path d="M4 11V7a4 4 0 0 1 8 0v4l1 1.5H3z"/><path d="M6.5 14h3"/>'),
  repeat: svg('<path d="M3 7V6a2 2 0 0 1 2-2h7.5M11 2l2 2-2 2M13 9v1a2 2 0 0 1-2 2H3.5M5 14l-2-2 2-2"/>'),
  link: svg('<path d="M6.5 9.5l3-3M7 4.5l1-1a2.8 2.8 0 0 1 4 4l-1 1M9 11.5l-1 1a2.8 2.8 0 0 1-4-4l1-1"/>'),
  notes: svg('<path d="M3.5 4h9M3.5 7h9M3.5 10h6"/>'),
  video: svg('<rect x="1.75" y="4" width="9" height="8" rx="1.5"/><path d="M10.75 7l3.5-2v6l-3.5-2"/>'),
  calendar: svg('<rect x="2.5" y="3" width="11" height="10.5" rx="2"/><path d="M2.5 6.5h11M5.5 1.75v2.5M10.5 1.75v2.5"/>'),
  sun: svg('<circle cx="8" cy="8" r="2.75"/><path d="M8 1.75v1.5M8 12.75v1.5M1.75 8h1.5M12.75 8h1.5M3.6 3.6l1.05 1.05M11.35 11.35l1.05 1.05M3.6 12.4l1.05-1.05M11.35 4.65l1.05-1.05"/>'),
  moon: svg('<path d="M13.25 9.5A5.5 5.5 0 1 1 6.5 2.75a4.25 4.25 0 0 0 6.75 6.75z"/>'),
  weather: {
    cloud: svg('<path d="M4.75 12.5h6.5a2.75 2.75 0 0 0 .4-5.47 3.75 3.75 0 0 0-7.2.9A2.3 2.3 0 0 0 4.75 12.5z"/>'),
    partly: svg(
      '<path d="M5.5 1.5v1M1.5 5.5h1M2.67 2.67l.7.7M8.33 2.67l-.7.7"/><path d="M3.91 7.09A2.25 2.25 0 1 1 7.74 5.3"/><path d="M6.25 13.5h5.5a2.25 2.25 0 0 0 .3-4.48 3 3 0 0 0-5.8.75 1.87 1.87 0 0 0 0 3.73z"/>',
    ),
    fog: svg('<path d="M3 5h10M2.5 8h11M3 11h10M5 14h6"/>'),
    drizzle: svg('<path d="M4.75 10h6.5a2.5 2.5 0 0 0 .35-4.97 3.5 3.5 0 0 0-6.75.85A2.06 2.06 0 0 0 4.75 10z"/><path d="M6 12.5v.5M10 12.5v.5M8 13.75v.5"/>'),
    rain: svg('<path d="M4.75 10h6.5a2.5 2.5 0 0 0 .35-4.97 3.5 3.5 0 0 0-6.75.85A2.06 2.06 0 0 0 4.75 10z"/><path d="M5.75 12l-.5 2M8.25 12l-.5 2M10.75 12l-.5 2"/>'),
    snow: svg('<path d="M4.75 10h6.5a2.5 2.5 0 0 0 .35-4.97 3.5 3.5 0 0 0-6.75.85A2.06 2.06 0 0 0 4.75 10z"/><path d="M5.5 12.5h.01M8 13.75h.01M10.5 12.5h.01M6.75 14.75h.01M9.25 14.75h.01"/>'),
    storm: svg('<path d="M4.75 10h6.5a2.5 2.5 0 0 0 .35-4.97 3.5 3.5 0 0 0-6.75.85A2.06 2.06 0 0 0 4.75 10z"/><path d="M8.5 10.5 7 12.75h2l-1.5 2.25"/>'),
  },
  clock: svg('<circle cx="8" cy="8" r="5.75"/><path d="M8 5v3l2 1.5"/>'),
  close: svg('<path d="M4 4l8 8M12 4l-8 8"/>'),
  check: svg('<path d="M3.5 8.5 6.5 11.5 12.5 4.5"/>'),
  plus: svg('<path d="M8 3v10M3 8h10"/>'),
  trash: svg('<path d="M3 4.5h10M6.5 4.5V3h3v1.5M4.5 4.5l.5 9h6l.5-9"/>'),
  copy: svg('<rect x="5" y="5" width="8" height="8" rx="1.5"/><path d="M11 5V3.5A1.5 1.5 0 0 0 9.5 2h-5A1.5 1.5 0 0 0 3 3.5v5A1.5 1.5 0 0 0 4.5 10H5"/>'),
  external: svg('<path d="M9 2.5h4.5V7M13.5 2.5 7.5 8.5M11.5 9.5v3a1 1 0 0 1-1 1h-7a1 1 0 0 1-1-1v-7a1 1 0 0 1 1-1h3"/>'),
  free: svg('<circle cx="8" cy="8" r="5.75"/>'),
  // Lucide's sliders-horizontal, as zora's General tab uses.
  general: lucide(
    '<path d="M10 5H3"/><path d="M12 19H3"/><path d="M14 3v4"/><path d="M16 17v4"/><path d="M21 12h-9"/><path d="M21 19h-5"/><path d="M21 5h-7"/><path d="M8 10v4"/><path d="M8 12H3"/>',
  ),
  menubar: svg('<rect x="1.75" y="3" width="12.5" height="10" rx="1.5"/><path d="M1.75 6h12.5M10 4.5h2.5"/>'),
  // Lucide's square-terminal, as zora's Terminal tab uses.
  terminal: lucide('<path d="m7 11 2-2-2-2"/><path d="M11 13h4"/><rect width="18" height="18" x="3" y="3" rx="2" ry="2"/>'),
  download: svg('<path d="M8 2.5v7.5M4.75 6.75 8 10l3.25-3.25M3 13.25h10"/>'),
  plug: svg('<path d="M6 2v3M10 2v3M4.5 5h7v2.5a3.5 3.5 0 0 1-7 0zM8 11v3"/>'),
  account: svg('<circle cx="8" cy="6" r="2.5"/><path d="M3 13.5c.6-2.3 2.6-3.5 5-3.5s4.4 1.2 5 3.5"/>'),
  status: {
    accepted: svg('<path d="M3.5 8.5 6.5 11.5 12.5 4.5"/>', 12),
    declined: svg('<path d="M4 4l8 8M12 4l-8 8"/>', 12),
    tentative: svg('<path d="M6 6a2 2 0 1 1 2.5 1.9c-.4.1-.5.4-.5.8V9.5M8 12v.01"/>', 12),
    pending: svg('<circle cx="4" cy="8" r=".6"/><circle cx="8" cy="8" r=".6"/><circle cx="12" cy="8" r=".6"/>', 12),
  },
};

/** The status glyph of an attendee. */
export function statusIcon(status: string): string {
  switch (status) {
    case "accepted":
      return icons.status.accepted;
    case "declined":
      return icons.status.declined;
    case "tentative":
      return icons.status.tentative;
    default:
      return icons.status.pending;
  }
}
