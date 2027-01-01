import { cleanup, renderHook } from "@testing-library/react";
import { useBotsStore } from "@features/agents/sessions/botsStore";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useMentionableAgents } from "./ownAgents";

vi.mock("@features/agents", () => ({ useAgentAccountId: () => "acct" }));

beforeEach(() => {
  useBotsStore.setState({
    account: "acct",
    hydrated: true,
    botsById: {
      "bot-1": {
        botId: "bot-1",
        isLead: false,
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
        defaultDeviceId: "dev-1",
        usualSpaceId: null,
        permissionMode: "ask",
        dailyMinutesLimit: 120,
        dailyUsdLimitCents: 500,
        cardVersion: 1,
        card: {
          job: "",
          provider: "claude",
          model: "",
          usual_space_id: null,
          allowed_spaces: [],
          allowed_projects: [],
          sites: [],
          open_web_enabled: false,
          command_line_enabled: false,
          allowed_network_hosts: [],
          approved_actions: [],
          permission_mode: "ask",
          daily_minutes_limit: 120,
          daily_usd_limit_cents: 500,
          default_device_id: "dev-1",
          automations_summary: [],
        },
        cardSignature: "",
        signedByDeviceId: "",
        signedAt: null,
        requiresReconfirm: false,
        disabledAt: null,
        revision: 1,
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
