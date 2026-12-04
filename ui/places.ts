// Place suggestions under a location field, from Apple Maps through the core (no API key). The list
// looks like a dropdown's; ↑↓ move through it, Enter or a click picks, Esc closes it. Text that
// matches nothing is kept as typed.

import { api, type Place } from "./api";

const DEBOUNCE_MS = 250;
const MIN_CHARS = 3;

/** The text a picked place leaves in the field. */
export function placeText(p: Place): string {
  return p.address ? `${p.name}, ${p.address}` : p.name;
}

/**
 * Adds suggestions to `input`. Attach it before the input's own key handlers: keys it uses while
 * its list is open don't reach them. `picked` runs after a place fills the field.
 */
export function attachPlaces(input: HTMLInputElement, picked: () => void = () => {}): void {
  let list: HTMLUListElement | null = null;
  let places: Place[] = [];
  let highlighted = -1;
  let timer: number | undefined;
  let seq = 0;
  const cache = new Map<string, Place[]>();

  input.autocomplete = "off";
  input.setAttribute("aria-autocomplete", "list");

  const hide = () => {
    seq++;
    window.clearTimeout(timer);
    list?.remove();
    list = null;
    highlighted = -1;
    window.removeEventListener("resize", hide);
    document.removeEventListener("scroll", scrolled, true);
  };
  const scrolled = (e: Event) => {
    if (e.target !== list) hide();
  };

  const highlight = (i: number) => {
    if (!list) return;
    highlighted = i;
    [...list.children].forEach((li, n) => li.setAttribute("aria-selected", String(n === i)));
    if (i >= 0) list.children[i]?.scrollIntoView?.({ block: "nearest" });
  };

  const pick = (i: number) => {
    const p = places[i];
    if (!p) return;
    input.value = placeText(p);
    hide();
    picked();
  };

  const show = (found: Place[]) => {
    places = found;
    if (!found.length || document.activeElement !== input) return hide();
    if (!list) {
      list = document.createElement("ul");
      list.className = "dropdown-list places-list";
      list.setAttribute("role", "listbox");
      // Keep the focus (and the caret) in the field while picking with the mouse.
      list.addEventListener("pointerdown", (e) => e.preventDefault());
      document.body.append(list);
      window.addEventListener("resize", hide);
      document.addEventListener("scroll", scrolled, true);
    }
    list.replaceChildren(
      ...found.map((p, i) => {
        const li = document.createElement("li");
        li.setAttribute("role", "option");
        const name = document.createElement("span");
        name.className = "place-name";
        name.textContent = p.name;
        li.append(name);
        if (p.address) {
          const address = document.createElement("span");
          address.className = "place-address";
          address.textContent = p.address;
          li.append(address);
        }
        li.title = placeText(p);
        li.addEventListener("pointermove", () => highlight(i));
        li.addEventListener("click", () => pick(i));
        return li;
      }),
    );
    place(list);
    highlight(-1);
  };

  /** Below the field (above it if there is no room), as wide as it. */
  const place = (l: HTMLUListElement) => {
    const box = input.getBoundingClientRect();
    l.style.width = `${Math.max(box.width, 260)}px`;
    l.style.left = `${box.left}px`;
    l.style.top = l.style.bottom = "";
    const below = window.innerHeight - box.bottom;
    if (below < Math.min(l.offsetHeight, 240) + 8 && box.top > below) {
      l.style.bottom = `${window.innerHeight - box.top + 4}px`;
      l.style.maxHeight = `${box.top - 12}px`;
    } else {
      l.style.top = `${box.bottom + 4}px`;
      l.style.maxHeight = `${below - 12}px`;
    }
  };

  input.addEventListener("input", () => {
    window.clearTimeout(timer);
    const query = input.value.trim();
    const mine = ++seq;
    if (query.length < MIN_CHARS) return hide();
    const cached = cache.get(query.toLowerCase());
    if (cached) return show(cached);
    timer = window.setTimeout(async () => {
      try {
        const found = await api.searchPlaces(query);
        cache.set(query.toLowerCase(), found);
        if (mine === seq) show(found);
      } catch {
        // Offline or throttled: the field still takes any text.
        if (mine === seq) hide();
      }
    }, DEBOUNCE_MS);
  });

  input.addEventListener("keydown", (e) => {
    if (!list) return;
    const n = places.length;
    const keys: Record<string, () => void> = {
      ArrowDown: () => highlight((highlighted + 1) % n),
      ArrowUp: () => highlight(highlighted <= 0 ? n - 1 : highlighted - 1),
      Escape: hide,
    };
    // Enter picks only a highlighted place; otherwise it does what it does without the list.
    if (e.key === "Enter" && highlighted >= 0 && !e.metaKey && !e.ctrlKey) keys.Enter = () => pick(highlighted);
    const action = keys[e.key];
    if (!action) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    action();
  });

  input.addEventListener("blur", hide);
}
