import { describe, expect, it } from "vitest";
import { maskToken, mcpActive, mcpActivityText, MCP_ACTIVE_MS } from "./mcp";

describe("maskToken", () => {
  it("keeps only the ends of the token", () => {
    const t = "3fa9c1" + "0".repeat(54) + "0b7e";
    const m = maskToken(t);
    expect(m.startsWith("3fa9c1")).toBe(true);
    expect(m.endsWith("0b7e")).toBe(true);
    expect(m).not.toContain("0000");
    expect(maskToken("short")).toBe("•••••");
  });
});

describe("MCP activity", () => {
  const now = 1_000_000_000;
  it("is active only while running and lately used", () => {
    expect(mcpActive({ running: true, last_seen: now - 1000 }, now)).toBe(true);
    expect(mcpActive({ running: true, last_seen: now - MCP_ACTIVE_MS }, now)).toBe(false);
    expect(mcpActive({ running: true, last_seen: null }, now)).toBe(false);
    expect(mcpActive({ running: false, last_seen: now }, now)).toBe(false);
  });

  it("says who and when", () => {
    expect(mcpActivityText({ client: "Claude Code", last_seen: now - 10_000 }, now)).toBe("Claude Code active just now");
    expect(mcpActivityText({ client: null, last_seen: now - 3 * 60_000 }, now)).toBe("A client active 3 min ago");
    expect(mcpActivityText({ client: "Claude Code", last_seen: now - 2 * 3_600_000 }, now)).toBe("Claude Code active 2 h ago");
    expect(mcpActivityText({ client: null, last_seen: null }, now)).toBe("No client has connected yet");
  });
});
