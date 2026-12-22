import { describe, expect, it, vi } from "vitest";
import {
  applySlashSelection,
  buildSlashMenuItems,
  detectSlashTrigger,
  type SlashMenuItem,
} from "./slash_commands";
import type { EngineCatalog } from "@/features/agents/engines/engines_api";

const sampleCatalog: EngineCatalog = {
  commands: [
    {
      name: "compact",
      description: "Compact conversation context",
      source: "codex",
      insert: "/compact",
    },
    { name: "clear", description: "Provider clear", source: "codex", insert: "/clear" },
    { name: "goal", description: "Run until goal is met", source: "codex", insert: "/goal" },
    { name: "review", description: "Review local changes", source: "codex", insert: "/review" },
  ],
  skills: [
    {
      name: "frontend-design",
      description: "Build polished UI",
      source: "project",
      insert: "/frontend-design",
    },
  ],
};

describe("detectSlashTrigger", () => {
  it("detects slash command at prompt start", () => {
    expect(detectSlashTrigger("/goa", 4)).toEqual({
      kind: "slash-command",
      query: "goa",
      rangeStart: 0,
      rangeEnd: 4,
      atPromptStart: true,
    });
  });

  it("marks slash trigger mid-prompt as not at prompt start", () => {
    expect(detectSlashTrigger("run /ski", 8)).toEqual({
      kind: "slash-command",
      query: "ski",
      rangeStart: 4,
      rangeEnd: 8,
      atPromptStart: false,
    });
  });

  it("detects $ skill trigger anywhere", () => {
    expect(detectSlashTrigger("use $front", 10)).toEqual({
      kind: "skill",
      query: "front",
      rangeStart: 4,
      rangeEnd: 10,
      atPromptStart: false,
    });
  });

  it("ignores slash inside paths or mid-word", () => {
    expect(detectSlashTrigger("src/app", 7)).toBeNull();
    expect(detectSlashTrigger("/goal/more", 10)).toBeNull();
    expect(detectSlashTrigger("/goal", 2)).toBeNull();
  });
});

describe("buildSlashMenuItems", () => {
  it("ranks exact and prefix matches before description matches and overrides provider /clear with built-in", () => {
    const trigger = detectSlashTrigger("/", 1)!;
    const items = buildSlashMenuItems({
      trigger,
      provider: "codex",
      catalog: sampleCatalog,
      builtIn: [{ name: "clear", description: "Start a fresh chat", run: vi.fn() }],
    });

    const clearItems = items.filter((item) => item.name === "clear");
    expect(clearItems).toHaveLength(1);
    expect(clearItems[0]?.type).toBe("slash-command");
    expect(items.map((item) => item.label)).toEqual([
      "/clear",
      "/compact",
      "/goal",
      "/review",
      "/skill:frontend-design",
    ]);
  });

  it("hides provider commands when / is not at prompt start", () => {
    const trigger = detectSlashTrigger("check /", 7)!;
    const items = buildSlashMenuItems({
      trigger,
      provider: "codex",
      catalog: sampleCatalog,
      builtIn: [{ name: "clear", description: "Start a fresh chat", run: vi.fn() }],
    });

    expect(items.some((item) => item.type === "provider-slash-command")).toBe(false);
    expect(items.some((item) => item.type === "skill")).toBe(true);
  });

  it("matches /goa to /goal", () => {
    const trigger = detectSlashTrigger("/goa", 4)!;
    const items = buildSlashMenuItems({
      trigger,
      provider: "codex",
      catalog: sampleCatalog,
    });

    expect(items.map((item) => item.label)).toEqual(["/goal"]);
  });
});

describe("applySlashSelection", () => {
  it("replaces the trigger span with insert text and trailing space", () => {
    const trigger = detectSlashTrigger("/goa", 4)!;
    const item: Exclude<SlashMenuItem, { type: "slash-command" }> = {
      id: "provider-slash-command:codex:goal",
      type: "provider-slash-command",
      provider: "codex",
      command: sampleCatalog.commands[2]!,
      name: "goal",
      label: "/goal",
      description: "Run until goal is met",
    };

    expect(applySlashSelection("/goa", trigger, item)).toEqual({
      text: "/goal ",
      cursor: 6,
    });
  });
});
