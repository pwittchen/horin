// A row of buttons, one pressed: a horizontal choice like the view switch (Day · Week · Month · Year).

/** A choice: its value, its label and an optional shortcut shown in the tooltip. */
export type Segment = [value: string, label: string, shortcut?: string];

export class Segmented {
  readonly el = document.createElement("div");
  private readonly buttons = new Map<string, HTMLButtonElement>();
  private current = "";

  constructor(segments: Segment[], onChange: (value: string) => void) {
    this.el.className = "segmented";
    this.el.setAttribute("role", "group");
    for (const [value, label, shortcut] of segments) {
      const b = document.createElement("button");
      b.type = "button";
      b.textContent = label;
      if (shortcut) b.title = `${label} (${shortcut})`;
      b.setAttribute("aria-pressed", "false");
      b.addEventListener("click", () => {
        if (value === this.current) return;
        this.value = value;
        onChange(value);
      });
      this.buttons.set(value, b);
      this.el.append(b);
    }
  }

  get value(): string {
    return this.current;
  }

  set value(value: string) {
    this.current = value;
    for (const [v, b] of this.buttons) b.setAttribute("aria-pressed", String(v === value));
  }
}
