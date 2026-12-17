import { beforeEach, expect, it, vi } from "vitest";
import { requestRendererReload } from "./renderer_reload";

const state = vi.hoisted(() => ({
  dirty: false,
  blocked: false,
  settings: false,
  generation: 1,
  side: "personal",
  recovery: {
    accountId: "me",
    usable: true,
    issue: null,
    saves: { pending: [] as string[], failed: [] },
  },
  confirm: vi.fn(),
  flush: vi.fn(),
  reload: vi.fn(),
}));
vi.mock("@misty/ui", () => ({ notify: vi.fn() }));
vi.mock("@/features/agents/project_repository", () => ({ hasDirtyChatEditors: () => state.dirty }));
vi.mock("@/features/settings", () => ({ blockIfUnsaved: () => state.settings }));
vi.mock("@/features/app-windows", () => ({
  flushWorkspaceRecovery: state.flush,
  reloadBlocked: () => state.blocked,
  nativeWorkspaceRecoveryEnabled: () => true,
  useWorkspaceStore: { getState: () => state },
  useWorkspaceRecoveryState: { getState: () => state.recovery },
}));
vi.mock("@/api/client/session", () => ({
  readAPIAccountId: () => "me",
  isAPISignedOut: () => false,
  isAPISessionTransitioning: () => false,
  readAPISessionGeneration: () => state.generation,
}));
vi.mock("@/shared/platform/mobile", () => ({ isMobileApp: () => false }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@/shared/lib/confirm_action", () => ({ confirmAction: state.confirm }));
beforeEach(() => {
  vi.resetAllMocks();
  state.settings = state.dirty = state.blocked = false;
  state.confirm.mockResolvedValue(true);
  state.flush.mockResolvedValue(undefined);
  state.recovery.saves.pending = [];
});
it("waits for approval and durable recovery without restarting the host", async () => {
  state.confirm.mockResolvedValueOnce(false);
  await requestRendererReload(state.reload);
  expect(state.flush).not.toHaveBeenCalled();
  await Promise.all([requestRendererReload(state.reload), requestRendererReload(state.reload)]);
  expect(state.flush).toHaveBeenCalledTimes(1);
  expect(state.reload).toHaveBeenCalledTimes(1);
});
it.each(["dirty", "blocked", "settings"] as const)("protects %s changes", async (key) => {
  state[key] = true;
  await requestRendererReload(state.reload);
  expect(state.confirm).not.toHaveBeenCalled();
  expect(state.reload).not.toHaveBeenCalled();
});
it("rejects a session switch, pending saves and errors after confirmation", async () => {
  state.flush
    .mockImplementationOnce(async () => {
      state.generation++;
    })
    .mockRejectedValueOnce(Error("offline"))
    .mockImplementationOnce(async () => {
      state.recovery.saves.pending.push("draft");
    });
  for (let i = 0; i < 3; i++) await requestRendererReload(state.reload);
  expect(state.flush).toHaveBeenCalledTimes(3);
  expect(state.reload).not.toHaveBeenCalled();
});
