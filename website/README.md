# horin website

Static landing page, served and bundled with [Bun](https://bun.sh), in the style of the kayet,
nox and zora sites.

```sh
bun run dev       # dev server with hot reload (http://localhost:3000)
bun run build     # production build into dist/
bun run preview   # build, then serve dist/ (PORT env var, default 3000)
```

- `index.html`, `style.css`, `script.js`: the page. Colors are the app's built-in `horin`
  palette (SPEC.md §9); `theme.js` is the page's System / Light / Dark toggle.
- Look: Linear/shadcn style on top of that palette: hairline borders (`--line`), a faint inset
  highlight on cards, buttons and terminal windows (`--highlight`), solid text colours (no
  gradient text), a soft light and the faint week grid behind the hero, and cards lit under the
  cursor (`script.js`). The hero opens with a "See what's new" pill to the latest release notes;
  every section's title has a small label above it (`.eyebrow`).
- The window preview is a mock of the week view drawn in HTML. `script.js` fills in the
  visitor's current week, the now line and the world clocks, and recolors it with the theme
  picked under it (`DARK` / `LIGHT` tables, from `themes/*.toml`). Keep its layout in step with
  the app (`ui/views`, `ui/sidebar.ts`) and the tables with the bundled themes.
- The version pill in the download section is plain HTML; the release workflow bumps it with
  the app version and redeploys the site.
- `llms.txt` (an [llmstxt.org](https://llmstxt.org) index) and `llms-full.txt` (features, MCP,
  CLI, shortcuts and config in plain text), `robots.txt` and `og.png` (the share image, from
  `promo/01-hero.png`) are copied into `dist/` as is. Keep the `llms` files in sync with
  `index.html`, the README and SPEC.md.
