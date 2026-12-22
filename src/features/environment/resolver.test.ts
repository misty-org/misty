import { describe, expect, it } from "vitest";
import { generateEnvironmentToml, validateEnvironmentDraft } from "./environment_toml";
import { resolveEnvironment } from "./resolver";
import { normalizeDeviceKind, type DeviceReality, type EnvironmentPreset } from "./types";

const BASE_DEVICE: DeviceReality = {
  deviceId: "dev_mac_1",
  deviceName: "MacBook Pro",
  kind: "local",
  online: true,
  maxApprovalPolicy: "accept_edits",
  installedProviders: ["claude", "codex"],
  authenticatedProviders: ["claude"],
  grantedFolders: [{ path: "/work/misty", access: "read_write" }],
  installedMcpServers: ["github"],
  authenticatedConnectors: ["linear"],
  approvedBrowserSites: ["github.com"],
  checkoutPath: "/work/misty",
  isGit: true,
  branch: "main",
  worktreeName: null,
};

const RUST_PRESET: EnvironmentPreset = {
  presetId: "preset_rust",
  name: "Rust Backend",
  spec: {
    provider: "claude",
    model: "claude-opus-4-6",
    reasoningEffort: "high",
    approvalPolicy: "auto",
    additionalFolders: ["/work/misty/crates", "/etc/secret"],
    mcpServers: ["github", "postgres"],
    browserSites: ["github.com", "bank.example.com"],
  },
  revision: 1,
  updatedAt: 1000,
};

describe("resolveEnvironment", () => {
  it("resolves inheritance precedence: default -> preset -> workspace -> session", () => {
    const resolved = resolveEnvironment({
      sessionId: "sess_1",
      workspaceId: "local-1",
      checkoutId: "main",
      preset: RUST_PRESET,
      workspaceOverride: {
        workspaceId: "local-1",
        presetId: "preset_rust",
        spec: { reasoningEffort: "medium", model: "claude-sonnet-4-6" },
        updatedAt: 2000,
      },
      sessionOverride: {
        sessionId: "sess_1",
        spec: { reasoningEffort: "max" },
        updatedAt: 3000,
      },
      device: BASE_DEVICE,
    });

    expect(resolved.provider.value).toBe("claude");
    expect(resolved.provider.source).toBe("preset");
    expect(resolved.provider.presetName).toBe("Rust Backend");
    expect(resolved.provider.applyTiming).toBe("new_session");

    expect(resolved.model.value).toBe("claude-sonnet-4-6");
    expect(resolved.model.source).toBe("workspace");
    expect(resolved.model.overridden).toBe(true);
    expect(resolved.model.inheritedValue).toBe("claude-opus-4-6");
    expect(resolved.model.applyTiming).toBe("next_turn");

    expect(resolved.reasoningEffort.value).toBe("max");
    expect(resolved.reasoningEffort.source).toBe("session");
    expect(resolved.reasoningEffort.inheritedValue).toBe("medium");
    expect(resolved.reasoningEffort.inheritedSource).toBe("workspace");
  });

  it("enforces non-escalation: preferences never grant folders, browser sites, or exceed device ceiling", () => {
    const resolved = resolveEnvironment({
      sessionId: "sess_2",
      workspaceId: "local-1",
      checkoutId: "main",
      preset: RUST_PRESET,
      repoScripts: {
        sourceFile: "misty.json",
        sha256: "a".repeat(64),
        trustedOnDevice: false,
      },
      device: BASE_DEVICE,
    });

    // Approval policy capped at device max ("accept_edits"), not escalated to "auto"
    expect(resolved.approvalPolicy.value).toBe("accept_edits");
    expect(resolved.diagnostics.some((d) => d.kind === "policy_capped_by_device")).toBe(true);

    // Granted subfolder allowed, ungranted folder stays pending
    expect(resolved.grantedAdditionalFolders).toEqual(["/work/misty/crates"]);
    expect(resolved.pendingAdditionalFolders).toEqual(["/etc/secret"]);
    expect(resolved.diagnostics.some((d) => d.kind === "missing_folder_grant")).toBe(true);

    // Unapproved browser site stays pending
    expect(resolved.approvedBrowserSites).toEqual(["github.com"]);
    expect(resolved.pendingBrowserSites).toEqual(["bank.example.com"]);
    expect(resolved.diagnostics.some((d) => d.kind === "missing_browser_site_grant")).toBe(true);

    // Missing MCP server and untrusted script flagged
    expect(resolved.diagnostics.some((d) => d.kind === "missing_mcp" && d.target === "postgres")).toBe(true);
    expect(resolved.diagnostics.some((d) => d.kind === "untrusted_script")).toBe(true);
    expect(resolved.canExecute).toBe(true);
  });

  it("blocks execution when selected device is offline or provider lacks credentials (no silent fallback)", () => {
    const offline = resolveEnvironment({
      sessionId: "sess_3",
      workspaceId: "local-1",
      checkoutId: "main",
      device: { ...BASE_DEVICE, online: false },
    });
    expect(offline.canExecute).toBe(false);
    expect(offline.diagnostics.some((d) => d.kind === "device_offline")).toBe(true);

    const missingCred = resolveEnvironment({
      sessionId: "sess_4",
      workspaceId: "local-1",
      checkoutId: "main",
      sessionOverride: {
        sessionId: "sess_4",
        spec: { provider: "codex" },
        updatedAt: 1000,
      },
      device: BASE_DEVICE,
    });
    expect(missingCred.canExecute).toBe(false);
    expect(missingCred.diagnostics.some((d) => d.kind === "missing_credential")).toBe(true);
  });

  it("supports non-Git folder workspaces cleanly", () => {
    const nonGit = resolveEnvironment({
      sessionId: "sess_5",
      workspaceId: "local-notes",
      checkoutId: "default",
      device: {
        ...BASE_DEVICE,
        checkoutPath: "/Users/me/notes",
        isGit: false,
        branch: "should-be-ignored",
        worktreeName: "wt",
      },
    });
    expect(nonGit.isGit).toBe(false);
    expect(nonGit.branch).toBeNull();
    expect(nonGit.worktreeName).toBeNull();
    expect(nonGit.workingDirectory.value).toBe("/Users/me/notes");
    expect(nonGit.canExecute).toBe(true);
  });

  it("normalizes legacy device kinds to local | remote and surfaces provider probe diagnostics", () => {
    expect(normalizeDeviceKind("local")).toBe("local");
    expect(normalizeDeviceKind("paired")).toBe("remote");
    expect(normalizeDeviceKind("ssh")).toBe("remote");
    expect(normalizeDeviceKind("cloud_vm")).toBe("remote");
    expect(normalizeDeviceKind("remote")).toBe("remote");

    const signedOut = resolveEnvironment({
      sessionId: "sess_6",
      workspaceId: "local-1",
      checkoutId: "main",
      device: {
        ...BASE_DEVICE,
        kind: "remote",
        providerStatuses: [
          {
            id: "claude",
            installed: true,
            version: "1.2.3",
            authState: "signed_out",
            checkedAtMs: 1000,
            setupHint: "Run `claude auth login` on homelab-1",
          },
        ],
      },
    });
    expect(signedOut.canExecute).toBe(false);
    expect(signedOut.device.value.kind).toBe("remote");
    expect(
      signedOut.diagnostics.some(
        (d) => d.kind === "provider_signed_out" && d.message.includes("claude auth login"),
      ),
    ).toBe(true);
  });

  it("generates and validates secret-free environment.toml drafts", () => {
    const draft = {
      deviceId: "homelab-1",
      deviceName: "Homelab Linux",
      kind: "remote" as const,
      root: "/srv/work/misty-org",
      sandboxProfile: "strict",
      approvalPolicy: "supervised" as const,
      allowedFolders: ["/srv/work/misty-org"],
      providers: ["claude", "codex"],
    };
    expect(validateEnvironmentDraft(draft)).toBeNull();
    const toml = generateEnvironmentToml(draft);
    expect(toml).toContain("schema = 1");
    expect(toml).toContain('kind = "remote"');
    expect(toml).toContain('root = "/srv/work/misty-org"');
    expect(toml).toContain('providers = ["claude", "codex"]');

    expect(
      validateEnvironmentDraft({ ...draft, root: "/srv/work/../etc" }),
    ).toMatch(/\.\./);
  });
});
