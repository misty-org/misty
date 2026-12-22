import { describe, expect, it } from "vitest";
import { isSharedHostTerminalId } from "./mode_sessions";

describe("isSharedHostTerminalId", () => {
  it("accepts shared host PTY prefixes and rejects standalone tui and legacy clients", () => {
    expect(isSharedHostTerminalId("mode-terminal-agent-1")).toBe(true);
    expect(isSharedHostTerminalId("workspace-123")).toBe(true);
    expect(isSharedHostTerminalId("terminal-chat")).toBe(false);
    expect(isSharedHostTerminalId("tui-12345678-1234-4123-8123-123456789abc")).toBe(false);
    expect(isSharedHostTerminalId("other-id")).toBe(false);
  });
});
