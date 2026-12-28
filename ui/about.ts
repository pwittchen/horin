// About and What's New (SPEC.md §12, as in kayet): the logo, version, tagline and links in a
// floating panel; the GitHub release notes in another, once after an update and on demand.

import { api, type ChangelogEntry } from "./api";
import { el } from "./state";
import { dateInput, parseIsoDate } from "./time";

export const RELEASES_PAGE = "https://github.com/pwittchen/horin/releases";

const WEBSITE = "https://wittchen.io/p/horin/";

const SOURCE_CODE = "https://github.com/pwittchen/horin";

export interface AboutCallbacks {
  changelog: () => void;
  checkUpdates: () => void;
}

/** A floating panel that closes with Esc, its close button or a click on the scrim. */
export class Panel {
  constructor(
    protected readonly root: HTMLElement,
    protected readonly body: HTMLElement,
    close: HTMLElement,
  ) {
    root.addEventListener("click", (e) => {
      if (e.target === root) this.hide();
    });
    close.addEventListener("click", () => this.hide());
    document.addEventListener("keydown", (e) => {
      if (this.open && e.key === "Escape" && !e.defaultPrevented) {
        e.preventDefault();
        this.hide();
      }
    });
    body.addEventListener("click", (e) => {
      const a = (e.target as HTMLElement).closest("a");
      if (!a) return;
      // An unhandled href would navigate the app's web view itself.
      e.preventDefault();
      const href = a.getAttribute("href") ?? "";
      if (a.dataset.action) this.action(a.dataset.action);
      else if (/^(https?:|mailto:)/i.test(href)) void api.openUrl(href);
    });
  }

  get open(): boolean {
    return !this.root.hidden;
  }

  hide(): void {
    this.root.hidden = true;
  }

  protected reveal(): void {
    this.root.hidden = false;
    this.root.focus();
  }

  protected action(_name: string): void {}
}

export class About extends Panel {
  constructor(
    root: HTMLElement,
    body: HTMLElement,
    close: HTMLElement,
    private readonly cb: AboutCallbacks,
  ) {
    super(root, body, close);
  }

  show(version: string): void {
    const icon = el("img", "about-icon");
    icon.src = "/logo.png";
    icon.alt = "";
    const actions = el("p", "about-links");
    actions.append(link("Check for Updates…", "#", "checkUpdates"));
    const source = el("p", "about-links");
    source.append(link("wittchen.io/p/horin", WEBSITE), dot(), link("source code", SOURCE_CODE));
    const author = el("p", "about-links");
    author.append("made by Piotr Wittchen", dot(), link("wittchen.io", "https://wittchen.io"));
    this.body.replaceChildren(
      icon,
      el("h3", "about-name", "horin"),
      el("p", "about-version", version ? `version ${version}` : ""),
      actions,
      el("p", "about-tagline", "Time, on your terms."),
      source,
      author,
    );
    this.reveal();
  }

  protected override action(name: string): void {
    if (name === "changelog") this.cb.changelog();
    else if (name === "checkUpdates") this.cb.checkUpdates();
  }
}

export class WhatsNew extends Panel {
  private seq = 0;

  async show(focusVersion?: string): Promise<void> {
    const seq = ++this.seq;
    this.reveal();
    this.body.replaceChildren(el("p", "d-muted", "Loading…"));
    let entries: ChangelogEntry[] = [];
    try {
      entries = await api.getChangelog();
    } catch {
      /* falls through to the notice */
    }
    if (seq !== this.seq) return;
    if (!entries.length) {
      const p = el("p");
      p.append("The release notes couldn't be loaded. ", link("View the releases on GitHub", RELEASES_PAGE));
      this.body.replaceChildren(p);
      return;
    }
    this.body.replaceChildren(
      ...entries.map((entry) => {
        const s = el("section");
        s.dataset.version = entry.version;
        s.append(el("h3", "", entry.version), el("div", "date", dateInput(parseIsoDate(entry.published_at.slice(0, 10)) ?? new Date(entry.published_at))));
        if (entry.body.trim()) s.append(renderMarkdown(entry.body));
        else s.append(link("View this release on GitHub", entry.page));
        return s;
      }),
    );
    if (focusVersion) this.body.querySelector(`[data-version="${CSS.escape(focusVersion)}"]`)?.scrollIntoView();
  }
}

/** Version comparison for "show What's New once after an update". */
export function isNewerVersion(candidate: string, current: string): boolean {
  const parse = (v: string) => {
    const p = v.trim().replace(/^v/, "").split(".");
    return p.length === 3 && p.every((x) => /^\d+$/.test(x)) ? p.map(Number) : null;
  };
  const a = parse(candidate);
  const b = parse(current);
  if (!a || !b) return candidate !== current;
  for (let i = 0; i < 3; i++) if (a[i] !== b[i]) return a[i] > b[i];
  return false;
}

/** `seed` on first run, `show` once after an upgrade, `none` when seen (as in kayet). */
export function changelogStartupAction(lastSeen: string | null | undefined, current: string): "show" | "seed" | "none" {
  if (!lastSeen) return "seed";
  if (lastSeen === current) return "none";
  return isNewerVersion(current, lastSeen) ? "show" : "seed";
}

/**
 * A small, safe Markdown renderer for release notes: headings, lists, paragraphs, **bold**,
 * `code` and links. Builds DOM nodes, never HTML strings.
 */
export function renderMarkdown(md: string): HTMLElement {
  const root = el("div");
  let list: HTMLElement | null = null;
  let para: string[] = [];
  const flush = () => {
    if (para.length) {
      const p = el("p");
      inline(p, para.join(" "));
      root.append(p);
    }
    para = [];
  };
  for (const raw of md.replace(/\r\n/g, "\n").split("\n")) {
    const line = raw.trimEnd();
    const heading = /^(#{1,6})\s+(.*)$/.exec(line);
    const item = /^\s*[-*+]\s+(.*)$/.exec(line);
    if (heading) {
      flush();
      list = null;
      const h = el("h4");
      inline(h, heading[2]);
      root.append(h);
    } else if (item) {
      flush();
      if (!list) {
        list = el("ul");
        root.append(list);
      }
      const li = el("li");
      inline(li, item[1]);
      list.append(li);
    } else if (!line.trim()) {
      flush();
      list = null;
    } else {
      list = null;
      para.push(line.trim());
    }
  }
  flush();
  return root;
}

function inline(parent: HTMLElement, text: string): void {
  const re = /\*\*([^*]+)\*\*|`([^`]+)`|\[([^\]]+)\]\(([^)\s]+)\)|(https?:\/\/[^\s)]+)/g;
  let last = 0;
  for (const m of text.matchAll(re)) {
    parent.append(text.slice(last, m.index));
    if (m[1]) parent.append(el("strong", "", m[1]));
    else if (m[2]) parent.append(el("code", "", m[2]));
    else if (m[3]) parent.append(link(m[3], m[4]));
    else parent.append(link(m[5], m[5]));
    last = m.index! + m[0].length;
  }
  parent.append(text.slice(last));
}

function link(text: string, href: string, action?: string): HTMLAnchorElement {
  const a = el("a", "", text);
  a.href = href;
  if (action) a.dataset.action = action;
  return a;
}

function dot(): HTMLElement {
  const s = el("span", "", "·");
  s.setAttribute("aria-hidden", "true");
  return s;
}
