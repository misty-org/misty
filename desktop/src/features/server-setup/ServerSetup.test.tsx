import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { ServerWizardProgress, ServerWizardState } from "./server_wizard";

const token = "cf-token-typed-by-the-person";
const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@/features/account", async () => ({
  ...(await vi.importActual<object>("@/features/account/setup/server_address")),
  OwnerCodeForm: () => null,
  useAuth: () => ({ user: null, logout: vi.fn() }),
}));
vi.mock("@/shared/platform/native_invoke", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => undefined) }));
vi.mock("@/shared/platform/open_external_link", () => ({ openSystemExternalLink: vi.fn() }));

import { ServerSetup } from "./ServerSetup";
import { useServerActionStore } from "./use_server_action_store";
import { useServerWizardStore } from "./use_server_wizard_store";

const left: ServerWizardProgress = {
  address: "root@203.0.113.5",
  hostname: "misty.example.com",
  ownerEmail: "",
  step: "cloudflare",
  done: ["start", "server", "domain"],
  version: "",
  updatedAt: 1,
};
const state = (saved: ServerWizardProgress[]): ServerWizardState => ({
  saved,
  tokenUrl: "https://dash.cloudflare.com/tokens",
  tokenPermissions: [
    { scope: "Account", name: "Cloudflare Tunnel", level: "Edit", why: "Connects the server" },
    { scope: "Zone", name: "DNS", level: "Edit", why: "Adds the address" },
  ],
  ports: [{ port: 7881, protocol: "tcp", why: "Calls" }],
});
const passed = { ok: true, problems: [] };

type Answers = Record<string, (args: Record<string, unknown>) => unknown>;
function answer(saved: ServerWizardProgress[], answers: Answers = {}) {
  mocks.invoke.mockImplementation(async (command: string, args: Record<string, unknown>) => {
    if (answers[command]) return answers[command](args);
    if (command === "server_wizard_state") return state(saved);
    if (command === "server_wizard_save") return [args.progress];
    if (command === "server_wizard_ssh_key") return { publicKey: "ssh-ed25519 AAAA", path: "" };
    throw new Error(`unexpected ${command}`);
  });
}
const savedSetups = () =>
  mocks.invoke.mock.calls
    .filter(([command]) => command === "server_wizard_save")
    .map(([, args]) => args.progress as ServerWizardProgress);

const show = () =>
  render(
    <MemoryRouter>
      <ServerSetup onLeave={vi.fn()} onOwned={vi.fn()} />
    </MemoryRouter>,
  );
const button = (name: string) => screen.getByRole("button", { name }) as HTMLButtonElement;
const press = (name: string) => fireEvent.click(button(name));

beforeEach(() => {
  mocks.invoke.mockReset();
  useServerWizardStore.setState({ info: null, error: "" });
  useServerActionStore.setState({ runs: {} });
});
afterEach(cleanup);

it("says what it costs first, then asks for the server", async () => {
  answer([]);
  show();
  expect(await screen.findByText("Before you start")).toBeTruthy();
  expect(screen.getByText(/asks for a payment method/)).toBeTruthy();
  press("Continue");
  expect(await screen.findByText("Rent a server")).toBeTruthy();
  await waitFor(() => expect(savedSetups()[0]).toMatchObject({ step: "server", done: ["start"] }));
});

it("shows an unknown server's fingerprint before trusting it", async () => {
  let trusted = false;
  answer([{ ...left, address: "", step: "server", done: ["start"] }], {
    server_wizard_check: () => ({
      ok: trusted,
      problems: [],
      facts: { hostKey: trusted ? null : { type: "ED25519", fingerprint: "SHA256:abc" } },
    }),
    server_wizard_trust: () => {
      trusted = true;
      return null;
    },
  });
  show();
  fireEvent.change(await screen.findByLabelText("Server address"), {
    target: { value: "root@203.0.113.5" },
  });
  press("Check");
  expect(await screen.findByText(/SHA256:abc/)).toBeTruthy();
  press("Trust this server");
  expect(await screen.findByText("Choose its address")).toBeTruthy();
  expect(mocks.invoke).toHaveBeenCalledWith("server_wizard_trust", {
    address: "root@203.0.113.5",
    fingerprint: "SHA256:abc",
  });
});

it("says what is wrong with a domain and how to fix it", async () => {
  answer([{ ...left, hostname: "", step: "domain", done: ["start", "server"] }], {
    server_wizard_check: () => ({
      ok: false,
      problems: [{ what: "example.com isn’t on Cloudflare yet.", fix: "Change its name servers." }],
      facts: { domain: "example.com", nameServers: [], onCloudflare: false },
    }),
  });
  show();
  const address = await screen.findByLabelText("Address");
  fireEvent.change(address, { target: { value: "https://Misty.example.com/" } });
  press("Check");
  expect(await screen.findByText("example.com isn’t on Cloudflare yet.")).toBeTruthy();
  expect(screen.getByText("Change its name servers.")).toBeTruthy();
  expect(mocks.invoke).toHaveBeenCalledWith("server_wizard_check", {
    step: "domain",
    input: { hostname: "misty.example.com" },
  });
});

it("hands the token to the install and never saves it", async () => {
  answer([left], {
    server_wizard_check: () => ({
      ...passed,
      facts: { zone: "example.com", permissions: [], storageOn: true, writeChecked: true },
    }),
    server_wizard_install: () => ({
      ...passed,
      version: "1.4.0",
      url: "https://misty.example.com",
    }),
  });
  show();
  const field = await screen.findByLabelText("Cloudflare token");
  fireEvent.change(field, { target: { value: token } });
  fireEvent.keyDown(field, { key: "Enter" });
  await screen.findByText("Checked and ready");
  press("Continue");
  await screen.findByText("Install Misty");
  press("Install");
  expect(await screen.findByText("Open the ports for calls")).toBeTruthy();
  expect(mocks.invoke).toHaveBeenCalledWith("server_wizard_install", {
    address: left.address,
    hostname: left.hostname,
    token,
  });
  await waitFor(() => expect(savedSetups().at(-1)).toMatchObject({ step: "calls" }));
  expect(JSON.stringify(savedSetups())).not.toContain(token);
  expect(JSON.stringify(useServerActionStore.getState())).not.toContain(token);
});

it("doesn't go on until the recovery secret is saved", async () => {
  let path: string | null = null;
  answer(
    [{ ...left, step: "recovery", done: ["start", "server", "domain", "cloudflare", "install"] }],
    { server_wizard_recovery_save: () => ({ path }) },
  );
  show();
  await screen.findByText("Save the recovery secret");
  expect(button("Continue").disabled).toBe(true);
  // Closing the save dialog isn't saving.
  press("Save to a file");
  await waitFor(() => expect(button("Save to a file").disabled).toBe(false));
  expect(button("Continue").disabled).toBe(true);
  path = "/Users/ada/misty-recovery.txt";
  press("Save to a file");
  await waitFor(() => expect(button("Continue").disabled).toBe(false));
  expect(mocks.invoke).toHaveBeenCalledWith("server_wizard_recovery_save", {
    address: left.address,
  });
});
