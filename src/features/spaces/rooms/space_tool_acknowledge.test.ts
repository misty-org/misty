import { describe, expect, it, vi } from "vitest";
import { acknowledge } from "./space_tool_server";

const invoked = vi.hoisted(() => ({ calls: [] as unknown[], refuse: false }));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: async (command: string, args: unknown) => {
    invoked.calls.push({ command, args });
    if (invoked.refuse) throw new Error("That tool call is no longer waiting.");
  },
}));

describe("acknowledge", () => {
  it("tells Misty the call arrived, and says so only when Misty still waits for it", async () => {
    invoked.calls.length = 0;
    invoked.refuse = false;
    await expect(acknowledge("call-1")).resolves.toBe(true);
    expect(invoked.calls).toEqual([
      { command: "agent_tool_finish", args: { id: "call-1", answer: { state: "received" } } },
    ]);
    invoked.refuse = true;
    await expect(acknowledge("call-2")).resolves.toBe(false);
    invoked.refuse = false;
  });
});
