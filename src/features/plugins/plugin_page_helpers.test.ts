import { describe, expect, it } from "vitest";
import type { PluginCardEntry } from "@misty/ui";
import { filterPluginEntries } from "./plugin_page_helpers";

function entry(id: string, enabled?: boolean): PluginCardEntry {
  return {
    id,
    name: id,
    description: "",
    version: "1.0.0",
    source: "Orca catalog",
    enabled,
    tags: [],
  };
}

describe("plugin_page_helpers", () => {
  const sample: PluginCardEntry[] = [
    entry("orca.theme", true),
    entry("orca.available", undefined),
    entry("host:herdr-git", true),
    entry("skill:claude-review", true),
    entry("mcp:linear", undefined),
  ];

  it("filters entries accurately for discover, installed, mcp, and all modes", () => {
    expect(filterPluginEntries(sample, "all").map((e) => e.id)).toEqual([
      "orca.theme",
      "orca.available",
      "host:herdr-git",
      "skill:claude-review",
      "mcp:linear",
    ]);
    expect(filterPluginEntries(sample, "discover").map((e) => e.id)).toEqual([
      "orca.theme",
      "orca.available",
      "host:herdr-git",
    ]);
    expect(filterPluginEntries(sample, "installed").map((e) => e.id)).toEqual([
      "orca.theme",
      "host:herdr-git",
    ]);
    expect(filterPluginEntries(sample, "mcp").map((e) => e.id)).toEqual(["mcp:linear"]);
  });
});
