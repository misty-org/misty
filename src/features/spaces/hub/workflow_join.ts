// T3 Code Workflows.test.ts (review, pair and fix), 3230a8a3.
// Copyright (c) 2026 T3 Tools Inc. MIT, see NOTICE.
import type { Node } from "@babel/types";
import type { WorkflowResultField } from "./workflow_result";
import {
  bytes,
  call,
  parallelBranches,
  pathOf,
  requireShape,
  typedProjection,
  yielded,
  type Part,
} from "./workflow_syntax";

export type TextPart = string | { field: string };
interface QueueShape {
  parameter: string;
  statements: Node[];
  parallel?: Node[][];
  output?: TextPart[][];
  projection?: WorkflowResultField[];
}

// Only literal text and declared inputs can separate replies. A field value
// remains text even if it contains a template expression or an agent name.
function joinParts(body: Node, bindings: string[], parameter: string, inputs: Set<string>) {
  const input = (expr: Part) => {
    requireShape(
      expr?.type === "MemberExpression" &&
        !expr.computed &&
        expr.object.type === "Identifier" &&
        expr.object.name === parameter &&
        expr.property.type === "Identifier" &&
        inputs.has(expr.property.name),
      expr,
      "Use a declared input or the next agent result in the join.",
    );
    return { field: expr.property.name };
  };
  const value = (expr: Part, i: number) =>
    i < bindings.length && pathOf(expr) === bindings[i] + ".value";
  const parts: TextPart[][] = [[]];
  if (body.type === "TemplateLiteral") {
    requireShape(body.expressions.length <= 128, body);
    for (const [i, segment] of body.quasis.entries()) {
      const text = segment.value.cooked;
      requireShape(typeof text === "string" && !text.includes("\0"), segment);
      parts.at(-1)!.push(text);
      const expr = body.expressions[i];
      if (!expr) continue;
      if (value(expr, parts.length - 1)) parts.push([]);
      else parts.at(-1)!.push(input(expr));
    }
  } else {
    // Recognize [a.value, b.value].join(separator) by its exact AST only.
    // No array methods or getters from the module are called.
    requireShape(
      body.type === "CallExpression" &&
        !body.typeParameters &&
        !body.typeArguments &&
        body.callee.type === "MemberExpression" &&
        !body.callee.computed &&
        body.callee.property.type === "Identifier" &&
        body.callee.property.name === "join" &&
        body.callee.object.type === "ArrayExpression" &&
        body.arguments.length === 1,
      body,
    );
    const list = body.callee.object.elements;
    requireShape(list.length === bindings.length && list.every(value), body);
    const separator = body.arguments[0];
    const part = separator?.type === "StringLiteral" ? separator.value : input(separator);
    requireShape(typeof part !== "string" || !part.includes("\0"), separator);
    for (let i = 1; i < bindings.length; i++) parts.push([part]);
    parts.push([]);
  }
  requireShape(
    parts.length === bindings.length + 1,
    body,
    "Use each agent result once in branch order.",
  );
  const fixed = parts
    .flat()
    .filter((part) => typeof part === "string")
    .join("");
  requireShape(bytes(fixed) <= 4096, body, "Use at most 4 KiB of text between results.");
  return parts;
}

export function queueShape(
  fn: Part,
  agent: string,
  returns: Part,
  inputs: Set<string>,
  aliases: Set<string>,
): QueueShape {
  let parameter: string;
  let statements: Node[] = [];
  let all: Part;
  let binding: Part;
  let result: Part;
  if (fn?.type === "ArrowFunctionExpression") {
    requireShape(!fn.async && fn.params.length === 1 && fn.params[0]?.type === "Identifier", fn);
    parameter = fn.params[0].name;
    if (fn.body.type === "CallExpression" && pathOf(fn.body.callee) === "Effect.gen") {
      const gen = call(fn.body, "Effect.gen", 1).arguments[0];
      requireShape(
        gen?.type === "FunctionExpression" &&
          gen.generator &&
          !gen.async &&
          !gen.id &&
          !gen.params.length &&
          !gen.body.directives.length,
        gen,
      );
      statements = gen.body.body;
    } else {
      const [subject, map] = call(fn.body, "Effect.map", 2).arguments;
      requireShape(
        map?.type === "ArrowFunctionExpression" && !map.async && map.params.length === 1,
        map,
      );
      all = subject;
      binding = map.params[0];
      result = map.body;
    }
  } else {
    const gen = call(fn, "Effect.fn", 1).arguments[0];
    requireShape(
      gen?.type === "FunctionExpression" &&
        gen.generator &&
        !gen.async &&
        !gen.id &&
        gen.params.length === 1 &&
        gen.params[0]?.type === "Identifier" &&
        (!returns || !gen.body.directives.length),
      gen,
    );
    parameter = gen.params[0].name;
    statements = gen.body.body;
  }
  if (!returns) {
    requireShape(!all, fn);
    return { parameter, statements };
  }
  const mapped = !!all;
  if (!all) {
    // Exactly one terminal fan-out and one return, optionally preceded by
    // T3.title. Never skip a later effect, wait or review after a join.
    const last = statements.at(-1);
    const group = statements.at(-2);
    requireShape(
      statements.length <= 3 &&
        last?.type === "ReturnStatement" &&
        group?.type === "VariableDeclaration" &&
        group.kind === "const" &&
        group.declarations.length === 1,
      group ?? last,
    );
    const declaration = group.declarations[0]!;
    all = yielded(declaration.init);
    binding = declaration.id;
    result = last.argument;
    statements = statements.slice(0, -2);
  }
  const parallel = parallelBranches(all, agent, true);
  requireShape(
    binding?.type === "ArrayPattern" && binding.elements.length === parallel.length && result,
    binding,
  );
  const bindings = binding.elements.map((item) => {
    requireShape(
      item?.type === "Identifier" &&
        (mapped ||
          (item.name !== parameter &&
            !["T3", "Effect", "Option", "Schema"].includes(item.name) &&
            !aliases.has(item.name))),
      item,
    );
    return item.name;
  });
  requireShape(new Set(bindings).size === bindings.length, binding);
  // Preserve existing map callback names. A callback parameter shadows the
  // payload, so it cannot double as a source of dynamic separator text.
  const visibleInputs = bindings.includes(parameter) ? new Set<string>() : inputs;
  return {
    parameter,
    statements,
    parallel,
    ...(pathOf(returns) === "Schema.String"
      ? { output: joinParts(result, bindings, parameter, visibleInputs) }
      : { projection: typedProjection(returns, result, bindings) }),
  };
}
