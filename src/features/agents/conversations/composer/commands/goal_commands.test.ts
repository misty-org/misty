import { beforeEach, describe, expect, it, vi } from "vitest";

const notify = vi.hoisted(() => vi.fn());
vi.mock("@misty/ui", async (actual) => ({ ...(await actual<object>()), notify }));
vi.mock("@/features/agents/conversations/state/use_misty_store", () => ({
  useMistyStore: vi.fn(),
}));

import { goalCommands } from "./goal_commands";
import { MOST_TURNS, useSessionGoals } from "@/features/agents/goals/session_goals";

const command = (name: string) => goalCommands.find((each) => each.name === name)!;
const scope = { conversationId: "c1" } as never;
const goal = () => useSessionGoals.getState().goals.c1;

beforeEach(() => {
  notify.mockReset();
  useSessionGoals.setState({ goals: {} });
});

describe("goal commands", () => {
  it("sets a goal and sends the prompt that works toward it", () => {
    const result = command("goal").run("ship the beta", scope) as { send: string };
    expect(goal()).toMatchObject({ text: "ship the beta", kind: "goal", turns: 0 });
    expect(result.send).toContain("ship the beta");
  });

  it("tells the goal, asks for one, and clears it", () => {
    command("goal").run("", scope);
    expect(notify).toHaveBeenLastCalledWith({ message: "Type a goal after /goal" });
    useSessionGoals.getState().set("c1", "ship");
    expect(command("goal").run("", scope)).toBeNull();
    expect(notify).toHaveBeenLastCalledWith({ message: "Goal: ship" });
    command("goal").run("CLEAR", scope);
    expect(goal()).toBeUndefined();
    expect(notify).toHaveBeenLastCalledWith({ message: "Goal cleared" });
  });

  it("starts a guided goal", () => {
    const result = command("guided-goal").run("faster builds", scope) as { send: string };
    expect(goal()).toMatchObject({ kind: "guided", text: "faster builds" });
    expect(result.send).toContain("faster builds");
  });

  it("loops a prompt a number of times, or the most turns by default", () => {
    expect(command("loop").run("3 run the tests", scope)).toEqual({ send: "run the tests" });
    expect(goal()).toMatchObject({ kind: "loop", times: 3, text: "run the tests" });
    expect(command("loop").run("check again", scope)).toEqual({ send: "check again" });
    expect(goal()!.times).toBe(MOST_TURNS);
    expect(command("loop").run("  ", scope)).toBeNull();
    expect(notify).toHaveBeenLastCalledWith({ message: "Type what to send after /loop" });
  });
});
