// T3 Code 3230a8a3, Workflows.test.ts ("pair"). See NOTICE.
// Parse the approved syntax without evaluating code from workflow files.
import type { Node, CallExpression } from "@babel/types";
import { resultName, validResultFields, type WorkflowResultField } from "./workflow_result";
export const bytes = (text: string) => new TextEncoder().encode(text).length;
export type Part = Node | undefined | null;
export class NeedsRuntime extends Error {
  line?: number;
  constructor(node: Part, reason: string) {
    super(reason);
    this.line = node?.loc?.start.line;
  }
}

export function requireShape(
  value: unknown,
  node: Part,
  message = "This expression needs the full workflow runtime.",
): asserts value {
  if (!value) throw new NeedsRuntime(node, message);
}

export function pathOf(node: Part): string {
  if (node?.type === "Identifier") return node.name;
  if (node?.type === "MemberExpression" && !node.computed && node.property.type === "Identifier")
    return pathOf(node.object) + "." + node.property.name;
  return "";
}

export function literal(node: Part, max: number): string {
  const text =
    node?.type === "StringLiteral"
      ? node.value
      : node?.type === "TemplateLiteral" && !node.expressions.length
        ? node.quasis[0]?.value.cooked
        : null;
  requireShape(
    text && text.trim() && !text.includes("\0") && bytes(text) <= max,
    node,
    "Use a nonempty literal within the step size limit.",
  );
  return text;
}

// T3.agent accepts a Duration. Limit the desktop parser to static values so a
// workflow can be reviewed and reloaded without evaluating the source file.
export function stepTimeout(node: Part) {
  if (!node) return;
  let ms: number | undefined;
  if (node.type === "NumericLiteral") ms = node.value;
  if (node.type === "StringLiteral") {
    const match = /^(\d{1,8}) (millis|seconds?|minutes?|hours?)$/.exec(node.value);
    if (match) {
      const unit = match[2]!;
      ms =
        Number(match[1]) *
        (unit === "millis"
          ? 1
          : unit.startsWith("second")
            ? 1000
            : unit.startsWith("minute")
              ? 60000
              : 3600000);
    }
  }
  requireShape(
    ms !== undefined && Number.isInteger(ms) && ms >= 1000 && ms <= 86_400_000,
    node,
    'Use a fixed timeout from 1 second to 24 hours, such as "1 minute".',
  );
  return ms;
}

export function fields(node: Part, keys: string[]) {
  requireShape(node?.type === "ObjectExpression" && node.properties.length === keys.length, node);
  const result = new Map<string, Node>();
  for (const item of node.properties) {
    requireShape(item.type === "ObjectProperty" && !item.computed, item);
    const key = item.key.type === "StringLiteral" ? item.key.value : pathOf(item.key);
    requireShape(keys.includes(key) && !result.has(key), item);
    result.set(key, item.value);
  }
  return (key: string) => result.get(key);
}

export function call(node: Part, target: string, arity: number): CallExpression {
  requireShape(
    node?.type === "CallExpression" &&
      pathOf(node.callee) === target &&
      node.arguments.length === arity &&
      !node.typeParameters &&
      !node.typeArguments,
    node,
  );
  return node;
}

export function yielded(node: Part) {
  requireShape(
    node?.type === "YieldExpression" && node.delegate && node.argument?.type === "CallExpression",
    node,
  );
  return node.argument;
}

export function checkGate(node: Part, key: string, stop: string) {
  requireShape(
    node?.type === "IfStatement" && !node.alternate,
    node,
    "Follow each review with its approval check.",
  );
  const test = node.test;
  requireShape(test.type === "LogicalExpression" && test.operator === "||", test);
  requireShape(pathOf(call(test.left, "Option.isNone", 1).arguments[0]) === key, test.left);
  const right = test.right;
  requireShape(
    right.type === "BinaryExpression" &&
      right.operator === "!==" &&
      pathOf(right.left) === key + ".value.choice" &&
      literal(right.right, 64) === "Approve",
    right,
  );
  const no = node.consequent;
  const statement = no.type === "BlockStatement" && no.body.length === 1 ? no.body[0] : no;
  requireShape(statement?.type === "ReturnStatement", no);
  const reason = call(yielded(statement.argument), stop, 1).arguments[0];
  literal(reason, 256);
}

// Accept one top-level fan-out. A later action could depend on a join or
// use returned data, neither of which the local prompt queue can promise.
export function workflowBranches(body: Node[], agent: string): Node[][] {
  const statement = body[0];
  if (statement?.type !== "ExpressionStatement") return [body];
  const action = yielded(statement.expression);
  if (pathOf(action.callee) !== "Effect.all") return [body];
  requireShape(body.length === 1, body[1], "Finish the workflow with its parallel branches.");
  return parallelBranches(action, agent, false);
}

export function parallelBranches(action: Part, agent: string, mapped: boolean) {
  const [list, config] = call(action, "Effect.all", 2).arguments;
  requireShape(
    list?.type === "ArrayExpression" && list.elements.length >= 2 && list.elements.length <= 12,
    list,
  );
  const width = fields(config, ["concurrency"])("concurrency");
  requireShape(
    (width?.type === "NumericLiteral" && width.value === list.elements.length) ||
      (width?.type === "StringLiteral" && width.value === "unbounded"),
    width,
    "Set concurrency to the number of branches or unbounded.",
  );
  return list.elements.map((item) => {
    if (item?.type === "CallExpression" && pathOf(item.callee) === agent) return [item];
    const fn = call(item, "Effect.gen", 1).arguments[0];
    requireShape(
      fn?.type === "FunctionExpression" &&
        fn.generator &&
        !fn.async &&
        !fn.id &&
        !fn.params.length &&
        !fn.body.directives.length &&
        fn.body.body.length,
      fn,
    );
    const statements = fn.body.body;
    if (!mapped) return statements;
    // A projected branch must return its last agent result. A bare yield
    // has a void return even though the last agent replied.
    const last = statements.at(-1);
    requireShape(
      last?.type === "ReturnStatement",
      last,
      "Return the final agent result of each branch.",
    );
    const previous = statements.at(-2);
    if (last.argument?.type === "Identifier") {
      requireShape(
        previous?.type === "VariableDeclaration" && previous.declarations.length === 1,
        previous,
      );
      const declaration = previous.declarations[0]!;
      requireShape(
        pathOf(declaration.id) === last.argument.name &&
          pathOf(yielded(declaration.init).callee) === agent,
        last,
      );
      return statements.slice(0, -1);
    }
    const returned = yielded(last.argument);
    requireShape(pathOf(returned.callee) === agent, returned);
    return [...statements.slice(0, -1), returned];
  });
}

// Compile a flat typed projection over T3 agent results. No calls, computed
// keys, spread, duplicate fields or agent-controlled object names.
export function typedProjection(
  schema: Part,
  body: Node,
  bindings: readonly string[],
): WorkflowResultField[] {
  const reference = (value: Part) => {
    const branch = bindings.findIndex((name) => pathOf(value) === name + ".value") + 1;
    requireShape(branch > 0, value);
    return branch;
  };
  let projection: WorkflowResultField[];
  if (body.type === "ArrayExpression") {
    const [item] = call(schema, "Schema.Array", 1).arguments;
    requireShape(pathOf(item) === "Schema.String", item);
    projection = body.elements.map((value) => ({ branch: reference(value) }));
  } else {
    requireShape(body.type === "ObjectExpression", body);
    const [spec] = call(schema, "Schema.Struct", 1).arguments;
    projection = body.properties.map((prop) => {
      requireShape(prop.type === "ObjectProperty" && !prop.computed, prop);
      const name = prop.key.type === "StringLiteral" ? prop.key.value : pathOf(prop.key);
      requireShape(resultName(name), prop.key);
      return { branch: reference(prop.value), name };
    });
    const names = projection.map(({ name }) => name!);
    const typeOf = fields(spec, names);
    for (const name of names) requireShape(pathOf(typeOf(name)) === "Schema.String", spec);
  }
  requireShape(
    validResultFields(projection, bindings.length),
    body,
    "Use each agent result exactly once.",
  );
  return projection;
}
