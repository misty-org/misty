import { expect, it, vi } from "vitest";
import { runAgent, type AgentTool } from "@misty/agent-kit/workflows/agent";
import type { Host } from "@misty/agent-kit/workflows/host";
import { openRoomClient } from "@misty/live";
import { memoryServer } from "@misty/live/room/memoryServer.fixture";
import { roomPeople } from "@misty/live/realtime/roomPeople";

/** Both packages at once: a live room from one, and an agent's turn with a tool from the other. */
it("puts a person and an agent in the same room, where each sees the other", async () => {
  // Ana owns the agent, so it comes in with her sign-in and says which agent it is.
  const arriving = [
    { kind: "person" as const, id: "ben", name: "Ben" },
    { kind: "person" as const, id: "ana", name: "Ana" },
  ];
  const server = memoryServer({ opened: () => ({ identity: arriving.shift() }) });
  const join = async () => {
    const room = openRoomClient({ transport: server.transport, space: "garden", key: "plan" });
    await room.synced;
    return room;
  };
  const ben = await join();
  const agent = await join();
  const others = (room: typeof ben) =>
    roomPeople(room.awareness.getStates(), room.doc.clientID).map(({ name, userId, agentId }) => ({
      name,
      userId,
      agentId,
    }));

  ben.awareness.setLocalStateField("cursor", 0);
  agent.awareness.setLocalStateField("agent", { id: "ag_1", name: "Claude" });
  await vi.waitFor(() => {
    expect(others(ben)).toEqual([{ name: "Claude", userId: undefined, agentId: "ag_1" }]);
    expect(others(agent)).toEqual([{ name: "Ben", userId: "ben", agentId: undefined }]);
  });

  ben.doc.getText("plan").insert(0, "Plant beans.");
  await vi.waitFor(() => expect(agent.doc.getText("plan").toString()).toBe("Plant beans."));

  const read: AgentTool = {
    name: "read",
    description: "Reads the plan everyone has open.",
    schema: { type: "object" },
    reads: true,
    run: async () => agent.doc.getText("plan").toString(),
  };
  const write: AgentTool = {
    name: "write",
    description: "Adds to the plan everyone has open.",
    schema: { type: "object", properties: { text: { type: "string" } } },
    run: async ({ text }) => {
      const plan = agent.doc.getText("plan");
      plan.insert(plan.length, String(text));
    },
  };
  const answers = [
    '{"tool": "read", "input": {}}',
    '{"tool": "write", "input": {"text": " Water them."}}',
    '{"answer": "Done."}',
  ];
  const ask = vi.fn<Host["ask"]>(async () => ({ text: answers.shift()!, agent: "claude" }));
  const turn = await runAgent(
    { ask } as Partial<Host> as Host,
    { agent: "claude", model: "" },
    [{ role: "user", content: "Finish the plan." }],
    [read, write],
    undefined,
  );

  expect(turn.content).toBe("Done.");
  expect(ask.mock.calls[1]![0].text).toContain("Plant beans.");
  await vi.waitFor(() =>
    expect(ben.doc.getText("plan").toString()).toBe("Plant beans. Water them."),
  );

  agent.close();
  await vi.waitFor(() => expect(others(ben)).toEqual([]));
  ben.close();
});
