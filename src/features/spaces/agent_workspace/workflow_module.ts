// T3.workflow, T3.agent, T3.ask and Option patterns from T3 Code 3230a8a3.
// Parallel syntax follows Workflows.test.ts and WorkflowAgentThreads.ts.
// Copyright (c) 2026 T3 Tools Inc. MIT, see NOTICE.
import { parse } from "@babel/parser";
import type { Node, CallExpression } from "@babel/types";
import type { WorkflowTemplate } from "./hub_automation";
import type { WorkflowInput } from "@misty/ui";
import { queueShape, type TextPart } from "./workflow_join";

import {
  NeedsRuntime,
  type Part,
  stepTimeout,
  requireShape,
  pathOf,
  literal,
  fields,
  call,
  yielded,
  checkGate,
  workflowBranches,
  bytes,
} from "./workflow_syntax";

export const MAX_WORKFLOW_BYTES = 512 * 1024;

export type ModuleReview = {
  issue?: { message: string; line?: number };
  unsupported?: { message: string; line?: number };
  template?: WorkflowTemplate;
  payload?: {
    id: string;
    stepCount: number;
    fields: WorkflowInput[];
    resolve: (values: ReadonlyMap<string, string>) => {
      template?: WorkflowTemplate;
      error?: string;
    };
  };
  version?: number;
};

export function moduleName(input: string) {
  const trimmed = input.trim();
  if (!trimmed) return null;
  const name = /\.(ts|mts|js|mjs)$/.test(trimmed) ? trimmed : trimmed + ".ts";
  return /^[A-Za-z0-9_][\w.-]*\.(ts|mts|js|mjs)$/.test(name) &&
    name.length <= 128 &&
    !/^(?:CON|AUX|NUL|PRN|COM\d|LPT\d)\./i.test(name)
    ? name
    : null;
}

// A workflow made in the step form is itself a portable T3 definition. Project
// selection is a run input. Never write a device, checkout or channel into it.
export function workflowSource(template: WorkflowTemplate, id = template.workflow_id, version = 1) {
  const quote = (text: string) => JSON.stringify(text);
  const used = new Set(template.steps.map((s) => s.name));
  const lines = [
    "export default T3.workflow(",
    "  " + quote(id) + ",",
    "  { version: " + version + ", payload: Schema.Struct({ project: Schema.String }) },",
    "  Effect.fn(function* (payload) {",
    "    yield* T3.title(" + quote(template.workflow_name) + ");",
  ];
  const parallel = !!template.steps[0]?.branch;
  if (parallel) lines.push("    yield* Effect.all([");
  for (const [i, step] of template.steps.entries()) {
    const first = !i || template.steps[i - 1]?.branch !== step.branch;
    if (parallel && first) lines.push("      Effect.gen(function* () {");
    else lines.push("");
    const before = lines.length;
    if (step.needs_review) {
      let key = "review" + (i + 1);
      while (used.has(key)) key += "_";
      used.add(key);
      lines.push(
        "    const " + key + " = yield* T3.ask(" + quote(key) + ", {",
        "      title: " + quote(step.name) + ",",
        '      choices: ["Approve", "Stop"],',
        "    });",
        "    if (Option.isNone(" + key + ") || " + key + '.value.choice !== "Approve") {',
        '      return yield* T3.stop("Review declined");',
        "    }",
      );
    }
    lines.push(
      "    " + (first ? "const first = " : "") + "yield* T3.agent(" + quote(step.name) + ", {",
      first ? "      project: payload.project," : "      thread: first.thread,",
      "      brief: " + quote(step.message) + ",",
      ...(step.timeout_ms ? ["      timeout: " + step.timeout_ms + ","] : []),
      "    });",
    );
    if (parallel) {
      for (let j = before; j < lines.length; j++) lines[j] = "    " + lines[j];
      if (template.steps[i + 1]?.branch !== step.branch) lines.push("      }),");
    }
  }
  if (parallel) lines.push("    ], { concurrency: " + template.steps.at(-1)!.branch + " });");
  return [...lines, "  }),", ");", ""].join("\n");
}

// The project is the selected private channel's working context. It cannot
// be reinterpreted as a local path or interpolated into another input.
function inputFields(node: Part): WorkflowInput[] {
  requireShape(node?.type === "ObjectExpression" && node.properties.length <= 17, node);
  const seen = new Set<string>();
  const result: WorkflowInput[] = [];
  for (const prop of node.properties) {
    requireShape(prop.type === "ObjectProperty" && !prop.computed, prop);
    const name = prop.key.type === "StringLiteral" ? prop.key.value : pathOf(prop.key);
    requireShape(
      /^[a-zA-Z_][a-zA-Z0-9_]{0,63}$/.test(name) &&
        !seen.has(name) &&
        !["__proto__", "prototype", "constructor"].includes(name),
      prop,
    );
    seen.add(name);
    const type = pathOf(prop.value);
    if (name === "project") {
      requireShape(type === "Schema.String", prop);
    } else if (type === "Schema.String" || type === "Schema.Number") {
      result.push({ name, kind: type === "Schema.String" ? "string" : "number" });
    } else if (type === "Schema.Boolean") {
      result.push({ name, kind: "choice", choices: ["true", "false"] });
    } else {
      const variants = call(prop.value, "Schema.Literals", 1).arguments[0];
      requireShape(
        variants?.type === "ArrayExpression" &&
          variants.elements.length > 0 &&
          variants.elements.length <= 40,
        variants,
      );
      const choices = variants.elements.map((item) => literal(item, 128));
      requireShape(new Set(choices).size === choices.length, variants);
      result.push({ name, kind: "choice", choices });
    }
  }
  requireShape(
    seen.has("project"),
    node,
    "Use a project input to run in the selected agent channel.",
  );
  return result;
}

function payloadText(
  node: Part,
  max: number,
  parameter: string,
  fields: WorkflowInput[],
): TextPart[] {
  const input = (expr: Part, direct = false) => {
    requireShape(
      expr?.type === "MemberExpression" &&
        !expr.computed &&
        expr.object.type === "Identifier" &&
        expr.object.name === parameter &&
        expr.property.type === "Identifier",
      expr,
    );
    const name = expr.property.name;
    const field = fields.find((item) => item.name === name);
    requireShape(
      field && (!direct || field.kind === "string"),
      expr,
      "Use a declared input in workflow text.",
    );
    return { field: name };
  };
  if (node?.type === "MemberExpression") return [input(node, true)];
  if (node?.type !== "TemplateLiteral" || !node.expressions.length) return [literal(node, max)];
  requireShape(node.expressions.length <= 128, node);
  const result: TextPart[] = [];
  for (const [i, segment] of node.quasis.entries()) {
    const text = segment.value.cooked;
    requireShape(text !== null && text !== undefined && !text.includes("\0"), segment);
    result.push(text);
    if (i < node.expressions.length) result.push(input(node.expressions[i]));
  }
  return result;
}

function resolveInputs(
  fields: WorkflowInput[],
  values: ReadonlyMap<string, string>,
  template: WorkflowTemplate,
  title: TextPart[],
  messages: TextPart[][],
  output?: TextPart[][],
) {
  const formatted = new Map<string, string>();
  for (const field of fields) {
    const value = values.get(field.name);
    if (!value?.trim()) return { error: "Enter a value for " + field.name + "." };
    if (value.includes("\0") || bytes(value) > 32000)
      return { error: "Use up to 32,000 bytes for " + field.name + "." };
    if (field.kind === "number") {
      if (
        !/^-?(?:0|[1-9]\d*)(?:\.\d+)?(?:[Ee][+-]?\d+)?$/.test(value) ||
        !Number.isFinite(Number(value))
      )
        return { error: "Enter a finite number for " + field.name + "." };
      formatted.set(field.name, String(Number(value)));
    } else if (field.kind === "choice" && !field.choices.includes(value)) {
      return { error: "Choose an option for " + field.name + "." };
    } else formatted.set(field.name, value);
  }
  const expand = (parts: TextPart[], max: number) => {
    let left = max;
    let text = "";
    for (const part of parts) {
      const value = typeof part === "string" ? part : formatted.get(part.field);
      if (value === undefined || (left -= bytes(value)) < 0) return "";
      text += value;
    }
    return text.trim() ? text : "";
  };
  const workflow_name = expand(title, 200);
  if (!workflow_name) return { error: "Use a title of 1 to 200 bytes after applying inputs." };
  const steps = template.steps.map((step, i) => ({
    ...step,
    message: expand(messages[i]!, 32000),
  }));
  if (steps.some((s) => !s.message))
    return { error: "Use 1 to 32,000 bytes per step after applying inputs." };
  if (output) {
    let left = 4096;
    const join: string[] = [];
    for (const parts of output) {
      let segment = "";
      for (const part of parts) {
        const value = typeof part === "string" ? part : formatted.get(part.field);
        if (value === undefined || (left -= bytes(value)) < 0)
          return { error: "Use up to 4 KiB of text between results after applying inputs." };
        segment += value;
      }
      join.push(segment);
    }
    steps.at(-1)!.output_join = join;
  }
  return { template: { ...template, workflow_name, steps } };
}

// Recognize only calls whose *entire* behavior is represented by Misty's
// queue. A trigger, branch, import, or different approval must never disappear
// just because the file contains an agent call. Never evaluate module text.
function readQueue(body: Node[]): ModuleReview {
  const aliases = new Set<string>();
  let index = 0;
  const preamble = body[0];
  if (
    preamble?.type === "VariableDeclaration" &&
    preamble.kind === "const" &&
    preamble.declarations.length === 1
  ) {
    const decl = preamble.declarations[0]!;
    requireShape(decl.id.type === "ObjectPattern" && pathOf(decl.init) === "T3", decl);
    for (const entry of decl.id.properties) {
      requireShape(
        entry.type === "ObjectProperty" &&
          entry.shorthand &&
          !entry.computed &&
          entry.key.type === "Identifier" &&
          entry.value.type === "Identifier",
        entry,
      );
      requireShape(["agent", "ask", "stop", "workflow", "title"].includes(entry.key.name), entry);
      aliases.add(entry.key.name);
    }
    index++;
  }
  const api = (name: string) => (aliases.has(name) ? name : "T3." + name);
  const main = body[index];
  requireShape(
    body.length === index + 1 && main,
    body[index + 1] ?? main,
    "Use one workflow per file for the local queue.",
  );
  const root =
    main.type === "ExportDefaultDeclaration"
      ? main.declaration
      : main.type === "ExpressionStatement"
        ? main.expression
        : main;
  const [name, config, fn] = call(root, api("workflow"), 3).arguments;
  const id = literal(name, 112);
  requireShape(/^[A-Za-z0-9_][A-Za-z0-9._-]*$/.test(id), name);
  const mapped = config?.type === "ObjectExpression" && config.properties.length === 3;
  const options = fields(
    config,
    mapped ? ["version", "payload", "returns"] : ["version", "payload"],
  );
  const version = options("version");
  requireShape(
    version?.type === "NumericLiteral" && Number.isSafeInteger(version.value) && version.value > 0,
    version,
  );
  const payload = call(options("payload"), "Schema.Struct", 1);
  const inputs = inputFields(payload.arguments[0]);
  const template: WorkflowTemplate = { workflow_id: id, workflow_name: id, steps: [] };
  const { parameter, statements, parallel, output, projection } = queueShape(
    fn,
    api("agent"),
    options("returns"),
    new Set(inputs.map(({ name }) => name)),
    aliases,
  );
  requireShape(
    !aliases.has(parameter) && !["T3", "Effect", "Option", "Schema"].includes(parameter),
    fn,
  );
  let title: TextPart[] = [id];
  const messages: TextPart[][] = [];
  const initial = statements[0];
  let offset = 0;
  if (initial?.type === "ExpressionStatement") {
    const action = yielded(initial.expression);
    if (pathOf(action.callee) === api("title")) {
      title = payloadText(call(action, api("title"), 1).arguments[0], 200, parameter, inputs);
      offset = 1;
    }
  }
  if (parallel)
    requireShape(
      statements.length === offset,
      initial,
      "Only a title can precede the parallel steps.",
    );
  const names = new Set<string>();
  const branches = parallel ?? workflowBranches(statements.slice(offset), api("agent"));
  for (const [index, steps] of branches.entries()) {
    const startIndex = template.steps.length;
    let first: string | undefined;
    let review: string | undefined;
    const locals = new Set([parameter]);
    for (let i = 0; i < steps.length; i++) {
      const statement = steps[i]!;
      let assign: string | undefined;
      let action: CallExpression;
      if (statement.type === "CallExpression") {
        action = statement;
      } else if (statement.type === "VariableDeclaration") {
        const decl = statement.declarations[0];
        requireShape(
          statement.kind === "const" &&
            statement.declarations.length === 1 &&
            decl?.id.type === "Identifier",
          statement,
        );
        assign = decl.id.name;
        requireShape(
          !locals.has(assign) &&
            !aliases.has(assign) &&
            !["Option", "T3", "Effect", "Schema"].includes(assign),
          decl,
        );
        locals.add(assign);
        action = yielded(decl.init);
      } else {
        requireShape(statement.type === "ExpressionStatement", statement);
        action = yielded(statement.expression);
      }
      const key = literal(action.arguments[0], 256);
      requireShape(!names.has(key), action, "Use a unique name for each step and approval.");
      names.add(key);
      if (pathOf(action.callee) === api("ask")) {
        requireShape(assign && !review, action);
        const args = fields(call(action, api("ask"), 2).arguments[1], ["title", "choices"]);
        review = literal(args("title"), 256);
        const choices = args("choices");
        requireShape(
          choices?.type === "ArrayExpression" &&
            choices.elements.length === 2 &&
            literal(choices.elements[0], 64) === "Approve" &&
            literal(choices.elements[1], 64) === "Stop",
          choices,
        );
        checkGate(steps[++i], assign, api("stop"));
        continue;
      }
      const start = template.steps.length === startIndex;
      const target = start ? "project" : "thread";
      const options = call(action, api("agent"), 2).arguments[1];
      const keys = [target, "brief"];
      if (options?.type === "ObjectExpression" && options.properties.length === 3)
        keys.push("timeout");
      const args = fields(options, keys);
      const timeout = stepTimeout(args("timeout"));
      requireShape(
        !timeout || i === steps.length - 1,
        action,
        "Use a time limit on the final step of each thread.",
      );
      if (start) first = assign;
      else requireShape(first, action);
      requireShape(
        pathOf(args(target)) === (start ? parameter + ".project" : first + ".thread"),
        action,
        "Choose the project at run time and continue in the first thread.",
      );
      requireShape(
        !review || review === key,
        action,
        "Match the approval title to the step being approved.",
      );
      messages.push(payloadText(args("brief"), 32000, parameter, inputs));
      template.steps.push({
        name: key,
        message: "",
        needs_review: !!review,
        ...(timeout ? { timeout_ms: timeout } : {}),
        ...(branches.length > 1 ? { branch: index + 1 } : {}),
      });
      review = undefined;
    }
    requireShape(
      !review && template.steps.length > startIndex,
      steps.at(-1),
      "Each branch needs an agent step after its approval.",
    );
  }
  requireShape(
    template.steps.length >= 1 && template.steps.length <= 12,
    fn,
    "Use 1 to 12 agent steps and follow each approval with a step.",
  );
  if (projection) template.steps.at(-1)!.output_fields = projection;
  const resolve = (values: ReadonlyMap<string, string>) =>
    resolveInputs(inputs, values, template, title, messages, output);
  if (inputs.length) {
    return {
      version: version.value,
      payload: { id, stepCount: template.steps.length, fields: inputs, resolve },
    };
  }
  const result = resolve(new Map());
  requireShape(result.template, fn, result.error);
  return { template: result.template, version: version.value };
}

export function analyzeModule(name: string, source: string): ModuleReview {
  if (!source.trim() || source.includes("\0") || bytes(source) > MAX_WORKFLOW_BYTES)
    return { issue: { message: "Enter a workflow module of at most 512 KiB." } };
  try {
    const file = parse(source, {
      sourceType: "module",
      plugins: /\.m?ts$/.test(name) ? ["typescript"] : [],
    });
    return readQueue(file.program.body);
  } catch (error) {
    if (error instanceof NeedsRuntime)
      return { unsupported: { message: error.message, line: error.line } };
    const syntax = error as { message?: string; loc?: { line?: number } };
    return {
      issue: {
        message: syntax.message?.slice(0, 240) || "Check the module syntax.",
        line: syntax.loc?.line,
      },
    };
  }
}
