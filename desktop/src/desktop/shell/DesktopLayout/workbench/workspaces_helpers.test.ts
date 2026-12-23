import { describe, expect, it } from "vitest";
import { canonicalWorkspacePath, dedupeWorkspacesByPath } from "./workspaces_helpers";
import type { LocalWorkspaceEntry } from "./workspaces/catalog";
import type { WorkspaceCardInfo } from "./workspaces/workspace_cards";

function entry(
  id: string,
  name: string,
  lastActivityAt: number,
  archived = false,
): LocalWorkspaceEntry {
  return { id, name, status: "todo", lastActivityAt, archived };
}

function card(path?: string): WorkspaceCardInfo {
  return {
    path,
    sessions: [],
    reveal: async () => true,
    stop: async () => {},
  };
}

describe("WorkspacesSection path deduplication", () => {
  it("normalizes trailing slashes and backslashes", () => {
    expect(canonicalWorkspacePath("/Users/me/misty-ui/")).toBe("/Users/me/misty-ui");
    expect(canonicalWorkspacePath("/Users/me/misty-ui///")).toBe("/Users/me/misty-ui");
    expect(canonicalWorkspacePath("/")).toBe("/");
  });

  it("collapses duplicate entries for the same canonical path preferring active then most recent", () => {
    const items = [
      entry("local-1", "misty-ui, main", 100),
      entry("local-2", "misty-ui, main", 200),
      entry("local-3", "moray", 50),
      entry("local-4", "archived", 999, true),
    ];
    const cards = new Map<string, WorkspaceCardInfo>([
      ["local-1", card("/Users/me/misty-ui")],
      ["local-2", card("/Users/me/misty-ui/")],
      ["local-3", card(undefined)],
      ["local-4", card("/Users/me/misty-ui")],
    ]);

    expect(dedupeWorkspacesByPath(items, cards).map((item) => item.id)).toEqual([
      "local-2",
      "local-3",
    ]);
    expect(dedupeWorkspacesByPath(items, cards, "local-1").map((item) => item.id)).toEqual([
      "local-1",
      "local-3",
    ]);
  });
});
