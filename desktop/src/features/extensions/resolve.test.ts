import { describe, expect, it } from "vitest";
import { resolveEnabledConnectionIds, resolveEnabledExtensionIds } from "./resolve";

describe("extension enforcement resolver", () => {
  it("defaults connected apps with no saved binding to enabled", () => {
    const ids = resolveEnabledConnectionIds({
      connections: [{ id: "conn-1", url: "https://mcp.linear.app/mcp" }],
      bindings: {},
      engineId: "claude",
    });
    expect(ids).toEqual(["conn-1"]);
  });

  it("blocks a connected app when disabled for the chosen engine", () => {
    const bindings = {
      "remote:linear": { engines: ["claude"], bots: [] },
      "remote:notion": { engines: ["claude", "codex"], bots: [] },
    };
    const connections = [
      { id: "conn-linear", url: "https://mcp.linear.app/mcp" },
      { id: "conn-notion", url: "https://mcp.notion.com/mcp" },
    ];

    expect(resolveEnabledConnectionIds({ connections, bindings, engineId: "claude" })).toEqual([
      "conn-linear",
      "conn-notion",
    ]);
    expect(resolveEnabledConnectionIds({ connections, bindings, engineId: "codex" })).toEqual([
      "conn-notion",
    ]);
  });

  it("filters installed extensions by both engine and bot when bot bindings exist", () => {
    const installedIds = ["owner/repo:skill-a", "owner/repo:skill-b"];
    const bindings = {
      "owner/repo:skill-a": { engines: ["claude", "codex"], bots: ["bot:reviewer"] },
      "owner/repo:skill-b": { engines: ["claude"], bots: [] },
    };

    expect(
      resolveEnabledExtensionIds({
        installedIds,
        bindings,
        engineId: "claude",
        botId: "bot:triage",
      }),
    ).toEqual(["owner/repo:skill-b"]);
    expect(
      resolveEnabledExtensionIds({
        installedIds,
        bindings,
        engineId: "codex",
        botId: "bot:reviewer",
      }),
    ).toEqual(["owner/repo:skill-a"]);
  });
});
