import {
  diskPathOf,
  isAbsoluteFolder,
  parseRemoteFolder,
  sameHost,
} from "@misty/core/project/remoteFolder";
import type { Item } from "../turns/turnItemTypes";

const EDIT_TOOLS =
  /^(edit|multiedit|notebookedit|write|create|replace|str_replace|insert|(edit|write|create|replace|patch|delete|update)_?(text_?)?file|apply_?patch)$/i;

const text = (value: unknown) => (typeof value === "string" && value ? [value] : []);

/** The files an agent's step says it changes. */
export function editedPaths(item: Item): string[] {
  if (item.type === "file_change") {
    const all = [item.path, ...item.changes.flatMap((it) => [it.path, it.moveTo ?? ""])];
    return [...new Set(all.filter(Boolean))];
  }
  if (item.type !== "tool" || item.server || !item.input || typeof item.input !== "object")
    return [];
  const input = item.input as Record<string, unknown>;
  const kind = typeof input.kind === "string" ? input.kind : "";
  if (!EDIT_TOOLS.test(item.name) && !/^(edit|delete|move)$/.test(kind)) return [];
  const places = Array.isArray(input.locations) ? input.locations : [];
  return [
    ...new Set([
      ...text(input.file_path),
      ...text(input.filePath),
      ...text(input.notebook_path),
      ...text(input.path),
      ...places.flatMap((place: unknown) =>
        place && typeof place === "object" ? text((place as { path?: unknown }).path) : [],
      ),
    ]),
  ];
}

/**
 * A path inside `folder`, from an absolute one or one relative to `cwd`. The same path on another
 * computer is another file.
 */
export function pathInFolder(folder: string, path: string, cwd = folder): string | undefined {
  const file = parseRemoteFolder(path);
  if (file || (parseRemoteFolder(folder) && isAbsoluteFolder(path))) {
    if (!sameHost(folder, path)) return undefined;
  }
  [folder, path, cwd] = [diskPathOf(folder), diskPathOf(path), diskPathOf(cwd)];
  const plain = (value: string) => value.replaceAll("\\", "/");
  const absolute = /^([/\\]|[a-zA-Z]:[\\/])/.test(path);
  const parts: string[] = [];
  for (const part of (absolute ? plain(path) : `${plain(cwd)}/${plain(path)}`).split("/")) {
    if (part === "..") parts.pop();
    else if (part && part !== ".") parts.push(part);
  }
  const root = plain(folder).split("/").filter(Boolean);
  if (parts.length <= root.length || root.some((part, index) => part !== parts[index])) return;
  return parts.slice(root.length).join("/");
}

const FORMATTERS =
  /^(prettier|eslint|biome|oxlint|dprint|rustfmt|gofmt|goimports|black|ruff|isort|autopep8|yapf|clang-format|stylelint|swiftformat|ktlint)$/;
const RUNNERS =
  /^(sudo|env|command|time|nohup|npx|bunx|pnpx|uvx|pnpm|yarn|bun|npm|uv|poetry|exec|dlx|run|-\S*|\w+=\S*)$/;
const CHANGES_NAMES = /^(rm|rmdir|unlink|mv|cp|trash|git-rm)$/;
const CHANGES_TEXT = /^(touch|tee|patch|truncate|dd|install|ln)$/;
const INTERPRETERS = /^(python[\d.]*|node|deno|ruby|perl|php|bash|sh|zsh)$/;

/**
 * Whether one of an agent's commands was written to change this file. Git and formatters touch
 * files nobody meant to have reviewed, and reading a file isn't changing it.
 */
export function commandChanges(
  command: string,
  file: { absolute: string; relative: string; gone: boolean },
): boolean {
  const names = (token: string) => {
    const name = token.replaceAll("\\", "/").replace(/^\.\//, "").replace(/\/+$/, "");
    return (
      !!name &&
      name !== "." &&
      (name === file.absolute || name === file.relative || file.relative.endsWith(`/${name}`))
    );
  };
  const holds = (token: string) => {
    const name = token.replaceAll("\\", "/").replace(/^\.\//, "").replace(/\/+$/, "");
    return !!name && (file.relative.startsWith(`${name}/`) || file.absolute.startsWith(`${name}/`));
  };
  const words = (part: string) => part.split(/[\s"'`(){}[\],;]+/).filter(Boolean);
  // A script in the command names its files anywhere.
  const [first = ""] = command.split("\n");
  const programs = first.split(/&&|\|\||[;|]/).map((part) => {
    const all = words(part);
    const at = all.findIndex((word) => !RUNNERS.test(word));
    return { program: (all[at] ?? "").split("/").pop() ?? "", words: all.slice(at + 1), part };
  });
  const whole = words(command);
  return command
    .split(/&&|\|\||[;|\n]/)
    .concat(command)
    .some((part, index, parts) => {
      const script = index === parts.length - 1;
      const all = words(part);
      const at = all.findIndex((word) => !RUNNERS.test(word));
      const program = (all[at] ?? "").split("/").pop() ?? "";
      const rest = all.slice(at + 1);
      if (!script && program === "git") return false;
      if (!script && (FORMATTERS.test(program) || (program === "cargo" && rest[0] === "fmt")))
        return false;
      if (script)
        return (
          programs.some((it) => INTERPRETERS.test(it.program)) &&
          /<<|\s-(c|e|pi|i)\b/.test(command) &&
          whole.some(names)
        );
      for (const [, target] of part.matchAll(/(?:^|[^<>=-])>{1,2}\s*["']?([^\s"'<>&|;]+)/g))
        if (names(target!)) return true;
      if (CHANGES_NAMES.test(program))
        return rest.some((word) => names(word) || (file.gone && holds(word)));
      if (CHANGES_TEXT.test(program)) return rest.some(names);
      if (/^(sed|perl|ruby)$/.test(program) && rest.some((word) => /^-\w*i|^--in-place/.test(word)))
        return rest.some(names);
      return false;
    });
}
