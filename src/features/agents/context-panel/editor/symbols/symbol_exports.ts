// Adapted from Orca src/renderer/src/lib/editor/navigation/{barrel-reexport-resolver,
// ecmascript-module-exports,named-reexport-specifiers}.ts. MIT, Copyright (c) 2026 Lovecast Inc.
import {
  buildRelativeImportCandidates,
  isRelativeSpecifier,
  type LocalSymbolImport,
} from "./symbol_imports";
import { familyOf, parseSymbols, type SymbolSite } from "./symbol_syntax";

const MAX_REEXPORT_HOPS = 2;
const MAX_TOTAL_VISITED_FILES = 16;
export async function resolveDirectImport(
  relative: string,
  binding: LocalSymbolImport,
  files: ReadonlySet<string>,
  read: (path: string) => Promise<string | undefined>,
  signal: AbortSignal,
): Promise<SymbolSite[]> {
  const visited = new Set<string>();
  async function walk(
    from: string,
    specifier: string,
    name: string,
    hops: number,
    namespace = false,
  ): Promise<SymbolSite[]> {
    const family = familyOf(from);
    if (
      signal.aborted ||
      (family !== "python" && family !== "ecmascript") ||
      visited.size >= MAX_TOTAL_VISITED_FILES
    )
      return [];
    if (family === "ecmascript" && !isRelativeSpecifier(specifier)) return [];
    // Paths from source code never grant access. Only the existing checkout's
    // own filtered index can supply a path to the scoped file reader.
    const target = buildRelativeImportCandidates(from, specifier, family).find(
      (path) => familyOf(path) === family && files.has(path),
    );
    if (!target) return [];
    const key = target + "\0" + name;
    if (visited.has(key)) return [];
    visited.add(key);
    const text = await read(target);
    if (text === undefined || signal.aborted) return [];
    const moduleStart = {
      name,
      relative: target,
      line: 1,
      column: 1,
      kind: "module",
      excerpt: "",
      score: 1,
    };
    if (namespace) return [moduleStart];
    const doc = await parseSymbols({ relative: target, text, signal, module: true });
    if (signal.aborted) return [];
    const links = doc.exports.filter((link) => link.exportedName === name);
    const local = links.find((link) => !link.specifier)?.sourceName ?? name;
    const sites = doc.sites.filter((site) => site.name === local);
    if (sites.length) return sites;
    if (hops > 0) {
      const follow =
        links.length || name === "default"
          ? links
          : doc.exports.filter((link) => link.exportedName === "*");
      for (const link of follow) {
        if (!link.specifier || visited.size >= MAX_TOTAL_VISITED_FILES || signal.aborted) break;
        const next = await walk(
          target,
          link.specifier,
          link.sourceName === "*" ? name : link.sourceName,
          hops - 1,
          link.namespace,
        );
        if (next.length) return next;
      }
    }
    return name === "default" ? [moduleStart] : [];
  }
  return walk(
    relative,
    binding.specifier,
    binding.isDefault ? "default" : binding.importedName,
    MAX_REEXPORT_HOPS,
    binding.isNamespace,
  );
}
