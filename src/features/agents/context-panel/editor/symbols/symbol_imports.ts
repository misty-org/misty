// Adapted from Orca, src/renderer/src/lib/editor/navigation/
// import-candidate-paths.ts and import-path-resolver.ts. MIT, Copyright (c) 2026 Lovecast Inc.
type LanguageFamilyId = "ecmascript" | "python";
const ECMASCRIPT_SUFFIXES = [
  ".ts",
  ".tsx",
  ".js",
  ".jsx",
  ".mts",
  ".cts",
  ".mjs",
  ".cjs",
  ".d.ts",
  "/index.ts",
  "/index.tsx",
  "/index.js",
  "/index.jsx",
  "/index.d.ts",
  "",
] as const;

const EXTENSION_CANDIDATES_BY_FAMILY: Record<LanguageFamilyId, readonly string[]> = {
  ecmascript: ECMASCRIPT_SUFFIXES,
  python: [".py", ".pyi", "/__init__.py", ""],
};
const ES_SUFFIX_SUBSTITUTIONS: Record<string, readonly string[]> = {
  ".mjs": [".mjs", ".mts", ".d.mts"],
  ".cjs": [".cjs", ".cts", ".d.cts"],
  ".js": [".js", ".ts", ".tsx", ".d.ts"],
  ".jsx": [".jsx", ".tsx", ".ts", ".d.ts"],
};

export function isRelativeSpecifier(specifier: string): boolean {
  return (
    specifier.startsWith("./") ||
    specifier.startsWith("../") ||
    specifier === "." ||
    specifier === ".."
  );
}

/** Normalizes a POSIX relative path under the worktree root, rejecting null bytes, absolute/UNC/drive paths, and escapes above root. */
export function normalizePosixUnderRoot(
  rawPath: string,
  options?: { allowRoot?: boolean },
): string | null {
  if (!rawPath || rawPath.includes("\0")) {
    return null;
  }
  const slashed = rawPath.replace(/\\/g, "/");
  if (slashed.startsWith("/") || /^[a-zA-Z]:/.test(slashed)) {
    return null;
  }
  const stack: string[] = [];
  for (const part of slashed.split("/")) {
    if (!part || part === ".") {
      continue;
    }
    if (part === "..") {
      if (stack.length === 0) {
        return null;
      }
      stack.pop();
      continue;
    }
    stack.push(part);
  }
  if (stack.length > 0) {
    return stack.join("/");
  }
  return options?.allowRoot ? "" : null;
}

/** Expands a normalized worktree-relative base path into ordered TS/JS candidate file paths. */
export function buildEcmascriptCandidatesForBase(resolvedBase: string): string[] {
  const suffixMatch = /\.(mjs|cjs|jsx|js)$/i.exec(resolvedBase);
  if (suffixMatch) {
    const ext = suffixMatch[0].toLowerCase();
    const stem = resolvedBase.slice(0, -ext.length);
    const substitutions = ES_SUFFIX_SUBSTITUTIONS[ext] ?? [ext];
    const result = [resolvedBase];
    for (const sub of substitutions) {
      const candidate = `${stem}${sub}`;
      if (!result.includes(candidate)) {
        result.push(candidate);
      }
    }
    return result;
  }

  const lastSegment = resolvedBase.slice(resolvedBase.lastIndexOf("/") + 1);
  const hasExplicitExtension = lastSegment.includes(".");
  const orderedSuffixes = hasExplicitExtension ? ["", ...ECMASCRIPT_SUFFIXES] : ECMASCRIPT_SUFFIXES;
  const result: string[] = [];
  const seen = new Set<string>();
  for (const suffix of orderedSuffixes) {
    const candidate = `${resolvedBase}${suffix}`;
    if (!seen.has(candidate)) {
      seen.add(candidate);
      result.push(candidate);
    }
  }
  return result;
}

/** Resolves a relative specifier to candidate worktree-relative POSIX paths (rejecting escapes above root). */
export function buildRelativeImportCandidates(
  currentRelativePath: string,
  specifier: string,
  family: LanguageFamilyId,
): string[] {
  const normalizedCurrent = currentRelativePath.replace(/\\/g, "/").replace(/^\/+/, "");
  const currentDirParts = normalizedCurrent.split("/").slice(0, -1);

  const resolvedBase =
    family === "python"
      ? resolvePythonRelativeSpecifier(currentDirParts, specifier)
      : resolvePosixRelativeSpecifier(currentDirParts, specifier);

  if (!resolvedBase) {
    return [];
  }

  if (family === "ecmascript") {
    return buildEcmascriptCandidatesForBase(resolvedBase);
  }

  const lastSegment = resolvedBase.slice(resolvedBase.lastIndexOf("/") + 1);
  const hasExplicitExtension = lastSegment.includes(".");
  const extensions = EXTENSION_CANDIDATES_BY_FAMILY[family] ?? [""];
  const orderedSuffixes = hasExplicitExtension ? ["", ...extensions] : extensions;

  const result: string[] = [];
  const seen = new Set<string>();
  for (const suffix of orderedSuffixes) {
    const candidate = `${resolvedBase}${suffix}`;
    if (!seen.has(candidate)) {
      seen.add(candidate);
      result.push(candidate);
    }
  }
  return result;
}

function resolvePosixRelativeSpecifier(baseDirParts: string[], specifier: string): string | null {
  const combined = [...baseDirParts, ...specifier.replace(/\\/g, "/").split("/")].join("/");
  return normalizePosixUnderRoot(combined);
}

function resolvePythonRelativeSpecifier(baseDirParts: string[], specifier: string): string | null {
  if (specifier.includes("/") || specifier.includes("\\") || specifier.includes("\0")) {
    return null;
  }
  const dotsMatch = /^(\.+)(.*)$/.exec(specifier);
  if (!dotsMatch) {
    return null;
  }
  const leadingDots = dotsMatch[1].length;
  const moduleRest = dotsMatch[2];
  const stack = [...baseDirParts];
  for (let i = 1; i < leadingDots; i += 1) {
    if (stack.length === 0) {
      return null;
    }
    stack.pop();
  }
  if (moduleRest) {
    for (const segment of moduleRest.split(".")) {
      if (segment) {
        stack.push(segment);
      }
    }
  }
  return stack.length > 0 ? normalizePosixUnderRoot(stack.join("/")) : null;
}

export type LocalSymbolImport = {
  /** Import specifier, e.g. `./utils`, `../types`, or `@/store/index`. */
  specifier: string;
  /** Original exported name to search for in the target file (handles `as` aliases). */
  importedName: string;
  /** True when the binding comes from a default import (`import foo from './bar'`). */
  isDefault?: boolean;
  /** True when the binding comes from a namespace import (`import * as ns from './bar'`). */
  isNamespace?: boolean;
};

const ES_NAMED_IMPORT_STATEMENT =
  /^[^\S\r\n]*import\s+(?:type\s+)?((?:[$\w]+\s*,\s*)?(?:\{[^};]{0,2048}\}|\*\s+as\s+[$\w]+)|[$\w]+)\s+from\s+['"]([^'"\n]{1,512})['"]/gm;
const PYTHON_FROM_IMPORT_STATEMENT =
  /^[^\S\r\n]*from\s+(\.+[\w.]*)\s+import\s+(?:\(([^)]{0,2048})\)|([^\n#]{1,512}))/gm;

/** Finds an import in `sourceText` that binds `symbolName` locally. */
export function findLocalSymbolImport(
  sourceText: string,
  symbolName: string,
  family: LanguageFamilyId,
): LocalSymbolImport | null {
  if (!symbolName || !sourceText.includes(symbolName)) {
    return null;
  }
  if (family === "ecmascript") {
    for (const match of sourceText.matchAll(ES_NAMED_IMPORT_STATEMENT)) {
      const clause = match[1]?.trim();
      const specifier = match[2];
      if (!clause || !specifier) {
        continue;
      }
      if (!isRelativeSpecifier(specifier)) {
        continue;
      }
      const resolved = matchEsImportClause(clause, symbolName);
      if (resolved) {
        return { specifier, ...resolved };
      }
    }
    return null;
  }
  if (family === "python") {
    for (const match of sourceText.matchAll(PYTHON_FROM_IMPORT_STATEMENT)) {
      const specifier = match[1];
      const rawNames = match[2] ?? match[3];
      if (!specifier || !rawNames) {
        continue;
      }
      const cleaned = rawNames.replace(/#[^\n]*/g, "");
      for (const part of cleaned.split(",")) {
        const trimmed = part.trim();
        if (!trimmed) {
          continue;
        }
        const aliasMatch = /^(\w+)\s+as\s+(\w+)$/.exec(trimmed);
        if (aliasMatch) {
          if (aliasMatch[2] === symbolName) {
            return { specifier, importedName: aliasMatch[1] };
          }
        } else if (trimmed === symbolName) {
          return { specifier, importedName: symbolName };
        }
      }
    }
    return null;
  }
  return null;
}

function matchEsImportClause(
  clause: string,
  symbolName: string,
): Omit<LocalSymbolImport, "specifier"> | null {
  const namespaceMatch = /(?:^|,)\s*\*\s+as\s+([$\w]+)\s*$/.exec(clause);
  if (namespaceMatch?.[1] === symbolName) {
    return { importedName: symbolName, isNamespace: true };
  }
  const bindings = namespaceMatch ? clause.slice(0, namespaceMatch.index) : clause;
  const braceStart = bindings.indexOf("{");
  const braceEnd = bindings.lastIndexOf("}");
  if (braceStart !== -1 && braceEnd > braceStart) {
    const inside = bindings.slice(braceStart + 1, braceEnd);
    for (const rawItem of inside.split(",")) {
      const item = rawItem.replace(/^\s*type\s+/, "").trim();
      if (!item) {
        continue;
      }
      const aliasMatch = /^([$\w]+)\s+as\s+([$\w]+)$/.exec(item);
      if (aliasMatch) {
        if (aliasMatch[2] === symbolName) {
          return { importedName: aliasMatch[1] };
        }
      } else if (item === symbolName) {
        return { importedName: symbolName };
      }
    }
  }
  const beforeBrace = (braceStart !== -1 ? bindings.slice(0, braceStart) : bindings)
    .replace(/,\s*$/, "")
    .trim();
  return beforeBrace === symbolName ? { importedName: symbolName, isDefault: true } : null;
}
