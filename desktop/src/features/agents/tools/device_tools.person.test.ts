import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  call,
  failure,
  grant,
  lastJob,
  mocks,
  resetDeviceTools,
  scope,
  start,
  tab,
  workspace,
} from "./device_tools.test_fixtures";
import { followLocalRunEvents } from "@/features/agents/runs/local-run/local_run_events";
import type { AiInvocationDeviceContext } from "@misty/work/runs/invocation_types";
import type { AiInvocationRequest } from "@/features/agents/runs/invocations/invocation_request";
import { LocalToolRejected, LocalToolUncertain } from "./host";

beforeEach(resetDeviceTools);

describe("screen requests", () => {
  const events = () => {
    const seen: unknown[] = [];
    followLocalRunEvents("run", (event) => seen.push(event));
    return seen;
  };

  it("raises a request for a look, and ends the response", async () => {
    await start();
    const seen = events();
    await expect(call("screen.look", { reason: "see this" })).resolves.toMatchObject({
      status: "screen_requested",
      kind: "look",
    });
    expect(seen).toEqual([
      expect.objectContaining({
        type: "screen.request",
        screenRequest: { kind: "look", reason: "see this" },
      }),
    ]);
  });

  it("has nothing to add when the screen came with the request", async () => {
    await start({ capture: {} as AiInvocationRequest["capture"] });
    const seen = events();
    await expect(call("screen.look", { reason: "see this" })).resolves.toMatchObject({
      status: "open",
    });
    expect(seen).toEqual([]);
  });

  it("never works in the person's own tab", async () => {
    await start({}, [tab()]);
    const seen = events();
    await call("screen.open", { reason: "for the desktop", target: "desktop" });
    expect(seen).toEqual([
      expect.objectContaining({
        screenRequest: {
          kind: "desktop",
          reason: "for the desktop",
        },
      }),
    ]);
  });
});

describe("waiting for the person", () => {
  const input = { scopeId: scope, action: "sign_in", reason: "Sign in to continue" };

  it("refuses to wait on a screen the run can't see", async () => {
    await start({}, [{ ...tab(), capabilities: ["browser.navigate"] }]);
    const error = await failure(call("browser.request_user_action", input));
    expect((error as LocalToolRejected).code).toBe("tool_not_allowed");
  });
});

describe("the computer's own tools", () => {
  const folder: AiInvocationDeviceContext = {
    deviceId: "device",
    kind: "local_folder",
    opaqueRef: "folder-scope",
    displayName: "Docs",
    capabilities: ["folder.list", "folder.read", "folder.send"],
    metadata: { source: "shared-folder" },
    runGrant: grant,
  };

  it("finds a folder by its name or label and keeps paths inside it", async () => {
    await start({}, [folder]);
    await call("folder.list", { folder: "Docs (Mac)", path: "/Reports/" });
    expect(lastJob().input).toEqual({ scopeId: "folder-scope", relativePath: "Reports" });
    await expect(call("folder.read", { folder: "docs", path: "../secret" })).rejects.toThrow(
      "use a path inside the folder",
    );
    await expect(call("folder.read", { folder: "Other", path: "a" })).rejects.toThrow(
      "shared folders: Docs (Mac)",
    );
  });

  it("refuses a folder tool to a run with no folder", async () => {
    await start({}, [workspace]);
    await expect(call("folder.list", { folder: "Docs" })).rejects.toThrow("not allowed");
  });

  it("passes a command with the chat's folder, in the job's own words", async () => {
    await start({}, [workspace, { ...folder, capabilities: ["folder.read"] }]);
    await call("shell.run", { command: "ls", timeout_seconds: 5 });
    expect(lastJob().input).toEqual({
      command: "ls",
      timeoutSeconds: 5,
      folderScopeId: "folder-scope",
    });
  });

  it("makes a shell failure correctable, and a command that ran out of time uncertain", async () => {
    await start({}, [workspace]);
    mocks.execute.mockRejectedValueOnce(new Error("shell_job_invalid"));
    const error = await failure(call("shell.run", { command: "ls" }));
    expect(error).toBeInstanceOf(LocalToolRejected);
    expect(error.message).toContain("could not do that");
    mocks.execute.mockReturnValueOnce(new Promise(() => undefined));
    const stop = new AbortController();
    const running = failure(call("shell.run", { command: "ls" }, stop.signal));
    await vi.waitFor(() => expect(mocks.execute).toHaveBeenCalledTimes(2));
    stop.abort();
    expect(await running).toBeInstanceOf(LocalToolUncertain);
  });
});
