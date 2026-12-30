import { describe, expect, it, vi } from "vitest";
import { OFFERED_ENGINES } from "@/features/engine-config/channels";
import type { AddedExtensionRepo } from "@/features/extensions/github_repos";
import {
  extensionFacts,
  extensionItems,
  visibleExtensions,
  type ExtensionItemActions,
  type ExtensionItemSources,
} from "./extension_items";

const actions: ExtensionItemActions = {
  connectApp: vi.fn(async () => {}),
  disconnectApp: vi.fn(async () => {}),
  installFromRepo: vi.fn(async () => {}),
  uninstall: vi.fn(),
  updateRepo: vi.fn(),
};

const repo: AddedExtensionRepo = {
  repoUrl: "https://github.com/acme/tools",
  owner: "acme",
  repo: "tools",
  defaultBranch: "main",
  commitSha: "1111111aaaa",
  digestSha256: "",
  description: null,
  detectedFormats: ["skill-markdown"],
  extensions: [
    {
      id: "acme/tools:review",
      kind: "skill",
      name: "Review",
      description: "Reviews a change",
      version: "1.2.0",
      sourceFormat: "skill-markdown",
      path: "review/SKILL.md",
    },
  ],
  security: { verdict: "safe", findings: [] },
  truncated: false,
  fetchedAt: 0,
};

function list(sources: Partial<ExtensionItemSources> = {}) {
  return extensionItems(
    {
      localServers: [],
      localSkills: [],
      connections: [],
      repos: [repo],
      pendingUpdates: {},
      installedIds: [],
      bindings: {},
      ...sources,
    },
    actions,
  );
}

const find = (items: ReturnType<typeof list>, id: string) => items.find((item) => item.id === id)!;

describe("Hub extension list", () => {
  it("offers an update only for an installed extension", () => {
    const pendingUpdates = { [repo.repoUrl]: { ...repo, commitSha: "2222222bbbb" } };
    expect(find(list({ pendingUpdates }), "acme/tools:review").hasUpdate).toBe(false);

    const installed = list({ pendingUpdates, installedIds: ["acme/tools:review"] });
    expect(visibleExtensions(installed, "updates", "").map((item) => item.id)).toEqual([
      "acme/tools:review",
    ]);
  });

  it("counts a directory server as installed once it is connected", () => {
    const linear = { id: "conn", name: "Linear", url: "https://mcp.linear.app/mcp" };
    expect(find(list(), "remote:linear").installed).toBe(false);

    const connected = find(list({ connections: [linear] }), "remote:linear");
    expect(connected.installed).toBe(true);
    void connected.onUninstall?.();
    expect(actions.disconnectApp).toHaveBeenCalledWith(linear);
  });

  it("splits installed from available and searches within the tab", () => {
    const items = list({ installedIds: ["acme/tools:review"] });
    expect(visibleExtensions(items, "installed", "").map((item) => item.name)).toEqual([
      "Local Source",
      "Review",
    ]);
    expect(visibleExtensions(items, "available", "NOTION").map((item) => item.id)).toEqual([
      "remote:notion",
    ]);
    expect(visibleExtensions(items, "available", "reviews a change")).toEqual([]);
  });

  it("says in words what a row is and which engines it is on", () => {
    const id = "acme/tools:review";
    const facts = (engines: string[]) =>
      extensionFacts(
        find(list({ installedIds: [id], bindings: { [id]: { engines, bots: [] } } }), id),
      );
    expect(facts([...OFFERED_ENGINES])).toBe("Skill, v1.2.0, acme/tools, on all engines");
    expect(facts(["codex"])).toBe("Skill, v1.2.0, acme/tools, on Codex");
    expect(facts([])).toBe("Skill, v1.2.0, acme/tools");
  });
});
