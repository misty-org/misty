import { beforeEach, expect, it, vi } from "vitest";
import { checkWindowOwner } from "./windowOwner";

const host = vi.hoisted(() => ({
  account: "a",
  profile: "p",
  windowId: "one",
  generation: 1,
  switching: false,
  entry: vi.fn(),
}));

vi.mock("@api/client/session", () => ({
  readAPISessionGeneration: () => host.generation,
  isAPISessionTransitioning: () => host.switching,
}));
vi.mock("@tauri-apps/api/webview", () => ({ getCurrentWebview: () => ({ label: "w" }) }));
vi.mock("@features/agents", () => ({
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
vi.mock("@app/windows", () => ({
  useProfileWindowStore: {
    getState: () => ({ windowId: host.windowId, profile: { id: host.profile } }),
  },
}));

const mine = { account: "a", profile: "p", windowId: "one", generation: 1, switching: false };
const entry = { runId: "r", account: "a", toolsWindowLabel: "w" };
const check = (cancelled = () => false) => checkWindowOwner("r", cancelled);
const refused = { code: "app_unavailable" };

beforeEach(() => {
  Object.assign(host, mine);
  host.entry.mockReset().mockResolvedValue(entry);
});

it("lets the window's own runs in, and one the window knows nothing about", async () => {
  await expect(check()).resolves.toBeUndefined();
  host.entry.mockResolvedValue(undefined);
  await expect(check()).resolves.toBeUndefined();
});

it.each([{ account: "b" }, { runId: "other" }, { toolsWindowLabel: "other" }])(
  "refuses a run of somewhere else %o",
  async (mismatch) => {
    host.entry.mockResolvedValue({ ...entry, ...mismatch });
    await expect(check()).rejects.toMatchObject(refused);
  },
);

it.each([
  { account: "b" },
  { profile: "other" },
  { windowId: "two" },
  { generation: 2 },
  { switching: true },
])("refuses when the window changed hands while the run was read %o", async (change) => {
  host.entry.mockImplementation(async () => {
    Object.assign(host, change);
    return { ...entry, account: "" };
  });
  await expect(check()).rejects.toMatchObject(refused);
});

it("refuses a call that was cancelled meanwhile", async () => {
  let cancelled = false;
  host.entry.mockImplementation(async () => {
    cancelled = true;
    return entry;
  });
  await expect(check(() => cancelled)).rejects.toMatchObject(refused);
});
