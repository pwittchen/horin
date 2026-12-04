// Native context menus (SPEC.md §8.4): items are shown by the core, and the picked one comes
// back as a `menu` event with a `ctx:` id.

import { api } from "./api";

export type MenuEntry = { label: string; action: () => void; enabled?: boolean } | null;

let handlers = new Map<string, () => void>();

export function showMenu(entries: MenuEntry[]): void {
  handlers = new Map();
  const items = entries.map((entry, i) => {
    if (!entry) return { id: null };
    const id = `ctx:${i}`;
    handlers.set(id, entry.action);
    return { id, label: entry.label, enabled: entry.enabled ?? true };
  });
  void api.showContextMenu(items);
}

/** Runs the picked item; false when `id` isn't a context menu item. */
export function handleMenu(id: string): boolean {
  if (!id.startsWith("ctx:")) return false;
  handlers.get(id)?.();
  handlers = new Map();
  return true;
}
