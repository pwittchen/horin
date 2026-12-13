// The sidebar's calendar list (SPEC.md §5.2): calendars grouped by account, visibility saved in
// config, ⌥-click to show only one, a native context menu, and the side panes' resizable widths.

import { api, message, type Calendar } from "./api";
import { showMenu } from "./context";
import { icons } from "./icons";
import { el, state } from "./state";

export interface SidebarHooks {
  /** Visibility changed: reload the view. */
  changed: () => void;
  toast: (text: string) => void;
}

/** Up and down arrows on a scrolling list's edges, shown only while there's more to see that
 *  way; clicking one scrolls by most of a page. The list's edges fade (`.more-up`,
 *  `.more-down` on the wrapper). Returns the update to call after the list's content changes. */
/** Less than about a row left past a page: scroll to the end instead. */
const SNAP = 32;

export function scrollArrows(scroller: HTMLElement, wrapper: HTMLElement, what: string): () => void {
  const arrow = (dir: "up" | "down") => {
    const b = el("button", `icon-btn scroll-arrow ${dir}`);
    b.type = "button";
    b.tabIndex = -1;
    b.innerHTML = dir === "up" ? icons.chevronUp : icons.chevronDown;
    b.title = dir === "up" ? `More ${what} above` : `More ${what} below`;
    b.setAttribute("aria-label", `Scroll ${what} ${dir}`);
    b.addEventListener("click", () => {
      const page = Math.max(32, scroller.clientHeight - 48);
      const max = scroller.scrollHeight - scroller.clientHeight;
      let top = scroller.scrollTop + (dir === "up" ? -page : page);
      // Never stop a few pixels short of an end: snap when less than a row would be left.
      if (top < SNAP) top = 0;
      else if (top > max - SNAP) top = max;
      const smooth = !matchMedia("(prefers-reduced-motion: reduce)").matches;
      scroller.scrollTo({ top, behavior: smooth ? "smooth" : "auto" });
    });
    return b;
  };
  const up = arrow("up");
  const down = arrow("down");
  wrapper.append(up, down);
  const update = () => {
    const top = scroller.scrollTop;
    // A pixel of slack: fractional scroll positions never quite reach the end.
    const more = { up: top > 1, down: top + scroller.clientHeight < scroller.scrollHeight - 1 };
    wrapper.classList.toggle("more-up", more.up);
    wrapper.classList.toggle("more-down", more.down);
    up.hidden = !more.up;
    down.hidden = !more.down;
  };
  scroller.addEventListener("scroll", update, { passive: true });
  new ResizeObserver(update).observe(scroller);
  // The content changing changes what is left to see, without resizing the list.
  new MutationObserver(update).observe(scroller, { childList: true, subtree: true });
  return update;
}

export class Sidebar {
  private collapsed = new Set<string>();
  /** The visible set before an ⌥-click solo, restored by the next ⌥-click on it. */
  private beforeSolo: { id: string; visible: string[] } | null = null;

  private readonly updateArrows: () => void;

  constructor(
    private readonly root: HTMLElement,
    private readonly hooks: SidebarHooks,
  ) {
    this.updateArrows = root.parentElement ? scrollArrows(root, root.parentElement, "calendars") : () => {};
  }

  render(): void {
    const out: HTMLElement[] = [];
    for (const account of state.accounts) {
      const calendars = account.calendars.filter((c) => !c.excluded);
      if (!calendars.length) continue;
      const head = el("button", "acct-head");
      head.type = "button";
      const open = !this.collapsed.has(account.id);
      head.setAttribute("aria-expanded", String(open));
      head.innerHTML = icons.chevronDown;
      head.prepend(el("span", "", account.title));
      head.addEventListener("click", () => {
        if (open) this.collapsed.add(account.id);
        else this.collapsed.delete(account.id);
        this.render();
      });
      head.addEventListener("contextmenu", (e) => {
        e.preventDefault();
        showMenu([
          { label: "Show All", action: () => void this.setVisible(this.allIds(), this.allIds()) },
          { label: "Hide All in Account", action: () => void this.hideAccount(account.id) },
        ]);
      });
      out.push(head);
      if (!open) continue;
      for (const cal of calendars) out.push(this.row(cal));
    }
    if (!out.length) out.push(el("p", "settings-para", "No calendars."));
    this.root.replaceChildren(...out);
    this.updateArrows();
  }

  private row(cal: Calendar): HTMLElement {
    const row = el("button", "cal-row");
    row.type = "button";
    row.setAttribute("role", "menuitemcheckbox");
    row.setAttribute("aria-checked", String(cal.visible));
    row.style.setProperty("--cal", cal.color);
    row.title = cal.title;
    row.append(el("span", "cal-swatch"), el("span", "cal-name", cal.title));
    if (!cal.writable) {
      const lock = el("span", "cal-lock");
      lock.innerHTML = icons.lock;
      lock.title = "Read-only";
      row.append(lock);
    }
    row.addEventListener("click", (e) => {
      if (e.altKey) void this.solo(cal.id);
      else void this.toggle(cal);
    });
    row.addEventListener("contextmenu", (e) => {
      e.preventDefault();
      showMenu([
        { label: "Show Only This", action: () => void this.setVisible(this.allIds(), [cal.id]) },
        { label: "Show All", action: () => void this.setVisible(this.allIds(), this.allIds()) },
        { label: "Hide All in Account", action: () => void this.hideAccount(cal.account_id) },
        null,
        {
          label: "Set as Default for New Events",
          enabled: cal.writable,
          action: () => void this.setDefault(cal.id),
        },
        { label: "Copy Calendar ID", action: () => void navigator.clipboard.writeText(cal.id) },
      ]);
    });
    return row;
  }

  private allIds(): string[] {
    return state.accounts.flatMap((a) => a.calendars.filter((c) => !c.excluded).map((c) => c.id));
  }

  private visibleIds(): string[] {
    return state.accounts.flatMap((a) => a.calendars.filter((c) => c.visible).map((c) => c.id));
  }

  private async toggle(cal: Calendar): Promise<void> {
    this.beforeSolo = null;
    try {
      await api.setCalendarVisible(cal.id, !cal.visible);
      this.apply(new Set(cal.visible ? this.visibleIds().filter((id) => id !== cal.id) : [...this.visibleIds(), cal.id]));
    } catch (e) {
      this.hooks.toast(message(e));
    }
  }

  /** ⌥-click: show only this calendar; ⌥-click it again to restore the previous set. */
  private async solo(id: string): Promise<void> {
    const back = this.beforeSolo;
    if (back && back.id === id) {
      this.beforeSolo = null;
      await this.setVisible(this.allIds(), back.visible);
      return;
    }
    const previous = back ? back.visible : this.visibleIds();
    await this.setVisible(this.allIds(), [id]);
    this.beforeSolo = { id, visible: previous };
  }

  private async hideAccount(accountId: string): Promise<void> {
    const inAccount = new Set(state.accounts.find((a) => a.id === accountId)?.calendars.filter((c) => !c.excluded).map((c) => c.id));
    await this.setVisible(this.allIds(), this.visibleIds().filter((id) => !inAccount.has(id)));
  }

  private async setVisible(all: string[], visible: string[]): Promise<void> {
    this.beforeSolo = null;
    try {
      await api.setVisibleOnly(all, visible);
      this.apply(new Set(visible));
    } catch (e) {
      this.hooks.toast(message(e));
    }
  }

  private async setDefault(id: string): Promise<void> {
    try {
      await api.setDefaultCalendar(id);
      state.cfg.calendars.default = id;
      this.hooks.toast(`New events go to ${state.calendars.get(id)?.title ?? "this calendar"}`);
    } catch (e) {
      this.hooks.toast(message(e));
    }
  }

  private apply(visible: Set<string>): void {
    const kept = new Set(state.cfg.calendars.hidden.filter((id) => state.calendars.get(id)?.excluded));
    for (const account of state.accounts) for (const c of account.calendars) if (!c.excluded) c.visible = visible.has(c.id);
    state.cfg.calendars.hidden = [...kept, ...this.allIds().filter((id) => !visible.has(id))];
    this.render();
    this.hooks.changed();
  }
}

export interface PaneSize {
  /** The CSS variable on the root that holds the pane's width. */
  variable: string;
  fallback: number;
  min: number;
  max: number;
  /** Which side of the divider the pane is on. */
  side: "left" | "right";
}

export const SIDEBAR_SIZE: PaneSize = { variable: "--sidebar-width", fallback: 232, min: 200, max: 320, side: "left" };
export const DETAILS_SIZE: PaneSize = { variable: "--details-width", fallback: 320, min: 260, max: 480, side: "right" };

/** Drag on the hairline resizes the pane next to it, within its limits; saved on release. */
export function resizable(divider: HTMLElement, pane: PaneSize, save: (width: number) => void): void {
  divider.addEventListener("pointerdown", (e) => {
    if (e.button !== 0) return;
    e.preventDefault();
    const root = document.documentElement;
    const start = e.clientX;
    const width = parseFloat(getComputedStyle(root).getPropertyValue(pane.variable)) || pane.fallback;
    const dir = pane.side === "left" ? 1 : -1;
    let next = width;
    document.body.classList.add("resizing");
    divider.classList.add("dragging");
    const move = (m: PointerEvent) => {
      next = Math.round(Math.max(pane.min, Math.min(pane.max, width + dir * (m.clientX - start))));
      root.style.setProperty(pane.variable, `${next}px`);
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      document.body.classList.remove("resizing");
      divider.classList.remove("dragging");
      if (next !== width) save(next);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  });
}
