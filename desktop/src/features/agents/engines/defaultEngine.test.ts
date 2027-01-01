import { beforeEach, describe, expect, it, vi } from "vitest";
import type { EngineInfo } from "@misty/agent-kit/engines/engineModels";

const state = vi.hoisted(() => ({
  settings: { document: {} as Record<string, Record<string, unknown>> },
}));

vi.mock("@features/settings", () => ({
  useSettingsStore: { getState: () => ({ settings: state.settings }) },
}));
vi.mock("./enginesApi", () => ({ useEnginesList: () => ({ data: undefined }) }));

const { canBeDefault, defaultChoices, resolveDefaultEngine, savedDefaultEngine } =
  await import("./defaultEngine");

const engine = (id: string, change: Partial<EngineInfo> = {}): EngineInfo => ({
  id,
  name: id,
  installed: true,
  version: "1.0",
  supportsImages: true,
  supportsMcp: true,
  supportsWebSearch: true,
  ...change,
});

beforeEach(() => {
  state.settings = { document: {} };
});

describe("the default engine", () => {
  it("is only an installed engine that takes images, mounts Misty's tools and searches the web", () => {
    expect(canBeDefault(engine("claude"))).toBe(true);
    expect(canBeDefault(engine("claude", { installed: false }))).toBe(false);
    expect(canBeDefault(engine("claude", { supportsImages: false }))).toBe(false);
    expect(canBeDefault(engine("claude", { supportsMcp: undefined }))).toBe(false);
    expect(canBeDefault(engine("agy", { supportsWebSearch: false }))).toBe(false);
  });

  it("offers Claude, then Codex, then the rest", () => {
    const choices = defaultChoices([
      engine("grok"),
      engine("agy", { supportsWebSearch: false }),
      engine("codex"),
      engine("claude"),
    ]);
    expect(choices.map((item) => item.id)).toEqual(["claude", "codex", "grok"]);
  });

  it("keeps the saved engine while it can still be the default", () => {
    const engines = [engine("claude"), engine("codex")];
    expect(resolveDefaultEngine(engines, "codex").engine?.id).toBe("codex");
    expect(resolveDefaultEngine(engines, "grok").engine?.id).toBe("claude");
    expect(
      resolveDefaultEngine([engine("claude"), engine("codex", { installed: false })], "codex")
        .engine?.id,
    ).toBe("claude");
  });

  it("isn't ready until the engines are read, and is none when none can be", () => {
    expect(resolveDefaultEngine(undefined, "claude")).toEqual({ choices: [], ready: false });
    expect(resolveDefaultEngine([engine("agy", { supportsMcp: false })], "")).toEqual({
      engine: undefined,
      choices: [],
      ready: true,
    });
  });

  it("reads the saved engine from the agent settings", () => {
    expect(savedDefaultEngine()).toBe("");
    state.settings = { document: { agent: { default_engine: "codex" } } };
    expect(savedDefaultEngine()).toBe("codex");
    expect(resolveDefaultEngine([engine("claude"), engine("codex")]).engine?.id).toBe("codex");
  });
});
