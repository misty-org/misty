import type { ProjectTarget } from "./project_access";

export type LspLanguage = "typescript" | "python" | "rust" | "go";

export type LspState =
  | "running"
  | "starting"
  | "restarting"
  | "stopped"
  | "crashed"
  | "missing";

export interface LspServerStatus {
  language: LspLanguage;
  state: LspState;
  binary: string | null;
  installHint: string | null;
  canInstall: boolean;
  detail: string | null;
}

export interface LspInstallResult {
  language: LspLanguage;
  installed: boolean;
  binary: string | null;
  message: string;
}

export type LspEvent =
  | { kind: "message"; root: string; language: LspLanguage; payload: string }
  | { kind: "status"; root: string; language: LspLanguage; state: LspState; detail: string | null };

export interface EditorLspPayload {
  targetKey: string;
  event: LspEvent;
}

export function detectLspLanguage(relativePath: string): LspLanguage | null {
  const lower = relativePath.toLowerCase();
  if (
    lower.endsWith(".ts") ||
    lower.endsWith(".tsx") ||
    lower.endsWith(".mts") ||
    lower.endsWith(".cts") ||
    lower.endsWith(".js") ||
    lower.endsWith(".jsx") ||
    lower.endsWith(".mjs") ||
    lower.endsWith(".cjs")
  ) {
    return "typescript";
  }
  if (lower.endsWith(".py") || lower.endsWith(".pyi")) return "python";
  if (lower.endsWith(".rs")) return "rust";
  if (lower.endsWith(".go")) return "go";
  return null;
}

export function lspLanguageId(relativePath: string): string {
  const lower = relativePath.toLowerCase();
  if (lower.endsWith(".tsx")) return "typescriptreact";
  if (lower.endsWith(".ts") || lower.endsWith(".mts") || lower.endsWith(".cts")) {
    return "typescript";
  }
  if (lower.endsWith(".jsx")) return "javascriptreact";
  if (lower.endsWith(".js") || lower.endsWith(".mjs") || lower.endsWith(".cjs")) {
    return "javascript";
  }
  if (lower.endsWith(".py") || lower.endsWith(".pyi")) return "python";
  if (lower.endsWith(".rs")) return "rust";
  if (lower.endsWith(".go")) return "go";
  return "plaintext";
}

export function lspLanguageDisplayName(language: LspLanguage): string {
  switch (language) {
    case "typescript":
      return "TypeScript / JavaScript";
    case "python":
      return "Python";
    case "rust":
      return "Rust";
    case "go":
      return "Go";
  }
}

export function projectTargetKey(target: ProjectTarget): string {
  if (target.kind === "local") return `local:${target.root}`;
  if (target.kind === "device") return `device:${target.deviceId}:${target.root}`;
  return `ssh:${target.remote}:${target.root}`;
}

export function filePathToUri(root: string, relative: string): string {
  const normalizedRoot = root.replace(/\\/g, "/").replace(/\/+$/, "");
  const cleanRel = relative.replace(/\\/g, "/").replace(/^\/+/, "");
  const joined = cleanRel ? `${normalizedRoot}/${cleanRel}` : normalizedRoot;
  const prefixed = joined.startsWith("/") ? joined : `/${joined}`;
  return `file://${encodeURI(prefixed)}`;
}

export function uriToRelativePath(root: string, uri: string): string | null {
  if (!uri.startsWith("file://")) return null;
  let decoded: string;
  try {
    decoded = decodeURI(uri.slice("file://".length));
  } catch {
    return null;
  }
  const normalizedRoot = root.replace(/\\/g, "/").replace(/\/+$/, "");
  // Handle Windows `/C:/...` URI prefix cleanly.
  const candidate =
    /^\/[a-zA-Z]:\//.test(decoded) && !normalizedRoot.startsWith("/")
      ? decoded.slice(1)
      : decoded;
  if (candidate === normalizedRoot) return "";
  const prefix = `${normalizedRoot}/`;
  if (candidate.startsWith(prefix)) return candidate.slice(prefix.length);
  return null;
}
