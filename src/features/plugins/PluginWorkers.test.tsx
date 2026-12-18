import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  canonicalConsentKey,
  ELEVATED_TRUST_WARNING,
  ESCALATION_WARNING,
  isElevatedTrustRelease,
} from "./consent";
import { loadPluginFolder } from "./folder";
import { inspect } from "./manifest";
import { PluginsPage } from "./PluginsPage";
import { pluginScope } from "./index";

const env = vi.hoisted(() => ({
  invoke: vi.fn(),
}));
vi.mock("@/shared/platform/native_invoke", () => ({ invoke: env.invoke }));
vi.mock("@/features/shortcuts", () => ({
  invokeShortcutCommand: vi.fn(() => true),
  detectShortcutPlatform: () => "macos",
  registerShortcutFallback: () => () => {},
}));

const WASM_ADD_B64 =
  "data:application/wasm;base64," +
  btoa(
    String.fromCharCode(
      0x00,
      0x61,
      0x73,
      0x6d,
      0x01,
      0x00,
      0x00,
      0x00,
      0x01,
      0x07,
      0x01,
      0x60,
      0x02,
      0x7f,
      0x7f,
      0x01,
      0x7f,
      0x03,
      0x02,
      0x01,
      0x00,
      0x07,
      0x07,
      0x01,
      0x03,
      0x61,
      0x64,
      0x64,
      0x00,
      0x00,
      0x0a,
      0x09,
      0x01,
      0x07,
      0x00,
      0x20,
      0x00,
      0x20,
      0x01,
      0x6a,
      0x0b,
    ),
  );

const OPENAPI_SAMPLE = JSON.stringify({
  openapi: "3.1.0",
  info: { title: "Demo API", version: "1.0.0" },
  servers: [{ url: "https://api.example.com/v1" }],
  paths: {
    "/issues/{id}": {
      get: { operationId: "getIssue", summary: "Fetch issue" },
    },
  },
});

const store = new Map<string, { revision: number; state: unknown }>();
const scope = pluginScope("user", "default", "phase3");

beforeEach(() => {
  store.clear();
  vi.clearAllMocks();
  env.invoke.mockImplementation(async (command: string, args: Record<string, unknown>) => {
    if (command === "settings_session_state") {
      return store.get(String(args.scope)) ?? { revision: 0, state: null };
    }
    if (command === "settings_session_commit") {
      const s = String(args.scope);
      const current = store.get(s) ?? { revision: 0, state: null };
      const next = { revision: current.revision + 1, state: args.document };
      store.set(s, next);
      return next;
    }
    if (command === "ext_consent_grant") {
      return { ok: true };
    }
    if (command === "host_plugins_list") return [];
    if (command === "skills_discover") return [];
    if (command === "direct_apps_list") return [];
    return { ok: true };
  });
});

afterEach(() => {
  cleanup();
});

describe("Wasmtime plugin workers, hooks, connectors, and consent escalation", () => {
  it("unlocks Wasmtime workers, hooks, events, and OpenAPI connectors without Elevated Trust warning", () => {
    const manifest = JSON.stringify({
      manifestVersion: 1,
      id: "acme-worker",
      publisher: "acme",
      name: "Acme Wasm Worker",
      version: "1.0.0",
      engines: { misty: ">=0.3.0" },
      execution: "worker",
      worker: { runtime: "wasm", entry: "dist/worker.wasm" },
      capabilities: [
        { kind: "workspace:read" },
        { kind: "secrets:own" },
        { kind: "space:read" },
        { kind: "network:http" },
      ],
      contributes: {
        hooks: [
          { event: "editor.save.before", onError: "pass" },
          { event: "link.open.before", onError: "deny" },
        ],
        events: ["pane.opened", "space.changed"],
        connectors: [
          {
            id: "demo",
            name: "Demo Tracker",
            openapi: "connectors/demo.openapi.json",
            allowedHosts: ["api.example.com"],
            authSecretKey: "api_token",
          },
        ],
      },
    });
    const release = inspect(manifest, "file", {
      "dist/worker.wasm": WASM_ADD_B64,
      "connectors/demo.openapi.json": OPENAPI_SAMPLE,
    });
    expect(release.unsupported).toEqual([]);
    expect(release.workerSpec).toEqual({ runtime: "wasm", entry: "dist/worker.wasm" });
    expect(release.mistyHooks).toEqual([
      { event: "link.open.before", onError: "deny", timeoutMs: undefined },
    ]);
    expect(release.mistyEvents).toEqual(["pane.opened", "space.changed"]);
    expect(release.connectors).toHaveLength(1);
    expect(release.warnings).not.toContain(ELEVATED_TRUST_WARNING);
    expect(isElevatedTrustRelease(release.profile, release.workerSpec?.runtime)).toBe(false);
  });

  it("flags Elevated Trust for node and native workers and rejects missing worker entry", () => {
    const nodeManifest = JSON.stringify({
      manifestVersion: 1,
      id: "acme-node",
      publisher: "acme",
      name: "Acme Node Worker",
      version: "1.0.0",
      engines: { misty: ">=0.3.0" },
      execution: "worker",
      worker: { runtime: "node", entry: "dist/worker.mjs" },
      capabilities: [{ kind: "workspace:read" }],
      contributes: {
        hooks: [{ event: "editor.save.before", onError: "pass" }],
      },
    });

    const missing = inspect(nodeManifest, "file", {});
    expect(missing.unsupported.some((msg) => msg.includes("dist/worker.mjs"))).toBe(true);

    const present = inspect(nodeManifest, "file", {
      "dist/worker.mjs": "export function handle() { return { ok: true }; }",
    });
    expect(present.unsupported).toEqual([]);
    expect(present.warnings).toContain(ELEVATED_TRUST_WARNING);
    expect(isElevatedTrustRelease(present.profile, present.workerSpec?.runtime)).toBe(true);
  });

  it("rejects vmRecipes when the declared recipe JSON file is missing", () => {
    const release = inspect(
      JSON.stringify({
        manifestVersion: 2,
        id: "vm-only",
        publisher: "acme",
        name: "VM Only",
        version: "1.0.0",
        engines: { orca: ">=1.8.0" },
        execution: "declarative",
        capabilities: [],
        contributes: {
          vmRecipes: [{ path: "vm/dev.json" }],
        },
      }),
      "file",
    );
    expect(release.unsupported.some((msg) => msg.includes("vm/dev.json"))).toBe(true);
  });

  it("produces order-independent canonical consent keys and detects escalation", () => {
    const a = canonicalConsentKey("trusted-worker", "wasm", ["secrets:own", "workspace:read"]);
    const b = canonicalConsentKey("trusted-worker", "wasm", ["workspace:read", "secrets:own"]);
    expect(a).toBe(b);

    const escalatedCap = canonicalConsentKey("trusted-worker", "wasm", [
      "workspace:read",
      "secrets:own",
      "workspace:write",
    ]);
    expect(escalatedCap).not.toBe(a);

    const escalatedRuntime = canonicalConsentKey("trusted-worker", "node", [
      "workspace:read",
      "secrets:own",
    ]);
    expect(escalatedRuntime).not.toBe(a);
  });

  it("loads .wasm workers and connector specs from imported plugin folders", async () => {
    const manifestText = JSON.stringify({
      manifestVersion: 1,
      id: "folder-wasm",
      publisher: "acme",
      name: "Folder Wasm",
      version: "1.0.0",
      engines: { misty: ">=0.3.0" },
      execution: "worker",
      worker: { runtime: "wasm", entry: "dist/worker.wasm" },
      capabilities: [{ kind: "workspace:read" }],
      contributes: {
        connectors: [{ id: "api", name: "API", openapi: "openapi.json" }],
      },
    });
    const wasmBytes = new Uint8Array([0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00]);
    const encoder = new TextEncoder();
    const release = await loadPluginFolder([
      {
        webkitRelativePath: "folder-wasm/misty-extension.json",
        size: manifestText.length,
        text: async () => manifestText,
        arrayBuffer: async () => encoder.encode(manifestText).buffer,
      },
      {
        webkitRelativePath: "folder-wasm/dist/worker.wasm",
        size: wasmBytes.byteLength,
        text: async () => "",
        arrayBuffer: async () => wasmBytes.buffer,
      },
      {
        webkitRelativePath: "folder-wasm/openapi.json",
        size: OPENAPI_SAMPLE.length,
        text: async () => OPENAPI_SAMPLE,
        arrayBuffer: async () => encoder.encode(OPENAPI_SAMPLE).buffer,
      },
    ]);
    expect(release.unsupported).toEqual([]);
    expect(release.assets["dist/worker.wasm"]).toMatch(/^data:application\/wasm;base64,/);
    expect(release.assets["openapi.json"]).toBe(OPENAPI_SAMPLE);
  });

  it("shows Approve & Update and records consent when an update escalates capabilities", async () => {
    const v1 = JSON.stringify({
      manifestVersion: 1,
      id: "escalating-ext",
      publisher: "acme",
      name: "Escalating Ext",
      version: "1.0.0",
      engines: { misty: ">=0.3.0" },
      execution: "declarative",
      capabilities: [],
      contributes: {
        commands: [{ id: "tasks", title: "Tasks", action: "view.tasks" }],
      },
    });
    const v2 = JSON.stringify({
      manifestVersion: 1,
      id: "escalating-ext",
      publisher: "acme",
      name: "Escalating Ext",
      version: "2.0.0",
      engines: { misty: ">=0.3.0" },
      execution: "declarative",
      capabilities: [{ kind: "space:read" }],
      contributes: {
        commands: [{ id: "tasks", title: "Tasks", action: "view.tasks" }],
      },
    });

    render(<PluginsPage scope={scope} />);
    await waitFor(() => expect(screen.getByLabelText("Plugin manifest")).toBeTruthy());

    const input = screen.getByLabelText("Plugin manifest") as HTMLInputElement;
    fireEvent.change(input, {
      target: { files: [new File([v1], "misty-extension.json", { type: "application/json" })] },
    });
    const installBtn = await screen.findByRole("button", { name: "Install" });
    fireEvent.click(installBtn);
    await waitFor(() =>
      expect(env.invoke).toHaveBeenCalledWith("ext_consent_grant", {
        installId: "file.escalating-ext",
        executionProfile: "declarative",
        workerRuntime: null,
        capabilities: [],
      }),
    );

    fireEvent.change(input, {
      target: { files: [new File([v2], "misty-extension.json", { type: "application/json" })] },
    });
    expect(await screen.findByText(ESCALATION_WARNING)).toBeTruthy();
    const approveBtn = await screen.findByRole("button", { name: "Approve & Update" });
    fireEvent.click(approveBtn);
    await waitFor(() =>
      expect(env.invoke).toHaveBeenCalledWith("ext_consent_grant", {
        installId: "file.escalating-ext",
        executionProfile: "declarative",
        workerRuntime: null,
        capabilities: [{ kind: "space:read" }],
      }),
    );
  });
});
