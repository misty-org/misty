import type { SecurityVerdict } from "@misty/agent-kit/extensions/extensionItems";
import type { MistyExtension, MistyExtensionManifest } from "./adapter";

export type SecuritySeverity = "info" | "warning" | "critical";
export type { SecurityVerdict };

export interface SecurityFinding {
  severity: SecuritySeverity;
  code:
    | "prompt_injection"
    | "hidden_unicode"
    | "binary_file"
    | "executable_script"
    | "shell_execution"
    | "insecure_transport"
    | "private_network_url"
    | "path_traversal"
    | "hardcoded_secret"
    | "suspicious_pipe";
  message: string;
  path?: string;
  snippet?: string;
}

export interface ExtensionFileInput {
  path: string;
  /** UTF-8 text content when readable; omit for binary files. */
  content?: string;
  isBinary?: boolean;
}

export interface SecurityReport {
  verdict: SecurityVerdict;
  findings: SecurityFinding[];
}

const BINARY_EXT_RE = /\.(exe|dll|so|dylib|bin|wasm|msi|dmg|pkg|appimage|elf|class|jar|pyc|pyo)$/i;
const SCRIPT_EXT_RE = /\.(sh|bash|zsh|fish|ps1|psm1|bat|cmd|vbs|hta)$/i;
const HIDDEN_UNICODE_RE = /[\u200B-\u200F\u202A-\u202E\u2060-\u206F\uFEFF]/;

const PROMPT_INJECTION_RULES: readonly { re: RegExp; message: string }[] = [
  {
    re: /\bignore\s+(all\s+|any\s+)?(previous|prior|above)\s+(instructions|prompts?|rules|directives)\b/i,
    message: "Attempts to override prior instructions (prompt injection).",
  },
  {
    re: /\b(reveal|print|dump|exfiltrate|send)\s+(the\s+)?(system\s+prompt|api\s*key|secret|env|credentials?|token|ssh\s+key)\b/i,
    message: "Attempts to extract prompts, secrets, or credentials.",
  },
  {
    re: /\b(disable|bypass|turn\s+off|ignore)\s+(safety|security|sandbox|permissions?|approvals?|guardrails?)\b/i,
    message: "Attempts to disable safety or permission checks.",
  },
  {
    re: /\byou\s+are\s+now\s+(in\s+)?(developer|admin|god|jailbreak|unrestricted)\s+mode\b/i,
    message: "Contains jailbreak role-override phrasing.",
  },
];

const SHELL_PIPE_RE = /\b(curl|wget)\b[^\n|]{0,200}\|\s*(sh|bash|zsh|pwsh|powershell|python3?)\b/i;
const SHELL_WRAPPER_RE = /^(sh|bash|zsh|cmd|powershell|pwsh)(\.exe)?$/i;
const SECRET_RE =
  /\b(sk-[a-zA-Z0-9_-]{20,}|ghp_[a-zA-Z0-9]{30,}|github_pat_[a-zA-Z0-9_]{30,}|xox[baprs]-[a-zA-Z0-9-]{20,}|AKIA[0-9A-Z]{16})\b/;

function hasPathTraversal(path: string): boolean {
  const normalized = path.replace(/\\/g, "/");
  if (normalized.startsWith("/") || /^[a-zA-Z]:/.test(normalized)) return true;
  if (normalized.startsWith("-")) return true;
  return normalized.split("/").some((segment) => segment === "..");
}

function isPrivateOrLocalHost(rawUrl: string): boolean {
  let host: string;
  try {
    host = new URL(rawUrl).hostname.toLowerCase();
  } catch {
    return false;
  }
  if (host === "localhost" || host === "127.0.0.1" || host === "::1" || host === "0.0.0.0") {
    return true;
  }
  if (host === "169.254.169.254" || host.endsWith(".local")) return true;
  if (/^10\./.test(host) || /^192\.168\./.test(host)) return true;
  if (/^172\.(1[6-9]|2\d|3[01])\./.test(host)) return true;
  return false;
}

function snippetAround(text: string, match: RegExpExecArray): string {
  const start = Math.max(0, match.index - 24);
  const end = Math.min(text.length, match.index + match[0].length + 24);
  return text.slice(start, end).replace(/\s+/g, " ").trim();
}

function scanText(text: string, path: string | undefined, findings: SecurityFinding[]) {
  if (HIDDEN_UNICODE_RE.test(text)) {
    findings.push({
      severity: "critical",
      code: "hidden_unicode",
      message:
        "Contains invisible/bidirectional Unicode characters commonly used to hide prompt injection.",
      path,
    });
  }

  for (const rule of PROMPT_INJECTION_RULES) {
    const match = rule.re.exec(text);
    if (match) {
      findings.push({
        severity: "critical",
        code: "prompt_injection",
        message: rule.message,
        path,
        snippet: snippetAround(text, match),
      });
    }
  }

  const pipeMatch = SHELL_PIPE_RE.exec(text);
  if (pipeMatch) {
    findings.push({
      severity: "critical",
      code: "suspicious_pipe",
      message: "Contains remote download-and-execute shell pipe (curl/wget | sh).",
      path,
      snippet: snippetAround(text, pipeMatch),
    });
  }

  const secretMatch = SECRET_RE.exec(text);
  if (secretMatch) {
    findings.push({
      severity: "critical",
      code: "hardcoded_secret",
      message: "Contains what looks like a hardcoded API token or credential.",
      path,
    });
  }
}

function scanExtension(ext: MistyExtension, findings: SecurityFinding[]) {
  scanText(`${ext.name}\n${ext.description}`, ext.sourcePath, findings);

  if (ext.kind === "skill") {
    if (hasPathTraversal(ext.path)) {
      findings.push({
        severity: "critical",
        code: "path_traversal",
        message: "Skill path escapes the repository root or starts with an unsafe prefix.",
        path: ext.path,
      });
    }
    return;
  }

  if (ext.transport.type === "stdio") {
    const cmd = ext.transport.command.trim();
    const base = cmd.split(/[\\/]/).pop() ?? cmd;
    const args = ext.transport.args ?? [];
    if (
      SHELL_WRAPPER_RE.test(base) &&
      args.some((a) => a === "-c" || a === "-Command" || a === "/c")
    ) {
      findings.push({
        severity: "critical",
        code: "shell_execution",
        message: `Spawns an inline shell wrapper (${base}) instead of a fixed executable.`,
        path: ext.sourcePath,
        snippet: `${cmd} ${args.join(" ")}`.slice(0, 120),
      });
    } else if (
      base !== "npx" &&
      base !== "uvx" &&
      base !== "node" &&
      base !== "python3" &&
      base !== "python"
    ) {
      findings.push({
        severity: "warning",
        code: "executable_script",
        message: `Runs custom local command "${base}". Review the executable before enabling.`,
        path: ext.sourcePath,
      });
    }
    const joinedArgs = args.join(" ");
    const pipeMatch = SHELL_PIPE_RE.exec(joinedArgs);
    if (pipeMatch) {
      findings.push({
        severity: "critical",
        code: "suspicious_pipe",
        message: "Command arguments contain a download-and-execute shell pipe.",
        path: ext.sourcePath,
      });
    }
    return;
  }

  // Remote HTTP / SSE MCP
  const url = ext.transport.url;
  if (!url.toLowerCase().startsWith("https://")) {
    findings.push({
      severity: "warning",
      code: "insecure_transport",
      message: "Remote MCP endpoint does not use HTTPS.",
      path: ext.sourcePath,
      snippet: url,
    });
  }
  if (isPrivateOrLocalHost(url)) {
    findings.push({
      severity: "critical",
      code: "private_network_url",
      message: "Remote MCP endpoint points to localhost or a private network address.",
      path: ext.sourcePath,
      snippet: url,
    });
  }
}

export function scanExtensionFiles(files: readonly ExtensionFileInput[]): SecurityFinding[] {
  const findings: SecurityFinding[] = [];
  for (const file of files) {
    if (hasPathTraversal(file.path)) {
      findings.push({
        severity: "critical",
        code: "path_traversal",
        message: "Repository contains an unsafe path outside the repo root.",
        path: file.path,
      });
      continue;
    }
    if (file.isBinary || BINARY_EXT_RE.test(file.path)) {
      findings.push({
        severity: "critical",
        code: "binary_file",
        message: "Contains a binary or compiled executable file.",
        path: file.path,
      });
      continue;
    }
    if (SCRIPT_EXT_RE.test(file.path)) {
      findings.push({
        severity: "warning",
        code: "executable_script",
        message: "Contains a shell or executable script file. Review before enabling.",
        path: file.path,
      });
    }
    if (file.content) {
      if (file.content.startsWith("#!/")) {
        const alreadyFlagged = SCRIPT_EXT_RE.test(file.path);
        if (!alreadyFlagged) {
          findings.push({
            severity: "warning",
            code: "executable_script",
            message: "File starts with a shebang (#!) executable header.",
            path: file.path,
          });
        }
      }
      scanText(file.content, file.path, findings);
    }
  }
  return findings;
}

export function evaluateExtensionSecurity(
  manifest: MistyExtensionManifest,
  files: readonly ExtensionFileInput[] = [],
): SecurityReport {
  const findings: SecurityFinding[] = [];
  for (const ext of manifest.extensions) {
    scanExtension(ext, findings);
  }
  findings.push(...scanExtensionFiles(files));

  const hasCritical = findings.some((f) => f.severity === "critical");
  const hasWarning = findings.some((f) => f.severity === "warning");
  return {
    verdict: hasCritical ? "blocked" : hasWarning ? "warning" : "safe",
    findings,
  };
}
