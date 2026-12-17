// Orca's tree-sitter-document-queries and same-file-definition-scan adapted
// to the built-in CodeMirror grammars. MIT, Copyright (c) 2026 Lovecast Inc.
import { LanguageDescription, type syntaxTree } from "@codemirror/language";
import { languages } from "@codemirror/language-data";
import { Text } from "@codemirror/state";
import { scoreWorkspaceSymbolMatch } from "./symbol_ranking";

export const MAX_PARSE_BYTES = 512 * 1024;
const extensions = {
  ecmascript: ["ts", "tsx", "js", "jsx", "cts", "mts", "cjs", "mjs"],
  python: ["py", "pyi"],
  rust: ["rs"],
  go: ["go"],
  java: ["java"],
  cpp: ["c", "cpp", "h", "cc", "cxx", "hpp", "hh", "hxx"],
  php: ["php"],
};
type Family = keyof typeof extensions;
const families = new Map(
  (Object.keys(extensions) as Family[]).flatMap((family) =>
    extensions[family].map((extension) => [extension, family] as const),
  ),
);
export function familyOf(path: string) {
  return families.get(path.slice(path.lastIndexOf(".") + 1).toLowerCase());
}
export function includePattern(family?: Family) {
  const allowed = family ? extensions[family] : [...families.keys()];
  return allowed.map((extension) => "*." + extension).join(",");
}

type Node = ReturnType<typeof syntaxTree>["topNode"];
const identifiers =
  /^(?:VariableDefinition|VariableName|TypeName|TypeDefinition|PropertyDefinition|PropertyName|JSXIdentifier|BoundIdentifier|TypeIdentifier|ScopeIdentifier|Identifier|FieldIdentifier|DefName|FieldName|Definition|Name)$/;
const kinds = new Map([
  ["FunctionDeclaration", "function"],
  ["FunctionDefinition", "function"],
  ["FunctionItem", "function"],
  ["FunctionDecl", "function"],
  ["FunctionDeclarator", "function"],
  ["MethodDeclaration", "method"],
  ["MethodType", "method"],
  ["MethodDecl", "method"],
  ["ConstructorDeclaration", "method"],
  ["ClassDeclaration", "class"],
  ["ClassDefinition", "class"],
  ["ClassSpecifier", "class"],
  ["InterfaceDeclaration", "interface"],
  ["TraitItem", "trait"],
  ["TypeAliasDeclaration", "type"],
  ["TypeSpec", "type"],
  ["TypeItem", "type"],
  ["EnumDeclaration", "enum"],
  ["EnumItem", "enum"],
  ["EnumSpecifier", "enum"],
  ["StructItem", "struct"],
  ["StructSpecifier", "struct"],
  ["VariableDeclaration", "variable"],
  ["LetDeclaration", "variable"],
  ["VarSpec", "variable"],
  ["ConstSpec", "constant"],
  ["ConstItem", "constant"],
  ["InitDeclarator", "variable"],
  ["VariableDeclarator", "variable"],
  ["PropertyType", "property"],
  ["FieldDeclaration", "property"],
  ["FieldDecl", "property"],
  ["ModItem", "module"],
  ["NamespaceDeclaration", "module"],
  ["Parameter", "parameter"],
  ["FormalParameter", "parameter"],
  ["ParamList", "parameter"],
  ["ParameterDeclaration", "parameter"],
]);
function declaration(node: Node, family: Family) {
  const parent = node.parent;
  if (!parent) return;
  if (family === "python" && parent.name === "AssignStatement")
    return node.nextSibling?.name === "AssignOp" ? "variable" : undefined;
  // Binding nodes are distinct from values and annotations. Never treat the
  // identifier on the right of an assignment as the declared variable.
  switch (family) {
    case "ecmascript":
      if (!/Definition$/.test(node.name)) return;
      if (
        node.name === "VariableDefinition" &&
        node.nextSibling?.name === "Equals" &&
        node.nextSibling.nextSibling?.name === "ArrowFunction"
      )
        return "function";
      break;
    case "python":
      if (
        parent.name !== "ParamList" &&
        node.prevSibling?.name !== "class" &&
        node.prevSibling?.name !== "def"
      )
        return;
      break;
    case "rust":
      if (node.name === "TypeIdentifier" && !/^(?:Struct|Enum|Trait|Type)Item$/.test(parent.name))
        return;
      if (node.name === "Identifier" && node.prevSibling?.name === "=") return;
      break;
    case "go":
      if (node.name !== "DefName" && node.name !== "FieldName") return;
      break;
    case "java":
      if (node.name !== "Definition") return;
      break;
    case "cpp":
      if (parent.firstChild?.from !== node.from && node.name !== "TypeIdentifier") return;
      break;
    case "php":
      if (node.name !== "Name") return;
  }
  return kinds.get(parent.name);
}
function scopeOf(node: Node, kind: string) {
  let parent = node.parent?.parent;
  if (kind === "method" || kind === "property") return;
  while (parent?.parent) {
    if (
      /^(?:Block|Body|CompoundStatement|ClassBody)$/.test(parent.name) ||
      (kind === "parameter" && /^(?:Function|Method|ArrowFunction)/.test(parent.name))
    )
      return [parent.from, parent.to] as const;
    parent = parent.parent;
  }
}

// Orca named-reexport-specifiers.ts and ecmascript-module-exports.ts
type ExportLink = {
  sourceName: string;
  exportedName: string;
  specifier?: string;
  namespace?: boolean;
};
const ALIAS_EXPORT_PATTERN = /^([$\w]+)\s+as\s+([$\w]+)$/;
function parseNamedReexportItem(rawItem: string) {
  const item = rawItem.replace(/^\s*type\s+/, "").trim();
  if (!item) return;
  const alias = ALIAS_EXPORT_PATTERN.exec(item);
  return alias
    ? { sourceName: alias[1], exportedName: alias[2] }
    : { sourceName: item, exportedName: item };
}

export function moduleExports(node: Node, text: string): ExportLink[] {
  const value = node.getChild("String");
  const specifier =
    value && node.getChild("from") ? text.slice(value.from + 1, value.to - 1) : undefined;
  const group = node.getChild("ExportGroup");
  if (group && group.to - group.from <= 2048) {
    const body = text
      .slice(group.from + 1, group.to - 1)
      .replace(/\/\*[\s\S]*?(?:\*\/|$)|\/\/[^\n]*/g, " ");
    return body.split(",").flatMap((rawItem) => {
      const parsed = parseNamedReexportItem(rawItem);
      return parsed ? [{ ...parsed, specifier }] : [];
    });
  }
  const alias = node.getChild("VariableName");
  const name = alias ? text.slice(alias.from, alias.to) : undefined;
  if (node.getChild("Star") && specifier) {
    return [{ sourceName: "*", exportedName: name ?? "*", specifier, namespace: !!name }];
  }
  if (node.getChild("default")) {
    const decl = node.getChild("FunctionDeclaration") ?? node.getChild("ClassDeclaration");
    const id = decl?.getChild("VariableDefinition");
    const sourceName = name ?? (id ? text.slice(id.from, id.to) : undefined);
    if (sourceName) return [{ sourceName, exportedName: "default" }];
  }
  return [];
}

export interface SymbolSite {
  relative: string;
  line: number;
  column: number;
  name: string;
  kind: string;
  excerpt: string;
  score: number;
}
export interface ParsedSymbols {
  sites: SymbolSite[];
  imports: string;
  exports: ExportLink[];
  identifier: boolean;
}
export interface SyntaxRequest {
  relative: string;
  text: string;
  // Undefined lists the outline. Otherwise only matching sites are collected.
  query?: string;
  references?: boolean;
  partial?: boolean;
  module?: boolean;
  cursor?: number;
  signal: AbortSignal;
}

export async function parseSymbols({
  relative,
  text,
  query,
  references,
  partial,
  module,
  cursor,
  signal,
}: SyntaxRequest): Promise<ParsedSymbols> {
  const result: ParsedSymbols = { sites: [], imports: "", exports: [], identifier: false };
  const family = familyOf(relative);
  if (!family || signal.aborted || text.length > MAX_PARSE_BYTES) return result;
  const name = /\.pyi$/i.test(relative) ? "file.py" : relative.split("/").pop()!;
  const description = LanguageDescription.matchFilename(languages, name);
  if (!description) return result;
  const language = (await description.load()).language;
  if (signal.aborted) return result;
  const parsing = language.parser.startParse(text);
  let tree;
  let start = performance.now();
  // Yield during large parses, just as CodeMirror does. This stays local to
  // the invoking editor and uses no project compiler, plugin or config.
  while (!(tree = parsing.advance())) {
    if (performance.now() - start > 9) {
      await new Promise((resolve) => setTimeout(resolve, 0));
      if (signal.aborted) return result;
      start = performance.now();
    }
  }
  const doc = Text.of(text.split("\n"));
  const imports: string[] = [];
  tree.iterate({
    enter(ref) {
      if (
        module &&
        family === "ecmascript" &&
        ref.name === "ExportDeclaration" &&
        ref.node.parent?.name === "Script"
      )
        result.exports.push(...moduleExports(ref.node, text));
      if (ref.name === "ImportDeclaration" || ref.name === "ImportStatement") {
        imports.push(text.slice(ref.from, ref.to));
      }
      if (!identifiers.test(ref.name) || ref.to <= ref.from || ref.to - ref.from > 256) return;
      const name = text.slice(ref.from, ref.to);
      const score =
        partial && query
          ? scoreWorkspaceSymbolMatch(name, query)
          : !query || query === name
            ? 1
            : 0;
      if (!score) return;
      if (cursor !== undefined && cursor >= ref.from && cursor <= ref.to) result.identifier = true;
      if (result.sites.length >= 500) return;
      const kind = declaration(ref.node, family);
      if (!kind && !references) return;
      const scope = kind && !references ? scopeOf(ref.node, kind) : undefined;
      if (module && scope) return;
      if (!references && kind === "parameter" && cursor === undefined) return;
      if (
        scope &&
        !partial &&
        query &&
        (cursor === undefined || cursor < scope[0] || cursor > scope[1])
      )
        return;
      const line = doc.lineAt(ref.from);
      const offset = ref.from - line.from;
      const excerpt = line.text.slice(Math.max(0, offset - 50), offset + 105).trim();
      result.sites.push({
        name,
        relative,
        line: line.number,
        column: offset + 1,
        kind: kind ?? "reference",
        excerpt,
        score: scope && !partial && query ? score + text.length + 1 - (scope[1] - scope[0]) : score,
      });
    },
  });
  result.imports = imports.join("\n");
  return result;
}
