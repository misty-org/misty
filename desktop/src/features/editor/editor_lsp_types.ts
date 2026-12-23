import type { ProjectTarget } from "./project_access";

export type LspLanguage = "typescript" | "python" | "rust" | "go";

export type LspState = "running" | "starting" | "restarting" | "stopped" | "crashed" | "missing";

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

const isWindowsRoot = (root: string) => /^([a-z]:|[\\/]{2})/i.test(root);
const slashed = (root: string) =>
  (isWindowsRoot(root) ? root.replace(/\\/g, "/") : root).replace(/\/+$/, "");

/** A file's address for a language server: on any system, and whatever its name holds. */
export function filePathToUri(root: string, relative: string): string {
  const folder = slashed(root);
  const file = isWindowsRoot(root) ? relative.replace(/\\/g, "/") : relative;
  const path = file ? `${folder}/${file.replace(/^\/+/, "")}` : folder;
  const [host, rest] = path.startsWith("//")
    ? [path.slice(2).split("/", 1)[0]!, path.slice(2).replace(/^[^/]*/, "")]
    : ["", path.startsWith("/") ? path : `/${path}`];
  const encoded = rest
    .split("/")
    .map((part, index) => (index === 1 && /^[a-z]:$/i.test(part) ? part : encodeURIComponent(part)))
    .join("/");
  return `file://${host}${encoded}`;
}

/** Where a server's address is in the project. Servers write drives and spaces their own way. */
export function uriToRelativePath(root: string, uri: string): string | null {
  const match = /^file:\/\/([^/]*)(\/.*)$/i.exec(uri);
  if (!match) return null;
  let path: string;
  try {
    path = decodeURIComponent(match[2]!);
  } catch {
    return null;
  }
  const folder = slashed(root);
  const windows = isWindowsRoot(root);
  if (match[1] && match[1].toLowerCase() !== "localhost") path = `//${match[1]}${path}`;
  else if (windows) path = path.replace(/^\/(?=[a-z]:)/i, "");
  // Windows doesn't tell upper and lower case apart.
  const same = (value: string) => (windows ? value.toLowerCase() : value);
  if (same(path) === same(folder)) return "";
  if (!same(path).startsWith(`${same(folder)}/`)) return null;
  const relative = path.slice(folder.length + 1);
  return relative.split("/").some((part) => part === "..") ? null : relative;
}
