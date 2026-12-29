import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { SharedAgentHere, SharedWorkspaceHere } from "./shared_native";
import { testMember, testWorkspace } from "./shared.test_fixtures";
import { useJoining, withProgress, type StepOutput } from "./use_joining";

const native = vi.hoisted(() => ({
  available: vi.fn(),
  check: vi.fn(),
  agent: vi.fn(),
  getProject: vi.fn(),
  runSetup: vi.fn(),
  stopSetup: vi.fn(),
}));
vi.mock("./shared_native", () => ({
  sharedHere: native,
  onSetupProgress: () => () => {},
  nativeProblem: (error: Error) => ({ kind: "", line: error.message }),
}));
const server = vi.hoisted(() => ({ join: vi.fn() }));
vi.mock("./shared_api", () => ({ sharedWorkspacesAPI: server }));
const list = vi.hoisted(() => ({ keep: vi.fn() }));
vi.mock("./use_shared_workspaces", () => ({ keepSharedWorkspace: list.keep }));
vi.mock("@/features/account/remote_devices", () => ({
  useCurrentDeviceId: () => "mac",
}));

const here = (over: Partial<SharedWorkspaceHere["setup"]> = {}): SharedWorkspaceHere => ({
  workspaceId: "w",
  folder: "/shop",
  project: { ready: true, problem: null },
  setup: {
    ready: true,
    version: 1,
    steps: [{ argv: ["npm", "ci"], done: true }],
    reviewFiles: [],
    changedFiles: [],
    changed: false,
    running: false,
    fingerprint: "seen",
    ...over,
  },
});
const agent: SharedAgentHere = {
  engineId: "claude",
  name: "Claude Code",
  installed: true,
  signedIn: true,
  ready: true,
  version: "2",
  problem: null,
  setupHint: null,
};
const notDone = testMember({
  project_ready: false,
  setup_version: 0,
  agent_ready: false,
  ready: false,
});

beforeEach(() => {
  native.available.mockReset().mockReturnValue(true);
  native.check.mockReset().mockResolvedValue(here());
  native.agent.mockReset().mockResolvedValue(agent);
  native.runSetup.mockReset();
  server.join.mockReset().mockResolvedValue(testWorkspace());
  list.keep.mockReset();
});

describe("joining on this computer", () => {
  it("tells the server what this computer has", async () => {
    renderHook(() => useJoining("ana", "ana", testWorkspace({ members: [notDone] })));
    await waitFor(() =>
      expect(server.join).toHaveBeenCalledExactlyOnceWith("s", "w", {
        device_id: "mac",
        project_ready: true,
        setup_version: 1,
        agent_ready: true,
      }),
    );
    await waitFor(() => expect(list.keep).toHaveBeenCalledWith(testWorkspace()));
  });

  it("says nothing the server already knows", async () => {
    const { result } = renderHook(() => useJoining("ana", "ana", testWorkspace()));
    await waitFor(() => expect(result.current.agent).toEqual(agent));
    expect(server.join).not.toHaveBeenCalled();
  });

  it("looks at nothing here while another computer was picked", async () => {
    const elsewhere = testMember({ device_id: "desk", ready: false });
    const { result } = renderHook(() =>
      useJoining("ana", "ana", testWorkspace({ members: [elsewhere] })),
    );
    expect(result.current.onThisComputer).toBe(false);
    await act(async () => {});
    expect(native.check).not.toHaveBeenCalled();
    expect(server.join).not.toHaveBeenCalled();
  });

  it("starts with nothing done on the computer that was picked", async () => {
    const { result } = renderHook(() => useJoining("ben", "ben", testWorkspace()));
    await act(() => result.current.pick("desk"));
    expect(server.join).toHaveBeenCalledExactlyOnceWith("s", "w", {
      device_id: "desk",
      project_ready: false,
      setup_version: 0,
      agent_ready: false,
    });
  });

  it("says why the steps failed, and keeps the ones that finished", async () => {
    const half = here({ ready: false });
    native.check.mockResolvedValue(half);
    native.runSetup.mockRejectedValue(new Error("npm stopped with code 1."));
    const { result } = renderHook(() =>
      useJoining("ana", "ana", testWorkspace({ members: [notDone] })),
    );
    await waitFor(() => expect(result.current.here).toEqual(half));
    await act(() => result.current.runSetup("seen"));
    expect(native.runSetup).toHaveBeenCalledWith("ana", expect.anything(), "seen");
    expect(result.current.problems.setup).toBe("npm stopped with code 1.");
    expect(result.current.busy).toBeUndefined();
    expect(result.current.here).toEqual(half);
  });
});

describe("a step's output", () => {
  const event = { workspaceId: "w", step: 0, exitCode: null };
  const none: ReadonlyMap<number, StepOutput> = new Map();

  it("follows a step from its start to its end", () => {
    let output = withProgress(none, { ...event, line: null, state: "running" });
    output = withProgress(output, { ...event, line: "added 12 packages", state: "running" });
    output = withProgress(output, { ...event, line: null, state: "failed", exitCode: 1 });
    expect(output.get(0)).toEqual({ state: "failed", exitCode: 1, lines: ["added 12 packages"] });
    output = withProgress(output, { ...event, line: null, state: "running" });
    expect(output.get(0)?.lines).toEqual([]);
  });

  it("keeps the end of a long one", () => {
    let output = none;
    for (let line = 0; line < 500; line += 1)
      output = withProgress(output, { ...event, line: String(line), state: "running" });
    expect(output.get(0)?.lines).toHaveLength(400);
    expect(output.get(0)?.lines.at(-1)).toBe("499");
  });
});
