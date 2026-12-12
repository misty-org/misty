import { expect, it, vi } from "vitest";

vi.mock("@/features/agents/runs/invocations/invocation_subscription", () => ({
  readRunFollow: vi.fn(),
  readRunState: vi.fn(),
}));

import type { AiInvocationEvent } from "@/features/agents/runs/invocations/invocation_types";
import { progressOf } from "./run_state";

it("rebuilds a reply's timeline from what its run kept", () => {
  const events = [
    { id: "1", type: "tool.started", toolCallId: "c1", toolName: "web.fetch" },
    { id: "2", type: "tool.completed", toolCallId: "c1", toolName: "web.fetch" },
    { id: "3", type: "tool.started", toolCallId: "c2", toolName: "shell.run" },
    { id: "4", type: "notebook.updated", notebook: { plan: "p", findings: "f" } },
    { id: "5", type: "delegation.updated", delegation: { children: [] } },
  ] as unknown as AiInvocationEvent[];
  const progress = progressOf(events);
  expect(progress.items.map((item) => item.type === "tool" && [item.id, item.state])).toEqual([
    ["c1", "completed"],
    ["c2", expect.not.stringMatching("running")],
  ]);
  expect(progress.notebook).toEqual({ plan: "p", findings: "f" });
  expect(progress.subagents).toEqual([]);
});

it("rebuilds an engine run's timeline from its items, not the tool events beside them", () => {
  const item = (id: string, status: string) => ({
    id: `item:r:tool:${id}`,
    threadId: "r",
    turnId: "r",
    ordinal: 0,
    status,
    native: { strength: "strong", id },
    type: "tool",
    name: "Read",
    input: { file_path: "/w/a.md" },
    pictures: [],
  });
  const events = [
    { id: "1", type: "tool.started", toolCallId: "old", toolName: "Read" },
    {
      id: "2",
      type: "engine.items",
      output: { type: "item_upserted", data: item("toolu_1", "completed") },
    },
    {
      id: "3",
      type: "engine.items",
      output: { type: "item_upserted", data: item("toolu_2", "running") },
    },
  ] as unknown as AiInvocationEvent[];
  expect(
    progressOf(events).items.map((step) => step.type === "tool" && [step.id, step.state]),
  ).toEqual([
    ["toolu_1", "completed"],
    ["toolu_2", "failed"],
  ]);
});
