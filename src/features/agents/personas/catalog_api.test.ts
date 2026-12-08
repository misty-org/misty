import { beforeEach, describe, expect, it, vi } from "vitest";

const native = vi.hoisted(() => ({
  calls: [] as Array<[string, Record<string, unknown>]>,
  replies: {} as Record<string, unknown>,
  saved: [] as Record<string, unknown>[],
}));
vi.mock("@/native/invoke", () => ({
  invoke: vi.fn(async (command: string, args: Record<string, unknown> = {}) => {
    native.calls.push([command, args]);
    const reply = native.replies[command];
    const value = typeof reply === "function" ? (reply as (a: unknown) => unknown)(args) : reply;
    if (value instanceof Error) throw value;
    return value;
  }),
}));
vi.mock("@/features/agents/personal/personal_agents_api", () => ({
  personalAgentsAPI: {
    save: vi.fn(async (profile: Record<string, unknown>) => {
      native.saved.push(profile);
      return { id: "new-agent", ...profile };
    }),
  },
}));

const catalog = {
  provider: {
    id: "agency",
    displayName: "Agency",
    sourceUrl: "",
    sourceRevision: "",
    license: "MIT",
  },
  divisions: [{ id: "design", order: 1, label: "Design", count: 2 }],
  agents: [
    { id: "design/ui-designer", divisionId: "design", name: "UI designer", description: "Designs" },
    { id: "eng/backend", divisionId: "eng", name: "Backend", description: "Servers" },
  ],
};

const prompt = (id: string) => ({
  id,
  name: id === "design/ui-designer" ? "UI designer" : "Backend",
  description: "A".repeat(300),
  icon: null,
  prompt: `  Act as ${id}.  `,
  promptHash: "h",
});

const load = async () => {
  vi.resetModules();
  return import("./catalog_api");
};

const sent = (command: string) => native.calls.filter(([name]) => name === command);

beforeEach(() => {
  native.calls.length = 0;
  native.saved.length = 0;
  native.replies = {
    agent_catalog_list: catalog,
    agent_catalog_prompt: ({ agentId }: { agentId: string }) => prompt(agentId),
    settings_session_state: { revision: 3, state: { disabled: ["eng/backend", 7] } },
    settings_session_commit: undefined,
  };
});

describe("persona catalog", () => {
  it("reads the catalog once and again after a failure", async () => {
    native.replies.agent_catalog_list = new Error("native down");
    const api = await load();
    await expect(api.personaCatalog()).rejects.toThrow("native down");
    native.replies.agent_catalog_list = catalog;
    await expect(api.personaCatalog()).resolves.toEqual(catalog);
    await api.personaCatalog();
    expect(sent("agent_catalog_list")).toHaveLength(2);
  });

  it("caches each persona's prompt and forgets a failed one", async () => {
    const api = await load();
    native.replies.agent_catalog_prompt = new Error("hash mismatch");
    await expect(api.personaPrompt("eng/backend")).rejects.toThrow("hash mismatch");
    native.replies.agent_catalog_prompt = ({ agentId }: { agentId: string }) => prompt(agentId);
    await api.personaPrompt("eng/backend");
    await api.personaPrompt("eng/backend");
    expect(sent("agent_catalog_prompt")).toHaveLength(2);
  });

  it("leaves out personas the person turned off", async () => {
    const api = await load();
    const enabled = await api.enabledPersonas();
    expect(enabled.map((persona) => persona.id)).toEqual(["design/ui-designer"]);
    expect([...(await api.disabledPersonas())]).toEqual(["eng/backend"]);
    expect(sent("settings_session_state")).toHaveLength(1);
  });

  it("treats every persona as on when the setting can't be read", async () => {
    native.replies.settings_session_state = new Error("db locked");
    const api = await load();
    expect((await api.disabledPersonas()).size).toBe(0);
  });

  it("saves a change, tells listeners and retries once after a stale revision", async () => {
    const api = await load();
    const heard: string[][] = [];
    const stop = api.onPersonasChanged((disabled) => heard.push([...disabled]));
    let commits = 0;
    native.replies.settings_session_commit = () =>
      ++commits === 1 ? new Error("stale") : undefined;
    await api.setPersonasEnabled(["design/ui-designer"], false);
    expect(sent("settings_session_commit")).toHaveLength(2);
    expect(sent("settings_session_commit")[1]![1]).toEqual({
      scope: "device:agent-catalog",
      revision: 3,
      document: { disabled: ["design/ui-designer", "eng/backend"] },
    });
    expect(heard).toEqual([["eng/backend", "design/ui-designer"]]);
    await api.setPersonasEnabled(["eng/backend"], true);
    expect(sent("settings_session_commit").at(-1)![1]).toMatchObject({
      document: { disabled: [] },
    });
    stop();
    await api.setPersonasEnabled(["eng/backend"], true);
    expect(heard).toHaveLength(2);
  });

  it("gives up after a second failed save", async () => {
    native.replies.settings_session_commit = new Error("stale");
    const api = await load();
    await expect(api.setPersonasEnabled(["eng/backend"], true)).rejects.toThrow("stale");
  });
});

describe("persona instructions", () => {
  it("adds the prompt of each enabled persona named with #", async () => {
    const api = await load();
    expect(await api.personaInstructions("no tags here")).toBe("");
    const text = await api.personaInstructions("#ui-designer and #backend please");
    expect(text).toBe("## Persona: UI designer\n\nAct as design/ui-designer.");
  });

  it("leaves out a persona whose prompt can't be read", async () => {
    native.replies.agent_catalog_prompt = new Error("missing");
    const api = await load();
    expect(await api.personaInstructions("#ui-designer")).toBe("");
  });

  it("names a persona by the last part of its id", async () => {
    const api = await load();
    expect(api.personaToken("design/ui-designer")).toBe("ui-designer");
    expect(api.personaToken("plain")).toBe("plain");
  });
});

describe("makeAgentFromPersona", () => {
  it("saves an agent from the persona with its division and trimmed fields", async () => {
    const api = await load();
    const agent = await api.makeAgentFromPersona("design/ui-designer", {
      spaceId: "s1",
      projectId: "p1",
    });
    expect(agent.id).toBe("new-agent");
    expect(native.saved[0]).toMatchObject({
      name: "UI designer",
      instructions: "  Act as design/ui-designer.  ",
      avatar: { kind: "persona", persona: "design/ui-designer", division: "design" },
      origin: "design/ui-designer",
      enabled: true,
      project_id: "p1",
    });
    expect((native.saved[0]!.role as string).length).toBe(160);
  });

  it("uses no division for a persona missing from the listing", async () => {
    const api = await load();
    await api.makeAgentFromPersona("other/x", { spaceId: "s1", projectId: "p1" });
    expect(native.saved[0]).toMatchObject({ avatar: { division: "" } });
  });
});
