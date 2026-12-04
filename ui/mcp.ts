// The MCP server as the UI shows it: the indicator in the sidebar and Settings → MCP.

import type { McpInfo } from "./api";

/** The token with its middle hidden, e.g. `3fa9c1••••••••0b7e`. */
export function maskToken(t: string): string {
  return t.length <= 10 ? "•".repeat(t.length) : t.slice(0, 6) + "•".repeat(Math.max(4, Math.min(24, t.length - 10))) + t.slice(-4);
}

/** A client made a request this recently: the MCP indicator shows it as active. */
export const MCP_ACTIVE_MS = 5 * 60_000;

export function mcpActive(m: Pick<McpInfo, "running" | "last_seen">, now: number): boolean {
  return m.running && m.last_seen !== null && now - m.last_seen < MCP_ACTIVE_MS;
}

/** "Claude Code active 2 min ago", for tooltips. */
export function mcpActivityText(m: Pick<McpInfo, "client" | "last_seen">, now: number): string {
  if (m.last_seen === null) return "No client has connected yet";
  const minutes = Math.floor(Math.max(0, now - m.last_seen) / 60_000);
  const when = minutes < 1 ? "just now" : minutes < 60 ? `${minutes} min ago` : `${Math.floor(minutes / 60)} h ago`;
  return `${m.client ?? "A client"} active ${when}`;
}
