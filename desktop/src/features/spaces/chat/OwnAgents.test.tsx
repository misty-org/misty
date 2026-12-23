import { cleanup, renderHook } from "@testing-library/react";
import { useBotsStore } from "@/features/sessions/bots_store";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useMentionableAgents } from "./own_agents";

vi.mock("@/features/agents", () => ({ useAgentAccountId: () => "acct" }));

beforeEach(() => {
  useBotsStore.setState({
    account: "acct",
    hydrated: true,
    botsById: {
      "bot-1": {
        botId: "bot-1",
        account: "acct",
        name: "BuildBot",
        avatar: null,
        deviceId: "dev-1",
        deviceName: "mac-mini",
        locationOverride: null,
        provider: "claude",
        model: "",
        instructions: "",
        sessionId: "sess-1",
        archived: false,
        createdAt: 1,
        updatedAt: 10,
      },
    },
  });
});

afterEach(cleanup);

describe("agents to mention", () => {
  it("offers the person's own bots", () => {
    const { result } = renderHook(() => useMentionableAgents("me", "s"));
    expect(result.current).toEqual([
      expect.objectContaining({ agent_id: "bot-1", kind: "bot", detail: "Bot on mac-mini" }),
    ]);
  });

  it("offers nobody while signed out", () => {
    expect(renderHook(() => useMentionableAgents(undefined, "s")).result.current).toEqual([]);
  });
});
