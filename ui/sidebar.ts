// The sidebar's calendar list (SPEC.md §5.2): calendars grouped by account, visibility saved in
// config, ⌥-click to show only one, a native context menu, and a resizable width.

import { api, message, type Calendar } from "./api";
import { showMenu } from "./context";
import { icons } from "./icons";
import { el, state } from "./state";

export interface SidebarHooks {
  /** Visibility changed: reload the view. */
  changed: () => void;
  toast: (text: string) => void;
}

export class Sidebar {
  private collapsed = new Set<string>();
  /** The visible set before an ⌥-click solo, restored by the next ⌥-click on it. */
  private beforeSolo: { id: string; visible: string[] } | null = null;

  constructor(
    private readonly root: HTMLElement,
    private readonly hooks: SidebarHooks,
  ) {}

  render(): void {
    const out: HTMLElement[] = [];
    for (const account of state.accounts) {
      if (!account.calendars.length) continue;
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
      for (const cal of account.calendars) out.push(this.row(cal));
    }
    if (!out.length) out.push(el("p", "settings-para", "No calendars."));
    this.root.replaceChildren(...out);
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
    return state.accounts.flatMap((a) => a.calendars.map((c) => c.id));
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
    const inAccount = new Set(state.accounts.find((a) => a.id === accountId)?.calendars.map((c) => c.id));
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
    for (const account of state.accounts) for (const c of account.calendars) c.visible = visible.has(c.id);
    state.cfg.calendars.hidden = this.allIds().filter((id) => !visible.has(id));
    this.render();
    this.hooks.changed();
  }
}

/** Drag on the hairline resizes the sidebar between 200 and 320px; saved on release. */
export function resizable(divider: HTMLElement, save: (width: number) => void): void {
  divider.addEventListener("pointerdown", (e) => {
    if (e.button !== 0) return;
    e.preventDefault();
    const root = document.documentElement;
    const start = e.clientX;
    const width = parseFloat(getComputedStyle(root).getPropertyValue("--sidebar-width")) || 232;
    let next = width;
    document.body.classList.add("resizing");
    const move = (m: PointerEvent) => {
      next = Math.round(Math.max(200, Math.min(320, width + m.clientX - start)));
      root.style.setProperty("--sidebar-width", `${next}px`);
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      document.body.classList.remove("resizing");
      if (next !== width) save(next);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  });
}
