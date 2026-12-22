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
- Look: minimal, on top of that palette, like the nox site: plain type, hairline borders (`--line`),
  one filled button, no feature cards, glows or scroll effects. The page stays short and links to
  SPEC.md and `docs/cli.md` for the shortcuts, the configuration and the commands.
- The window preview is a mock of the week view drawn in HTML. `script.js` fills in the
  visitor's current week, the now line and the world clocks, and recolors it with the theme
  picked under it (`DARK` / `LIGHT` tables, from `themes/*.toml`). Keep its layout in step with
  the app (`ui/views`, `ui/sidebar.ts`) and the tables with the bundled themes.
- The menu bar mock sits on `wallpaper-light.svg` / `wallpaper-dark.svg`, picked by the page theme
  (`--wallpaper` in `style.css`).
- The version link in the download section is plain HTML; the release workflow bumps it with
  the app version and redeploys the site.
- `llms.txt` (an [llmstxt.org](https://llmstxt.org) index) and `llms-full.txt` (features, MCP,
  CLI, shortcuts and config in plain text), `robots.txt` and `og.png` (the share image, from
  `promo/01-hero.png`) are copied into `dist/` as is. Keep the `llms` files in sync with
  `index.html`, the README and SPEC.md.
