import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, it, expect, vi } from "vitest";
import { McpSecretDialog } from "./McpSecretDialog";
import {
  checkReference,
  destinations,
  planSecretServer,
  type SecretServer,
} from "./secret_reference";
import type { McpInventory } from "./types";
const host = vi.hoisted(() => ({
  invoke: vi.fn(),
  session: 1,
  onClose: vi.fn(),
  onAdded: vi.fn(),
}));
vi.mock("@/native/invoke", () => ({ invoke: host.invoke }));
vi.mock("@/api/client/session", () => ({
  readAPISessionGeneration: () => host.session,
  isAPISessionTransitioning: () => false,
  apiSessionInvalidEvent: "invalidate-test",
}));
const inventory: McpInventory = {
  collectedAt: 1,
  engines: (["claude", "codex"] as const).map((id) => ({
    id,
    available: true,
    support: "native",
    sources: [{ source: "claude_user", path: "/fixture", exists: true }],
    config: { entries: [], errors: [] },
    runtime: {
      status: "unsupported",
      reason: null,
      workspace: null,
      sessionId: null,
      collectedAt: null,
      entries: [],
    },
  })),
};
const ref = "op://Private/MCP Client/Section 1/token";
const fields: SecretServer = {
  engine: "claude",
  destination: "env",
  name: "docs",
  target: "docs-mcp",
  key: "API_KEY",
  reference: ref,
};
const original = HTMLElement.prototype.scrollIntoView;
beforeEach(() => {
  HTMLElement.prototype.scrollIntoView = vi.fn();
  vi.clearAllMocks();
  host.invoke.mockResolvedValue("ready");
});
afterEach(() => {
  cleanup();
  HTMLElement.prototype.scrollIntoView = original;
});
function setup() {
  return render(
    <McpSecretDialog inventory={inventory} onClose={host.onClose} onAdded={host.onAdded} />,
  );
}
const change = (label: string, value: string) =>
  fireEvent.change(screen.getByLabelText(label), { target: { value } });
const click = (name: string) => fireEvent.click(screen.getByRole("button", { name }));
async function choose(label: string, name: string) {
  fireEvent.keyDown(screen.getByLabelText(label), { key: "ArrowDown" });
  fireEvent.click(await screen.findByRole("option", { name }));
}
it("checks on explicit request and writes only the selected vault reference to the confirmed CLI after review", async () => {
  setup();
  expect(host.invoke).not.toHaveBeenCalled();
  change("1Password reference", ref);
  click("Check reference");
  await screen.findByText(/confirmed access/);
  expect(host.invoke).toHaveBeenCalledExactlyOnceWith("onepassword_check", {
    reference: ref,
    header: false,
  });
  change("Vault name or ID", "Work");
  const selected = ref.replace("Private", "Work");
  expect(screen.getByDisplayValue(selected)).toBeTruthy();
  expect(screen.queryByText(/confirmed access/)).toBeNull();
  await choose("Save in", "Claude Code");
  change("New server name", "docs");
  change("Local executable name without arguments", "docs-mcp");
  change("Variable name", "API_KEY");
  click("Review server");
  expect(host.invoke).toHaveBeenCalledOnce();
  click("Check reference");
  await screen.findByText(/confirmed access/);
  click("Review server");
  expect(await screen.findByText(/Claude Code will save the reference as API_KEY/)).toBeTruthy();
  expect(host.invoke).toHaveBeenCalledTimes(2);
  click("Add server");
  await waitFor(() => expect(host.onAdded).toHaveBeenCalledOnce());
  expect(host.invoke).toHaveBeenLastCalledWith("engine_mcp_add", {
    request: {
      engine: "claude",
      name: "docs",
      ifAbsent: true,
      target: { transport: "stdio", command: "docs-mcp", args: [] },
      env: [["API_KEY", selected]],
      headers: [],
    },
  });
});
it("uses a Bearer pointer and never echoes a failed CLI response or adds after a session switch", async () => {
  setup();
  await choose("Use reference as", "Authorization bearer token");
  change("1Password reference", ref);
  click("Check reference");
  await screen.findByText(/confirmed access/);
  expect(host.invoke).toHaveBeenCalledExactlyOnceWith("onepassword_check", {
    reference: ref,
    header: true,
  });
  await choose("Save in", "Claude Code");
  change("New server name", "docs");
  change("HTTPS endpoint without credentials", "https://example.com/mcp");
  click("Review server");
  expect(
    await screen.findByText(/Authorization header sent to https:\/\/example.com\/mcp/),
  ).toBeTruthy();
  host.invoke.mockRejectedValueOnce(Error("credential-like private diagnostic"));
  click("Add server");
  await screen.findByText(/Couldn’t confirm/);
  expect(screen.queryByText(/private diagnostic/)).toBeNull();
  expect(host.invoke).toHaveBeenLastCalledWith("engine_mcp_add", {
    request: {
      engine: "claude",
      name: "docs",
      ifAbsent: true,
      target: { transport: "http", url: "https://example.com/mcp" },
      env: [],
      headers: [["Authorization", "Bearer " + ref]],
    },
  });
  click("Review server");
  host.session++;
  click("Add server");
  expect(host.onClose).toHaveBeenCalledOnce();
  expect(host.invoke).toHaveBeenCalledTimes(2);
});
it("keeps CLI output and failed vault reads out of the UI", async () => {
  expect(await checkReference("not-a-reference", "env")).toBe("invalid");
  expect(host.invoke).not.toHaveBeenCalled();
  host.invoke.mockResolvedValueOnce("private output").mockRejectedValueOnce(Error("failure text"));
  expect(await checkReference(ref, "header")).toBe("unavailable");
  expect(await checkReference(ref, "env")).toBe("unavailable");
});
it("rejects unsupported engines, disabled sources, credentials in URLs and argument injection", () => {
  expect(destinations(inventory, "header").map((engine) => engine.id)).toEqual(["claude"]);
  expect(destinations(inventory, "env").map((engine) => engine.id)).toEqual(["claude", "codex"]);
  expect(
    destinations(
      { ...inventory, engines: inventory.engines.map((e) => ({ ...e, available: false })) },
      "env",
    ),
  ).toEqual([]);
  for (const bad of [
    { target: "-x" },
    { target: "exec --flag" },
    { target: "../bin" },
    { name: "misty" },
    { reference: "ordinary text" },
    { key: "--flag" },
  ]) {
    expect(planSecretServer({ ...fields, ...bad }, inventory)).toHaveProperty("error");
  }
  for (const target of [
    "https://user:password@example.com",
    "https://trusted.example?q=t",
    "http://example.org",
    "https://example.org#token",
  ]) {
    expect(
      planSecretServer({ ...fields, destination: "header", target }, inventory),
    ).toHaveProperty("error");
  }
});

it("pins a named account for a check without saving an unbound server", async () => {
  setup();
  change("1Password reference", ref);
  change("1Password account", "studio");
  click("Check reference");
  await screen.findByText(/confirmed access/);
  expect(host.invoke).toHaveBeenCalledExactlyOnceWith("onepassword_check", {
    reference: { reference: ref, account: "studio" },
    header: false,
  });
  expect(screen.queryByLabelText("Save in")).toBeNull();
  click("Review server");
  expect(screen.queryByText("Review MCP server")).toBeNull();
  change("1Password account", "");
  expect(screen.queryByText(/confirmed access/)).toBeNull();
  expect(screen.getByLabelText("Save in")).toBeTruthy();
  expect(await checkReference(ref, "header", "--help")).toBe("invalid");
  expect(host.invoke).toHaveBeenCalledOnce();
});
