import { existsSync, readFileSync, statSync } from "node:fs";
import { dirname, posix } from "node:path";
import ts from "typescript";

import { sourcePath } from "./repository_policy.ts";

const everything = "*";
const loaded = "#loaded";

interface Forward {
  spec: string;
  from: string;
}

interface ModuleShape {
  imports: { spec: string; names: string[]; within?: string[] }[];
  forwards: Map<string, Forward[]>;
  stars: string[];
  local: Set<string>;
  body: boolean;
  calls: { command: string; line: number }[];
  packages: string[];
}

export interface MobileGraph {
  files: string[];
  shapes: Map<string, ModuleShape>;
  chain(file: string): string[];
}

const extensions = ["", ".ts", ".tsx", "/index.ts", "/index.tsx"];

export function resolveSource(from: string, spec: string): string | null {
  let base: string;
  if (spec.startsWith("@/")) base = `src/${spec.slice(2)}`;
  else if (spec.startsWith("./") || spec.startsWith("../"))
    base = posix.normalize(posix.join(dirname(from), spec));
  else return null;
  for (const extension of extensions) {
    const candidate = `${base}${extension}`;
    if (!/\.tsx?$/.test(candidate)) continue;
    const full = sourcePath(candidate);
    if (existsSync(full) && statSync(full).isFile()) return candidate;
  }
  return null;
}

function hasModifier(node: ts.Node, kind: ts.SyntaxKind): boolean {
  return (
    ts.canHaveModifiers(node) &&
    (ts.getModifiers(node) ?? []).some((modifier) => modifier.kind === kind)
  );
}

function literal(node: ts.Node | undefined): string | null {
  return node && (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node))
    ? node.text
    : null;
}

function invokedCommand(node: ts.CallExpression): string | null {
  const callee = node.expression;
  const name = ts.isIdentifier(callee)
    ? callee.text
    : ts.isPropertyAccessExpression(callee)
      ? callee.name.text
      : "";
  return /^(invoke|tauriInvoke)$/.test(name) ? literal(node.arguments[0]) : null;
}

function exportedNames(statement: ts.Statement): string[] | undefined {
  if (!hasModifier(statement, ts.SyntaxKind.ExportKeyword)) return undefined;
  if (hasModifier(statement, ts.SyntaxKind.DefaultKeyword)) return ["default"];
  if (ts.isVariableStatement(statement)) {
    const names = statement.declarationList.declarations.flatMap((declaration) =>
      ts.isIdentifier(declaration.name) ? [declaration.name.text] : [],
    );
    return names.length === statement.declarationList.declarations.length ? names : undefined;
  }
  if (ts.isFunctionDeclaration(statement) && statement.name) return [statement.name.text];
  return undefined;
}

function shapeOf(file: string): ModuleShape {
  const text = readFileSync(sourcePath(file), "utf8");
  const source = ts.createSourceFile(
    file,
    text,
    ts.ScriptTarget.Latest,
    true,
    file.endsWith(".tsx") ? ts.ScriptKind.TSX : ts.ScriptKind.TS,
  );
  const shape: ModuleShape = {
    imports: [],
    forwards: new Map(),
    stars: [],
    local: new Set(),
    body: false,
    calls: [],
    packages: [],
  };
  const imported = new Map<string, Forward>();
  const forward = (as: string, target: Forward) =>
    shape.forwards.set(as, [...(shape.forwards.get(as) ?? []), target]);
  const listed: ts.ExportSpecifier[] = [];

  for (const statement of source.statements) {
    if (ts.isImportDeclaration(statement)) {
      const spec = literal(statement.moduleSpecifier);
      const clause = statement.importClause;
      if (!spec || clause?.isTypeOnly) continue;
      const names: string[] = [];
      if (clause?.name) names.push("default");
      const bindings = clause?.namedBindings;
      if (bindings && ts.isNamespaceImport(bindings)) names.push(everything);
      if (bindings && ts.isNamedImports(bindings))
        for (const element of bindings.elements) {
          if (element.isTypeOnly) continue;
          const from = (element.propertyName ?? element.name).text;
          names.push(from);
          imported.set(element.name.text, { spec, from });
        }
      if (clause?.name) imported.set(clause.name.text, { spec, from: "default" });
      if (!clause || names.length > 0) shape.imports.push({ spec, names });
      if (!spec.startsWith(".") && !spec.startsWith("@/")) shape.packages.push(spec);
      continue;
    }
    if (ts.isExportDeclaration(statement)) {
      if (statement.isTypeOnly) continue;
      const spec = literal(statement.moduleSpecifier);
      const clause = statement.exportClause;
      if (spec && !spec.startsWith(".") && !spec.startsWith("@/")) shape.packages.push(spec);
      if (spec && !clause) shape.stars.push(spec);
      else if (spec && clause && ts.isNamespaceExport(clause))
        forward(clause.name.text, { spec, from: everything });
      else if (clause && ts.isNamedExports(clause))
        for (const element of clause.elements) {
          if (element.isTypeOnly) continue;
          if (spec)
            forward(element.name.text, { spec, from: (element.propertyName ?? element.name).text });
          else listed.push(element);
        }
      continue;
    }
    if (ts.isInterfaceDeclaration(statement) || ts.isTypeAliasDeclaration(statement)) continue;
    if (hasModifier(statement, ts.SyntaxKind.DeclareKeyword)) continue;
    if (ts.isModuleDeclaration(statement)) continue;
    shape.body = true;
    if (hasModifier(statement, ts.SyntaxKind.ExportKeyword)) {
      if (hasModifier(statement, ts.SyntaxKind.DefaultKeyword)) shape.local.add("default");
      if (ts.isVariableStatement(statement))
        for (const declaration of statement.declarationList.declarations) {
          if (ts.isIdentifier(declaration.name)) shape.local.add(declaration.name.text);
        }
      else if (
        (ts.isFunctionDeclaration(statement) ||
          ts.isClassDeclaration(statement) ||
          ts.isEnumDeclaration(statement)) &&
        statement.name
      )
        shape.local.add(statement.name.text);
    }
    if (ts.isExportAssignment(statement)) shape.local.add("default");
  }

  for (const element of listed) {
    const local = (element.propertyName ?? element.name).text;
    const target = imported.get(local);
    if (target && !shape.body) forward(element.name.text, target);
    else shape.local.add(element.name.text);
  }

  let within: string[] | undefined;
  const visit = (node: ts.Node) => {
    if (ts.isCallExpression(node)) {
      if (node.expression.kind === ts.SyntaxKind.ImportKeyword) {
        const spec = literal(node.arguments[0]);
        if (spec) shape.imports.push({ spec, names: [everything], within });
      }
      const command = invokedCommand(node);
      if (command)
        shape.calls.push({
          command,
          line: source.getLineAndCharacterOfPosition(node.getStart(source)).line + 1,
        });
    }
    ts.forEachChild(node, visit);
  };
  for (const statement of source.statements) {
    within = exportedNames(statement);
    visit(statement);
  }
  return shape;
}

export function mobileGraph(entry: string): MobileGraph {
  const shapes = new Map<string, ModuleShape>();
  const shape = (file: string) => {
    let known = shapes.get(file);
    if (!known) {
      known = shapeOf(file);
      shapes.set(file, known);
    }
    return known;
  };
  const exported = new Map<string, Set<string>>();
  const exportsOf = (file: string, seen = new Set<string>()): Set<string> => {
    const known = exported.get(file);
    if (known) return known;
    if (seen.has(file)) return new Set();
    seen.add(file);
    const module = shape(file);
    const names = new Set([...module.local, ...module.forwards.keys()]);
    for (const star of module.stars) {
      const target = resolveSource(file, star);
      if (target)
        for (const name of exportsOf(target, seen)) if (name !== "default") names.add(name);
    }
    exported.set(file, names);
    return names;
  };

  type Key = string;
  const keyOf = (file: string, name: string): Key => `${file}\u0000${name}`;
  const parents = new Map<Key, Key | null>();
  const firstKey = new Map<string, Key>();
  const evaluated = new Set<string>();
  const queue: [string, string][] = [];
  const request = (file: string, name: string, parent: Key | null) => {
    const key = keyOf(file, name);
    if (parents.has(key)) return;
    parents.set(key, parent);
    if (!firstKey.has(file)) firstKey.set(file, key);
    queue.push([file, name]);
  };
  const follow = (file: string, parent: Key, imports: ModuleShape["imports"]) => {
    for (const { spec, names } of imports) {
      const target = resolveSource(file, spec);
      if (!target) continue;
      request(target, loaded, parent);
      for (const name of names) request(target, name, parent);
    }
  };
  const evaluate = (file: string, parent: Key) => {
    if (evaluated.has(file)) return;
    evaluated.add(file);
    firstKey.set(file, parent);
    follow(
      file,
      parent,
      shape(file).imports.filter((entry) => !entry.within),
    );
  };

  request(entry, loaded, null);
  while (queue.length > 0) {
    const [file, name] = queue.shift()!;
    const here = keyOf(file, name);
    const module = shape(file);
    if (module.body) evaluate(file, here);
    else
      for (const { spec, names } of module.imports)
        if (names.length === 0) {
          const target = resolveSource(file, spec);
          if (target) request(target, loaded, here);
        }
    if (name === loaded) continue;
    const all = name === everything;
    follow(
      file,
      here,
      module.imports.filter((entry) => entry.within && (all || entry.within.includes(name))),
    );
    for (const [as, targets] of module.forwards)
      if (all || as === name)
        for (const target of targets) {
          const resolved = resolveSource(file, target.spec);
          if (resolved) request(resolved, target.from, here);
        }
    if (all || (!module.local.has(name) && !module.forwards.has(name)))
      for (const star of module.stars) {
        const target = resolveSource(file, star);
        if (target && (all || exportsOf(target).has(name))) request(target, name, here);
      }
  }

  return {
    files: [...evaluated].sort(),
    shapes,
    chain(file) {
      const steps: string[] = [];
      for (let key = firstKey.get(file) ?? null; key; key = parents.get(key) ?? null) {
        const [at, name] = key.split("\u0000");
        steps.unshift(name === loaded ? at : `${at} (${name})`);
      }
      return steps;
    },
  };
}
