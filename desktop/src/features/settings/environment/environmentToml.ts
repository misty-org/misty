import { normalizeDeviceKind, type ApprovalPolicyMode, type EnvironmentTomlDraft } from "./types";

const ALLOWED_POLICIES: readonly ApprovalPolicyMode[] = [
  "plan",
  "supervised",
  "accept_edits",
  "auto",
  "full_access",
];

function quoteToml(value: string): string {
  return JSON.stringify(value.trim());
}

/**
 * Generates a clean, secret-free `~/.misty/environment.toml` file matching
 * `misty/desktop/src-tauri/crates/misty-agents/src/host/environment.rs` (`schema = 1`).
 */
export function generateEnvironmentToml(draft: EnvironmentTomlDraft): string {
  const kind = normalizeDeviceKind(draft.kind);
  const policy = ALLOWED_POLICIES.includes(draft.approvalPolicy)
    ? draft.approvalPolicy
    : "supervised";
  const folders = Array.from(new Set(draft.allowedFolders.map((f) => f.trim()).filter(Boolean)));
  const providers = Array.from(
    new Set(draft.providers.map((p) => p.trim().toLowerCase()).filter(Boolean)),
  );

  const lines: string[] = [
    "schema = 1",
    "",
    "[device]",
    `id = ${quoteToml(draft.deviceId)}`,
    `name = ${quoteToml(draft.deviceName)}`,
    `kind = ${quoteToml(kind)}`,
    "",
    "[location]",
  ];

  if (draft.root.trim()) {
    lines.push(`root = ${quoteToml(draft.root)}`);
  }

  lines.push("", "[sandbox]");
  if (draft.sandboxProfile.trim()) {
    lines.push(`profile = ${quoteToml(draft.sandboxProfile)}`);
  }
  lines.push(`approval_policy = ${quoteToml(policy)}`);
  lines.push(`allowed_folders = [${folders.map(quoteToml).join(", ")}]`);
  lines.push("", "[requirements]");
  lines.push(`providers = [${providers.map(quoteToml).join(", ")}]`);
  lines.push("");

  return lines.join("\n");
}

export function validateEnvironmentDraft(draft: EnvironmentTomlDraft): string | null {
  if (!draft.deviceId.trim()) return "Device ID is required.";
  if (!draft.deviceName.trim()) return "Device name is required.";
  const checkPath = (label: string, raw: string): string | null => {
    const trimmed = raw.trim();
    if (!trimmed) return null;
    if (trimmed.startsWith("-")) return `${label} must not start with "-".`;
    if (trimmed.split(/[\\/]/).includes("..")) {
      return `${label} must not contain "..".`;
    }
    return null;
  };
  const rootErr = checkPath("Location root", draft.root);
  if (rootErr) return rootErr;
  for (const folder of draft.allowedFolders) {
    const err = checkPath("Allowed folder", folder);
    if (err) return err;
  }
  if (!ALLOWED_POLICIES.includes(draft.approvalPolicy)) {
    return "Invalid approval policy.";
  }
  return null;
}
