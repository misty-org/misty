import { describe, expect, it } from "vitest";
import type { McpInventory } from "@/features/engine-config/mcp";
import { hubServers, splitCommand } from "./hub_servers";

const inventory = {
  engines: [
    {
      id: "claude",
      config: {
        entries: [
          { name: "notes", enabled: true },
          { name: "misty", enabled: true },
          { name: "off", enabled: false },
        ],
      },
    },
    { id: "codex", config: { entries: [{ name: "notes", enabled: true }] } },
  ],
} as unknown as McpInventory;

describe("Hub's servers", () => {
  it("lists each server once with its engines, without Misty's own or switched-off ones", () => {
    expect(hubServers(inventory, [])).toEqual([{ name: "notes", engines: ["claude", "codex"] }]);
  });

  it("keeps a server Hub uses that this computer no longer has, so it can be turned off", () => {
    expect(hubServers(inventory, ["gone"])).toEqual([
      { name: "gone", engines: [] },
      { name: "notes", engines: ["claude", "codex"] },
    ]);
  });

  it("splits a command line, keeping quoted words whole", () => {
    expect(splitCommand(`npx -y "my server" 'a b'`)).toEqual(["npx", "-y", "my server", "a b"]);
  });
});
