import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@/shared/platform/tauri", () => import("@/tests/mocks/tauri_host"));
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => undefined) }));

import { invoke } from "@tauri-apps/api/core";
import type { MistyActivityEntry } from "@/features/agents";
import type { AgentProfile } from "@/shared/schemas";
import { atlasBackgroundPosition } from "./pet_atlas";
import { normalizePetScale } from "./pet_scale";
import { derivePetStates } from "./pet_state";
import { petErrorMessage, petsApi } from "./pets_api";

const now = Date.parse("2026-11-30T12:00:00Z");

function entry(more: Partial<MistyActivityEntry> & { tools?: string[] }): MistyActivityEntry {
  const { tools = [], ...rest } = more;
  return {
    run_id: "run",
    agent_id: "a1",
    state: "running",
    updated_at: "2026-11-30T11:59:00Z",
    delegation_depth: 0,
    events: tools.map((tool) => ({ toolName: tool })),
    ...rest,
  } as unknown as MistyActivityEntry;
}

const agents = [
  { id: "a1", name: "Scout" },
  { id: "m", name: "Misty", system_managed: true },
] as unknown as AgentProfile[];

describe("what the pet shows for agents' work", () => {
  it("shows each agent's newest run", () => {
    const states = derivePetStates(
      agents,
      [
        entry({ state: "completed", updated_at: "2026-11-30T11:00:00Z" }),
        entry({ state: "running", tools: ["Read", "Bash"] }),
        entry({ agent_id: "", state: "awaiting_approval" }),
        entry({
          agent_id: "a1",
          delegation_depth: 1,
          state: "failed",
          updated_at: "2026-11-30T11:59:59Z",
        }),
      ],
      now,
    );
    expect(states).toEqual([
      {
        sessionKey: "a1",
        sessionName: "Scout",
        status: "running",
        lookDirection: 0,
        activity: "command",
      },
      {
        sessionKey: "m",
        sessionName: "Misty",
        status: "waiting",
        lookDirection: 0,
        activity: "waiting",
      },
    ]);
  });

  it("tells thinking from tools and commands", () => {
    const activity = (more: Parameters<typeof entry>[0]) =>
      derivePetStates(agents, [entry(more)], now)[0]?.activity;
    expect(activity({ state: "queued" })).toBe("thinking");
    expect(activity({ tools: ["web.search"] })).toBe("tool");
    expect(activity({ tools: ["shell.run"] })).toBe("command");
    expect(
      derivePetStates(
        agents,
        [{ ...entry({}), events: [{ tool_name: "exec" }, {}] } as never],
        now,
      )[0]?.activity,
    ).toBe("command");
    expect(activity({ state: "awaiting_intervention" })).toBe("waiting");
  });

  it("shows a failure only for a while, and nothing for finished or unknown agents", () => {
    expect(
      derivePetStates(
        agents,
        [entry({ state: "failed", updated_at: "2026-11-30T11:59:50Z" })],
        now,
      ),
    ).toEqual([
      {
        sessionKey: "a1",
        sessionName: "Scout",
        status: "failed",
        lookDirection: 0,
        activity: "failed",
      },
    ]);
    expect(
      derivePetStates(
        agents,
        [entry({ state: "failed", updated_at: "2026-11-30T11:00:00Z" })],
        now,
      ),
    ).toEqual([]);
    expect(derivePetStates(agents, [entry({ state: "failed", updated_at: "never" })], now)).toEqual(
      [],
    );
    expect(derivePetStates(agents, [entry({ state: "completed" })], now)).toEqual([]);
    expect(derivePetStates([], [entry({ agent_id: "" })], now)).toEqual([]);
    expect(derivePetStates([], [entry({ agent_id: "x9" })], now)[0]?.sessionName).toBe("Agent");
  });
});

describe("the pet's sprite sheet", () => {
  it("picks the row for each animation and loops its frames", () => {
    expect(atlasBackgroundPosition("running", 0)).toBe("0px -1456px");
    expect(atlasBackgroundPosition("running", 9)).toBe("-192px -1456px");
    expect(atlasBackgroundPosition("waiting", 5, 0, [0, 0, 0, 0, 0, 0, 4])).toBe("-192px -1248px");
    expect(atlasBackgroundPosition("stand", -1, 0, [3])).toBe("-384px 0px");
    expect(atlasBackgroundPosition("jump", 1, 0, undefined, 0.5)).toBe("-96px -312px");
  });

  it("looks around while idle", () => {
    expect(atlasBackgroundPosition("idle", 0, 3)).toBe("-576px -1872px");
    expect(atlasBackgroundPosition("idle", 0, 9)).toBe("-192px -2080px");
    expect(atlasBackgroundPosition("idle", 0, -1)).toBe("-1344px -2080px");
  });

  it("rounds sizes to the ones offered", () => {
    expect(normalizePetScale(undefined)).toBe(1);
    expect(normalizePetScale(1.4)).toBe(1.5);
    expect(normalizePetScale(0.1)).toBe(0.5);
    expect(normalizePetScale(9)).toBe(1.5);
  });
});

describe("the pets api", () => {
  beforeEach(() => vi.mocked(invoke).mockClear());

  it("calls the native commands", async () => {
    await petsApi.list();
    await petsApi.settings();
    await petsApi.getPackage("cat");
    await petsApi.importPet();
    await petsApi.remove("cat");
    await petsApi.select("dog");
    await petsApi.setVisible(true);
    await petsApi.setScale(1.25);
    const next = {
      sessionKey: null,
      sessionName: null,
      status: "idle" as const,
      activity: "idle" as const,
      changedAt: 1,
    };
    await petsApi.setState(next);
    await petsApi.overlayState();
    await petsApi.savePosition({ x: 1, y: 2 });
    expect(vi.mocked(invoke).mock.calls).toEqual([
      ["pet_list", undefined],
      ["pet_settings", undefined],
      ["pet_get_package", { id: "cat" }],
      ["pet_import", undefined],
      ["pet_remove", { id: "cat" }],
      ["pet_select", { id: "dog" }],
      ["pet_set_visible", { visible: true }],
      ["pet_set_scale", { scale: 1.25 }],
      ["pet_set_state", { next }],
      ["pet_overlay_state", undefined],
      ["pet_save_position", { position: { x: 1, y: 2 } }],
    ]);
  });

  it("words failures", () => {
    expect(petErrorMessage(new Error("Not a pet file"))).toBe("Not a pet file");
    expect(petErrorMessage("  ")).toBe("Something went wrong with the pet.");
    expect(petErrorMessage("busy")).toBe("busy");
  });
});
