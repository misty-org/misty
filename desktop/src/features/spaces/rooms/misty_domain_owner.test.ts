import { beforeEach, expect, it, vi } from "vitest";
import { checkDomainOwner } from "./misty_domain_owner";

const host = vi.hoisted(() => ({
  account: "a",
  space: "s",
  label: "w",
  profile: "p",
  windowId: "one",
  generation: 1,
  switching: false,
  reference: false,
  joined: true,
  entry: vi.fn(),
}));

vi.mock("@/api/client/session", () => ({
  readAPISessionGeneration: () => host.generation,
  isAPISessionTransitioning: () => host.switching,
}));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@tauri-apps/api/webview", () => ({ getCurrentWebview: () => ({ label: host.label }) }));
vi.mock("@/features/agents", () => ({
  loadRunEntry: host.entry,
  agentAccountId: () => host.account,
  LocalToolRejected: class extends Error {
    constructor(
      readonly code: string,
      message: string,
    ) {
      super(message);
    }
  },
}));
vi.mock("@/features/app-windows", () => ({
  spaceWindow: () => ({ spaceId: host.space }),
  useProfileWindowStore: {
    getState: () => ({ windowId: host.windowId, profile: { id: host.profile } }),
  },
}));
vi.mock("@/features/spaces/list/use_spaces_store", () => ({
  useSpacesStore: {
    getState: () => ({ referenceOnly: host.reference, spaces: host.joined ? [{ id: "s" }] : [] }),
  },
}));

const entry = { runId: "r", account: "a", windowLabel: "w", spaceId: "s" };
const check = (signal = new AbortController().signal, lifetime = new AbortController().signal) =>
  checkDomainOwner("r", signal, lifetime);

beforeEach(() => {
  Object.assign(host, {
    account: "a",
    space: "s",
    label: "w",
    profile: "p",
    windowId: "one",
    generation: 1,
    switching: false,
    reference: false,
    joined: true,
  });
  host.entry.mockReset().mockResolvedValue(entry);
});

it.each([
  { account: "b" },
  { runId: "other" },
  { windowLabel: "other" },
  { windowLabel: "", toolsWindowLabel: "other" },
])("rejects a mismatched standby owner %o", async (mismatch) => {
  host.entry.mockResolvedValue({ ...entry, ...mismatch });
  await expect(check()).rejects.toMatchObject({ code: "app_unavailable" });
});

it("allows Space switching for personal window tools", async () => {
  host.entry.mockResolvedValue({ ...entry, spaceId: "other" });
  const current = await check();
  host.space = "third";
  host.joined = false;
  expect(current).not.toThrow();
});

it.each([
  { account: "b" },
  { profile: "other" },
  { windowId: "two" },
  { generation: 2 },
  { switching: true },
])("rechecks the owner after awaiting tool setup %o", async (change) => {
  const current = await check();
  expect(current).not.toThrow();
  Object.assign(host, change);
  expect(current).toThrow("original Misty");
});

it("declines a handoff after the window changed while loading the run", async () => {
  host.entry.mockImplementation(async () => {
    host.generation++;
    return entry;
  });
  await expect(check()).rejects.toMatchObject({ code: "app_unavailable" });
});

it("checks both request cancellation and withdrawal of the standby", async () => {
  for (const source of [0, 1]) {
    const controllers = [new AbortController(), new AbortController()];
    const current = await check(controllers[0]!.signal, controllers[1]!.signal);
    controllers[source]!.abort();
    expect(current).toThrow("original Misty");
  }
});
