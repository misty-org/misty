import { indentedJson } from "../markdown/readable_json";

export interface StepCommand {
  command: string;
  description?: string;
}

/** The command a step ran. */
export function commandOf(args: unknown): StepCommand | null {
  if (!args) return null;
  if (typeof args === "string") {
    const command = args.trim();
    return command ? { command } : null;
  }
  if (typeof args === "object") {
    const record = args as Record<string, unknown>;
    const raw = [record.command, record.cmd, record.script].find(
      (value) => typeof value === "string" || Array.isArray(value),
    );
    const command = Array.isArray(raw) ? raw.map(String).join(" ") : (raw as string | undefined);
    const description = typeof record.description === "string" ? record.description : undefined;
    if (command?.trim()) return { command: command.trim(), description };
  }
  return null;
}

/** What a step answered, as text. */
export function resultText(result: unknown): { text: string; isError: boolean } | null {
  if (result == null) return null;
  if (typeof result === "string") {
    const trimmed = result.trim();
    return trimmed ? { text: indentedJson(trimmed) ?? trimmed, isError: false } : null;
  }
  if (typeof result === "object") {
    const record = result as Record<string, unknown>;
    const stdout = typeof record.stdout === "string" ? record.stdout.trim() : "";
    const stderr = typeof record.stderr === "string" ? record.stderr.trim() : "";
    const isError = Boolean(record.is_error || record.isError || (stderr && !stdout));
    if (stdout && stderr) return { text: `${stdout}\n--- stderr ---\n${stderr}`, isError };
    if (stderr) return { text: stderr, isError: true };
    if (stdout) return { text: stdout, isError: false };
    try {
      const text = JSON.stringify(result, null, 2);
      return text && text !== "{}" ? { text, isError } : null;
    } catch {
      return { text: String(result), isError: false };
    }
  }
  return { text: String(result), isError: false };
}

/** What a step was given, as text. */
export function argsText(args: unknown): string {
  if (args == null) return "";
  if (typeof args === "string") return indentedJson(args) ?? args.trim();
  try {
    const text = JSON.stringify(args, null, 2);
    return text && text !== "{}" && text !== "[]" ? text : "";
  } catch {
    return String(args);
  }
}
