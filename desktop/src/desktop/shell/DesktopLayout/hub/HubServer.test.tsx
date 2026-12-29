import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { ServerStatus } from "@misty/work/account/server_info";
import { clearCachedResources } from "@/api/cache/cached_resource";
import { APIRequestError } from "@/api/client/errors";

const mocks = vi.hoisted(() => ({
  request: vi.fn(),
  invoke: vi.fn(),
  capabilities: vi.fn(),
  cloud: false,
}));
vi.mock("@/api/client/request", async (original) => ({
  ...(await original<object>()),
  apiRequest: mocks.request,
}));
vi.mock("@/shared/platform/native_invoke", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => undefined) }));
vi.mock("@/api/deployment/server_choice", async (original) => ({
  ...(await original<object>()),
  isMistyCloud: () => mocks.cloud,
  useServerChoice: (read: (state: { choice: unknown }) => unknown) =>
    read({ choice: { mode: "server", url: "https://misty.example.com/v1" } }),
}));
vi.mock("@/features/account", async () => ({
  ...(await vi.importActual<object>("@/features/account/setup/server_address")),
  accountAPI: { serverCapabilities: mocks.capabilities },
  ServerSection: () => <p>misty.example.com</p>,
  OwnerCodeForm: () => null,
  useAuth: () => ({ user: { id: "ada", email: "ada@example.com" } }),
}));

import { useServerActionStore, useServerWizardStore } from "@/features/server-setup";
import { HubServer } from "./HubServer";

const status: ServerStatus = {
  version: "1.4.0",
  started_at: "2026-12-26T08:00:00Z",
  health: [
    { id: "database", ok: true, detail: "" },
    { id: "storage", ok: false, detail: "The bucket is full." },
  ],
  backups: { last_at: "2026-12-26T03:00:00Z", ok: true, detail: "" },
  update: { latest: "1.5.0", available: true, checked_at: "2026-12-26T08:00:00Z" },
};
const saved = {
  address: "root@203.0.113.5",
  hostname: "misty.example.com",
  ownerEmail: "",
  step: "owner",
  done: ["install", "owner"],
  version: "1.4.0",
  updatedAt: 1,
};
const done = { ok: true, problems: [], version: "1.5.0", url: "https://misty.example.com" };

function native(setups: unknown[], answers: Record<string, unknown> = {}) {
  mocks.invoke.mockImplementation(async (command: string) =>
    command === "server_wizard_state"
      ? { saved: setups, tokenUrl: "", tokenPermissions: [], ports: [] }
      : answers[command],
  );
}

const statusReads = () =>
  mocks.request.mock.calls.filter(([path]) => path === "/server/status").length;

beforeEach(() => {
  vi.clearAllMocks();
  mocks.cloud = false;
  mocks.request.mockResolvedValue(status);
  mocks.capabilities.mockResolvedValue({ google_sign_in: true, has_owner: true });
  clearCachedResources();
  useServerWizardStore.setState({ info: null, error: "" });
  useServerActionStore.setState({ runs: {} });
  native([]);
});
afterEach(cleanup);

it("shows the owner how the server is doing, and updates it over SSH", async () => {
  native([saved], { server_wizard_update: done });
  render(<HubServer />);
  expect(await screen.findByText("The bucket is full.")).toBeTruthy();
  expect(screen.getByText(/1.5.0 is ready/)).toBeTruthy();
  expect(screen.queryByText("Set up a server")).toBeNull();
  fireEvent.click(await screen.findByRole("button", { name: "Update" }));
  await waitFor(() =>
    expect(mocks.invoke).toHaveBeenCalledWith("server_wizard_update", { address: saved.address }),
  );
  await waitFor(() => expect(statusReads()).toBe(2));
});

it("offers to connect when another computer set the server up", async () => {
  render(<HubServer />);
  expect(await screen.findByText("Look after it from here")).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Back up now" })).toBeNull();
});

it("says only a plain line to everyone else, and offers a server of their own", async () => {
  mocks.request.mockRejectedValue(new APIRequestError("Not the owner", 403));
  render(<HubServer />);
  expect(await screen.findByText("The server’s owner looks after them.")).toBeTruthy();
  expect(screen.queryByText("Database")).toBeNull();
  expect(screen.getByRole("button", { name: "Set up" })).toBeTruthy();
});

it("checks over SSH when the server itself doesn't answer", async () => {
  mocks.request.mockRejectedValue(new Error("Could not reach Misty server."));
  native([saved], {
    server_wizard_check: {
      ok: false,
      problems: [],
      facts: {
        version: "1.4.0",
        latest: "1.4.0",
        updateAvailable: false,
        diskFreeGb: 2,
        services: [{ id: "tunnel", name: "Tunnel", ok: false, detail: "It stopped." }],
      },
    },
  });
  render(<HubServer />);
  expect(await screen.findByText("It stopped.")).toBeTruthy();
  expect(screen.getByRole("button", { name: "Back up now" })).toBeTruthy();
});

it("goes on with a setup that was left", async () => {
  mocks.request.mockRejectedValue(new APIRequestError("Not the owner", 403));
  native([{ ...saved, hostname: "new.example.com", step: "calls", done: ["install"] }]);
  render(<HubServer />);
  expect(await screen.findByText("Go on with new.example.com")).toBeTruthy();
  expect(screen.getByText("Step 6 of 8")).toBeTruthy();
});
