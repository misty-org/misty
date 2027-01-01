import { beforeEach, describe, expect, it, vi } from "vitest";
import { verifyPreview, type PausedPreview, type RecoveryContext } from "./previewHistory";
import { digest, scopeKeys } from "./workspaceRecoveryHelpers";
import { rememberSession, sessionKey } from "./workspaceSessions";

const local = vi.hoisted(() => ({ invoke: vi.fn(), read: vi.fn() }));
vi.mock("@features/agents", () => ({ readResourceSessions: local.read }));
vi.mock("@api/native/invoke", () => ({ invoke: local.invoke }));
const scope = JSON.stringify(["alice", "personal", "w", null]);
const root = "/approved";
const id = "mode-terminal-one";
const origin = "http://localhost:3789";
const workspace = "workspace";
const view = "editor";
const recovery: RecoveryContext = {
  account: "alice",
  entries: [
    { id: workspace, name: "Main", lastActivityAt: 1, status: "in-progress" },
    { id: "another", name: "Other", lastActivityAt: 2, status: "in-progress" },
  ],
};
const page = async (): Promise<PausedPreview> => {
  const key = await scopeKeys({
    scope,
    account: "alice",
    root,
    workspaceId: workspace,
    viewId: view,
  });
  return {
    paused: true,
    id: "hint",
    modeScope: scope,
    origin,
    folder: root,
    owner: "test",
    terminalHash: await digest(JSON.stringify([key!.view, id])),
  };
};
beforeEach(() => {
  sessionStorage.clear();
  local.invoke.mockReset().mockResolvedValue([{ terminalId: id, origin, localPreview: true }]);
  local.read.mockReset().mockResolvedValue([{ id, folder: root }]);
});
describe("preview recovery authority", () => {
  it("refuses a changed session, account, checkout or view before looking up ports", async () => {
    const tab = await page();
    const verify = (changed: PausedPreview, context = recovery, activeView = view) =>
      verifyPreview(changed, workspace, activeView, context, () => true);
    expect(await verify(tab, { ...recovery, account: "bob" })).toBeUndefined();
    expect(await verify({ ...tab, folder: "/different" })).toBeUndefined();
    expect(
      await verify({ ...tab, modeScope: JSON.stringify(["alice", "personal", "w", "shared"]) }),
    ).toBeUndefined();
    expect(await verify(tab, recovery, "split")).toBeUndefined();
    expect(await verify({ ...tab, origin: "https://localhost:3789/unsafe" })).toBeUndefined();
    local.read.mockResolvedValueOnce([{ id, folder: "/different" }]);
    expect(await verify(tab)).toBeUndefined();
    expect(local.invoke).not.toHaveBeenCalled();
  });
  it("requires an explicit native preview capability and an unambiguous current workspace", async () => {
    const tab = await page();
    local.invoke.mockResolvedValueOnce([{ terminalId: id, origin }]);
    expect(await verifyPreview(tab, workspace, view, recovery, () => true)).toBeUndefined();
    rememberSession(sessionKey(scope, "another"), id);
    expect(await verifyPreview(tab, workspace, view, recovery, () => true)).toBeUndefined();
    sessionStorage.clear();
    expect(await verifyPreview(tab, workspace, view, recovery, () => true)).toBe(id);
    for (const [method, params] of local.invoke.mock.calls) {
      expect(method).toBe("project_terminal_ports");
      expect(params).toEqual({ modeScope: scope, device: false, terminalIds: [id] });
    }
  });
  it("drops late ownership reports after a selection change", async () => {
    let focused = true;
    local.invoke.mockImplementationOnce(async () => {
      focused = false;
      return [{ terminalId: id, origin, localPreview: true }];
    });
    expect(
      await verifyPreview(await page(), workspace, view, recovery, () => focused),
    ).toBeUndefined();
  });
});
