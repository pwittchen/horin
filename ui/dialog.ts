// In-app dialogs: a sheet that drops in below the title bar, over the dimmed window, in
// place of native alerts. Span choices, deletes, discarding changes and app updates use it.

export interface DialogButton<T> {
  label: string;
  value: T;
  /** The default action: the monochrome primary button, focused and chosen with Enter. */
  primary?: boolean;
  /** Set apart on the left, like Don't Save in a macOS alert. */
  leading?: boolean;
  /** Destructive (Delete): drawn in solid red instead of the primary style. */
  danger?: boolean;
}

export interface DialogOptions<T> {
  title: string;
  message: string;
  /** In display order, left to right. */
  buttons: DialogButton<T>[];
  /** What Esc answers. */
  cancel: T;
  /** In the middle of the window instead of below the title bar (update dialogs). */
  centered?: boolean;
}

let queue: Promise<unknown> = Promise.resolve();

/** Shows a dialog and resolves with the chosen button's value; dialogs asked meanwhile wait their turn. */
export function ask<T>(options: DialogOptions<T>): Promise<T> {
  const answer = queue.then(() => show(options));
  queue = answer.catch(() => {});
  return answer;
}

function show<T>({ title, message, buttons, cancel, centered }: DialogOptions<T>): Promise<T> {
  return new Promise((resolve) => {
    const previous = document.activeElement as HTMLElement | null;
    const scrim = document.createElement("div");
    scrim.className = "sheet-scrim";
    scrim.classList.toggle("centered", !!centered);
    const sheet = document.createElement("div");
    sheet.className = "sheet";
    sheet.setAttribute("role", "alertdialog");
    sheet.setAttribute("aria-modal", "true");
    sheet.setAttribute("aria-labelledby", "sheet-title");
    sheet.setAttribute("aria-describedby", "sheet-message");
    sheet.tabIndex = -1;
    const heading = document.createElement("h2");
    heading.id = "sheet-title";
    heading.textContent = title;
    const text = document.createElement("p");
    text.id = "sheet-message";
    text.textContent = message;
    const row = document.createElement("div");
    row.className = "sheet-buttons";
    const elements = buttons.map((b) => {
      const button = document.createElement("button");
      button.type = "button";
      button.className = "sheet-button";
      button.classList.toggle("primary", !!b.primary && !b.danger);
      button.classList.toggle("danger", !!b.danger);
      button.classList.toggle("leading", !!b.leading);
      button.textContent = b.label;
      button.addEventListener("click", () => done(b.value));
      return button;
    });
    row.append(...elements);
    sheet.append(heading, text, row);
    scrim.append(sheet);
    document.body.append(scrim);

    // While open, keys belong to the dialog: Esc cancels, Tab cycles its buttons and app
    // shortcuts handled in the page don't act underneath (Enter / Space press the focused button).
    const onKey = (e: KeyboardEvent) => {
      e.stopPropagation();
      if (e.key === "Escape") {
        e.preventDefault();
        done(cancel);
      } else if (e.key === "Tab") {
        e.preventDefault();
        const i = elements.indexOf(document.activeElement as HTMLButtonElement);
        const next = i < 0 ? 0 : (i + (e.shiftKey ? -1 : 1) + elements.length) % elements.length;
        elements[next]?.focus();
      }
    };
    window.addEventListener("keydown", onKey, true);
    (elements[buttons.findIndex((b) => b.primary)] ?? elements.at(-1) ?? sheet).focus();

    function done(value: T): void {
      window.removeEventListener("keydown", onKey, true);
      scrim.remove();
      previous?.focus?.();
      resolve(value);
    }
  });
}

/** Which events a change to a recurring event applies to (SPEC.md §8.2). */
export function askSpan(verb: string): Promise<"this" | "future" | null> {
  return ask<"this" | "future" | null>({
    title: `${verb} a recurring event`,
    message: `Do you want to ${verb.toLowerCase()} only this event, or this and all following events?`,
    buttons: [
      { label: "Cancel", value: null, leading: true },
      { label: "This and Following Events", value: "future" },
      { label: "This Event", value: "this", primary: true, danger: verb === "Delete" },
    ],
    cancel: null,
  });
}

/** Confirms something that can't be undone; resolves true to go ahead. */
export function confirm(title: string, message: string, action: string, danger = false): Promise<boolean> {
  return ask({
    title,
    message,
    buttons: [
      { label: "Cancel", value: false },
      { label: action, value: true, primary: true, danger },
    ],
    cancel: false,
  });
}

/** Tells something once; resolves when dismissed. */
export function notify(title: string, message: string): Promise<void> {
  return ask({
    title,
    message,
    buttons: [{ label: "OK", value: undefined, primary: true }],
    cancel: undefined,
  });
}
