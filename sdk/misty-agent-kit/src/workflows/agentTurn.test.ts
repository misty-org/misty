import { expect, it, vi } from "vitest";
import { createMistyToolRouter, type AppControlHost } from "../index.js";
import { runAgent, type AgentTool } from "./agent.ts";
import type { Host } from "./host.ts";

/** This package alone: no rooms, no app, and a host that answers from a list instead of a model. */
it("runs an agent's turn, gives it what its tools return and keeps what it did", async () => {
  const answers = [
    '{"tool": "beds", "input": {}}',
    '{"tool": "app", "input": {"action": "notify", "title": "Two beds are dry"}}',
    '{"tool": "water", "input": {"bed": 2}}',
    '{"answer": "Two beds are dry. I told you, and watered none."}',
  ];
  const ask = vi.fn<Host["ask"]>(async () => ({ text: answers.shift()!, agent: "claude" }));
  const notify = vi.fn(() => ({ shown: true }));
  const water = vi.fn(async () => "Watered");

  const misty = createMistyToolRouter();
  const context = {
    spaceId: "garden",
    agent: { id: "ag_1", name: "Claude" },
    app: { notify } as Partial<AppControlHost> as AppControlHost,
  };
  const tools: AgentTool[] = [
    {
      name: "beds",
      description: "Lists the beds that are dry.",
      schema: { type: "object" },
      reads: true,
      run: async () => ({ dry: [1, 2] }),
    },
    { name: "water", description: "Waters a bed.", schema: { type: "object" }, run: water },
    ...misty.tools().map(({ name, description, inputSchema }) => ({
      name,
      description,
      schema: inputSchema,
      run: (input: Record<string, unknown>) => misty.call(name, input, context),
    })),
  ];
  const turn = await runAgent(
    { ask } as Partial<Host> as Host,
    { agent: "claude", model: "" },
    [{ role: "user", content: "How are the beds?" }],
    tools,
    undefined,
    async (tool) => {
      if (tool.name === "water") throw new Error("The person said no.");
    },
  );

  expect(turn).toMatchObject({
    content: "Two beds are dry. I told you, and watered none.",
    agent: "claude",
    toolCalls: [
      { name: "beds", output: { dry: [1, 2] } },
      { name: "app", input: { action: "notify" } },
      { name: "water", input: { bed: 2 }, error: "The person said no." },
    ],
  });
  expect(notify).toHaveBeenCalledWith("Two beds are dry", "info");
  expect(water).not.toHaveBeenCalled();
  expect(ask.mock.calls[1]![0].text).toContain('{"dry":[1,2]}');
});
