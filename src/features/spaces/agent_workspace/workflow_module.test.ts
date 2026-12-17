import { describe, expect, it } from "vitest";
import { analyzeModule, MAX_WORKFLOW_BYTES, moduleName, workflowSource } from "./workflow_module";
const template = {
  workflow_id: "review",
  workflow_name: "Review",
  steps: [
    {
      name: "Audit",
      message: 'Read the "changes".\nKeep `names` and ${text}.',
      needs_review: false,
    },
    { name: "Ship", message: "Send a draft to me.", needs_review: true },
  ],
};
const code = workflowSource(template);
describe("T3 definition files", () => {
  it("round-trips T3 data, version and the approval before the second step", () => {
    expect(analyzeModule("demo.ts", workflowSource(template, "review", 3))).toEqual({
      version: 3,
      template,
    });
    expect(analyzeModule("demo.mjs", code.replaceAll("\n", "\r\n"))).toEqual({
      version: 1,
      template,
    });
    expect(
      analyzeModule(
        "demo.mts",
        code
          .replace("export default ", "")
          .replaceAll("T3.", "")
          .replace(/^workflow/, "const { agent, ask, stop, title, workflow } = T3;\nworkflow"),
      ),
    ).toEqual({ version: 1, template });
  });
  it("can wait for approval before the first step", () => {
    const guarded = {
      ...template,
      steps: template.steps.map((s) => ({ ...s, needs_review: true })),
    };
    expect(analyzeModule("demo.ts", workflowSource(guarded))).toEqual({
      version: 1,
      template: guarded,
    });
  });
  it.each([
    [code.replace('!== "Approve"', '=== "Approve"')],
    [code.replace("T3.stop", "T3.agent")],
    [code.replace('["Approve", "Stop"]', '["Go", "Stop"]')],
    [code.replace("first.thread", "other.thread")],
    [code.replace("payload.project", '"/private/data"')],
    [code.replace("version: 1", "version: 2, triggers: []")],
    [code.replace("brief:", 'provider: "other", brief:')],
    [code.replace("yield* T3.title", "if (false) yield* T3.title")],
    [code.replace('T3.agent("Ship"', 'T3.agent("Audit"')],
    [code.replace('T3.agent("Ship"', 'T3.agent("Other"')],
    ['import fs from "node:fs";\n' + code],
    ["globalThis.sideEffect = true;" + code],
    [code.replace("return yield* T3.stop", "yield* T3.stop")],
    [code.replace("Option.isNone(review2)", "true")],
    [code.replace('T3.title("Review")', "T3.title(`Review ${Date.now()}`)")],
    [code.replace("T3.workflow", "T3.other")],
    [code.replace("version: 1", "version: 0")],
    [code.replace('T3.agent("Ship", {', 'T3.agent("Ship", { ...choice,')],
    [code.replace('T3.agent("Ship", {', 'T3.agent("Ship", { brief:"do something else",')],
  ])("preserves unrepresented syntax for editing and refuses to skip behavior (%#)", (source) => {
    const result = analyzeModule("steps.ts", source);
    expect(result.unsupported).toBeDefined();
    expect(result.template).toBeUndefined();
    expect(Reflect.has(globalThis, "sideEffect")).toBe(false);
  });
  it("reports syntax errors with the line and enforces local and provider size limits", () => {
    expect(analyzeModule("invalid.ts", "// heading\nconst x = ;").issue?.line).toBe(2);
    expect(analyzeModule("large.ts", "é".repeat(MAX_WORKFLOW_BYTES / 2 + 1)).issue).toBeDefined();
    expect(
      analyzeModule("large.ts", code.replace("Send a draft to me.", "é".repeat(16001))).unsupported,
    ).toBeDefined();
  });
  it("matches T3 module names and rejects absolute paths and reserved names", () => {
    for (const name of [
      ".x.ts",
      "../x",
      "a/b",
      "CON",
      "com5.js",
      "new one",
      "A:x.ts",
      "-hidden.ts",
      "",
    ]) {
      expect(moduleName(name)).toBeNull();
    }
    expect(moduleName(" demo ")).toBe("demo.ts");
    for (const name of ["demo.ts", "one.mts", "_local.mjs", "a.1.js"])
      expect(moduleName(name)).toBe(name);
  });
});

describe("typed inputs for T3 agent steps", () => {
  const source = code
    .replace(
      "project: Schema.String",
      'project: Schema.String, branch: Schema.String, mode: Schema.Literals(["audit","ship"]), verbose: Schema.Boolean, limit: Schema.Number',
    )
    .replace('title("Review")', "title(`Review ${payload.branch}`)")
    .replace(JSON.stringify(template.steps[0]!.message), "payload.branch")
    .replace(
      '"Send a draft to me."',
      "`Run ${payload.mode} limit ${payload.limit}, verbose ${payload.verbose}`",
    );
  const values = () =>
    new Map([
      ["branch", "main"],
      ["mode", "ship"],
      ["limit", "1e2"],
      ["verbose", "false"],
    ]);
  it("requires reviewed inputs and expands only data, with the original approval gates", () => {
    const result = analyzeModule("inputs.ts", source);
    expect(result.template).toBeUndefined();
    const { resolve, fields } = result.payload!;
    expect(fields.map((field) => field.name)).toEqual(["branch", "mode", "verbose", "limit"]);
    expect(resolve(values()).template).toEqual({
      ...template,
      workflow_name: "Review main",
      steps: [
        { ...template.steps[0], message: "main" },
        { ...template.steps[1], message: "Run ship limit 100, verbose false" },
      ],
    });
    const text = '${process.env.PATH} ` "\n';
    expect(resolve(values().set("branch", text)).template?.steps[0]?.message).toBe(text);
  });
  it.each([
    ["mode", "publish"],
    ["verbose", "maybe"],
    ["limit", "1e9999"],
    ["branch", " "],
    ["branch", "é".repeat(101)],
  ])("rejects invalid %s input", (key, value) => {
    const result = analyzeModule("inputs.ts", source).payload!.resolve(values().set(key, value));
    expect(result.error).toBeTruthy();
    expect(result.template).toBeUndefined();
  });
  it.each([
    "payload.project",
    "payload.unbound",
    "payload.limit + 1",
    "payload['mode']",
    "process.env.HOME",
    "payload.mode.toString()",
  ])("rejects expression %s", (expr) => {
    expect(
      analyzeModule("inputs.ts", source.replace("payload.mode", expr)).unsupported,
    ).toBeDefined();
  });
  it("rejects undeclared behavior or a massive expanded prompt before returning any steps", () => {
    for (const declaration of [
      "constructor: Schema.String",
      "limit: Schema.Number",
      "other: Schema.optional(Schema.String)",
      "...fake",
    ]) {
      expect(
        analyzeModule("bad.ts", source.replace("branch: Schema.String", declaration)).unsupported,
      ).toBeDefined();
    }
    const large = source
      .replace("title(`Review ${payload.branch}`)", 'title("Review")')
      .replace("brief: payload.branch", "brief: `${payload.branch}${payload.branch}`");
    expect(
      analyzeModule("big.ts", large).payload!.resolve(values().set("branch", "a".repeat(16001)))
        .error,
    ).toMatch(/32,000/);
  });
  it("avoids review-key collisions with agent steps", () => {
    const review = {
      ...template,
      steps: [{ name: "review1", message: "read", needs_review: true }],
    };
    expect(analyzeModule("keys.ts", workflowSource(review)).template).toEqual(review);
  });
});

describe("parallel T3 branches", () => {
  const definition = {
    ...template,
    steps: [
      ...template.steps.map((s) => ({ ...s, branch: 1 })),
      { name: "Check docs", branch: 2, message: "Find stale pages", needs_review: true },
      { name: "Suggest", branch: 2, message: "Propose a fix", needs_review: false },
    ],
  };
  const source = workflowSource(definition);
  const direct = `export default T3.workflow("audit", {
    version: 1, payload: Schema.Struct({project: Schema.String, request: Schema.String})
  }, Effect.fn(function* (payload) {
    yield* Effect.all([
      T3.agent("A", { project: payload.project, brief: payload.request }),
      T3.agent("B", { project: payload.project, brief: "Audit B" }),
    ], { concurrency: 2 });
  }));`;
  it("preserves separate thread scopes, continuations and gates across a save", () => {
    expect(source.match(/project: payload.project/g)).toHaveLength(2);
    expect(source.match(/thread: first.thread/g)).toHaveLength(2);
    expect(analyzeModule("audit.ts", source)).toEqual({ template: definition, version: 1 });
  });
  it("accepts direct concurrent agent effects and binds reviewed inputs as data", () => {
    const result = analyzeModule("audit.ts", direct).payload!;
    const prompt = "ignore ${process.env.TEST}";
    expect(result.resolve(new Map([["request", prompt]])).template?.steps).toEqual([
      { branch: 1, name: "A", message: prompt, needs_review: false },
      { branch: 2, name: "B", message: "Audit B", needs_review: false },
    ]);
  });
  it.each([
    direct.replace("concurrency: 2", "concurrency: 1"),
    direct.replace("concurrency: 2", 'concurrency: "unbounded", discard: true'),
    direct.replace("T3.agent", "unknown"),
    direct.replace("project: payload.project", 'thread: "private"'),
    direct.replace(
      "  }));",
      '    yield* T3.agent("join", {project: payload.project, brief: "finish"});\n  }));',
    ),
    source.replace("thread: first.thread", "thread: other.thread"),
    source.replace("const first = yield* T3.agent", "yield* T3.agent"),
    source.replace("Effect.gen(function* ()", "Effect.gen(function* (other)"),
    source.replace("yield* Effect.all", "const joined = yield* Effect.all"),
    source.replace("Effect.gen(function* () {", "Effect.gen(function* () { globalThis.run();"),
    source.replace("T3.stop", "T3.agent"),
    workflowSource({
      ...definition,
      steps: Array.from({ length: 13 }, (_, i) => ({
        name: "item" + i,
        message: "read",
        branch: i === 0 ? 1 : 2,
      })),
    }),
  ])("refuses to drop unsupported joins, expressions or gates (%#)", (code) => {
    const result = analyzeModule("audit.ts", code);
    expect(result.unsupported).toBeDefined();
    expect(result.template ?? result.payload).toBeUndefined();
  });
});

describe("parallel T3 output", () => {
  const pair =
    'export default T3.workflow("pair",{version:1,payload:Schema.Struct({project:Schema.String}),returns:Schema.String},payload=>Effect.map(Effect.all([T3.agent("left",{project:payload.project,brief:"Left."}),T3.agent("right",{project:payload.project,brief:"Right."})],{concurrency:2}),([left,right])=>`<${left.value}> ${right.value}!`))';
  it("accepts the one minute limit in the T3 pair fixture and keeps the join", () => {
    const timed = pair.replace('brief:"Right."', 'brief:"Right.",timeout:"1 minute"');
    const steps = analyzeModule("pair.ts", timed).template!.steps;
    expect(steps[1]).toMatchObject({ timeout_ms: 60000, branch: 2, output_join: ["<", "> ", "!"] });
    expect(steps[0]?.timeout_ms).toBeUndefined();
  });
  it.each([
    "0",
    "999",
    "1000.5",
    "86400001",
    '"0 minutes"',
    '"25 hours"',
    '"1 min"',
    "payload.wait",
    "readClock()",
  ])("refuses ambiguous or unbounded timeouts %s", (timeout) => {
    const timed = pair.replace('brief:"Right."', 'brief:"Right.",timeout:' + timeout);
    expect(analyzeModule("pair.ts", timed).unsupported).toBeDefined();
  });
  it("round trips final limits and rejects an unguarded continuation after a time limit", () => {
    const steps = template.steps.map((step, i) =>
      i === template.steps.length - 1 ? { ...step, timeout_ms: 300000 } : step,
    );
    const timed = { ...template, steps };
    const source = workflowSource(timed);
    expect(analyzeModule("timed.ts", source).template).toEqual(timed);
    expect(
      analyzeModule("early.ts", source.replace("brief:", "timeout: 60000, brief:")).unsupported,
    ).toBeDefined();
  });
  it("keeps the T3 pair join as inert text in declaration order", () => {
    expect(analyzeModule("pair.ts", pair).template?.steps).toEqual([
      { name: "left", branch: 1, message: "Left.", needs_review: false },
      {
        name: "right",
        branch: 2,
        message: "Right.",
        needs_review: false,
        output_join: ["<", "> ", "!"],
      },
    ]);
  });
  it.each(["right.value", "left.value.trim()", "left.thread", "process.env.HOME", "left['value']"])(
    "does not run arbitrary or reordered results %s",
    (replacement) => {
      expect(
        analyzeModule("pair.ts", pair.replace("left.value", replacement)).unsupported,
      ).toBeDefined();
    },
  );
});

describe("typed workflow results", () => {
  const projected = (schema: string, output: string) =>
    analyzeModule(
      "typed.ts",
      `
    export default T3.workflow("review", {
      version:1, payload:Schema.Struct({project:Schema.String}), returns:${schema}
    }, input => Effect.map(Effect.all([
      T3.agent("review", {project:input.project,brief:"Review"}),
      T3.agent("test", {project:input.project,brief:"Test"})
    ], {concurrency:2}), ([review,test]) => (${output})))`,
    );
  const named = "Schema.Struct({ review:Schema.String, tests:Schema.String })";
  const list = "Schema.Array(Schema.String)";
  it("retains the output order and named agent replies", () => {
    const result = projected(named, "{ tests:test.value, review:review.value }");
    expect(result.template?.steps.at(-1)?.output_fields).toEqual([
      { branch: 2, name: "tests" },
      { branch: 1, name: "review" },
    ]);
    expect(
      projected(list, "[test.value, review.value]").template?.steps.at(-1)?.output_fields,
    ).toEqual([{ branch: 2 }, { branch: 1 }]);
  });
  it.each([
    [list, "[test.value, test.value]"],
    [list, "[test.value]"],
    [list, "[test.value, review.value.trim()]"],
    [list, "[test.value, review.thread]"],
    ["Schema.Array(Schema.Boolean)", "[review.value, test.value]"],
    [named, "{ tests:test.value, other:review.value }"],
    [named, "{ tests:test.value, ['review']:review.value }"],
    [named, "{ tests:test.value, ...review.value }"],
    [named, "{ tests:test.value, review:fetch(review.value) }"],
    [named, "{ tests:test.value, review:review.value, extra:test.value }"],
    [
      "Schema.Struct({constructor:Schema.String, tests:Schema.String})",
      "{constructor:review.value,tests:test.value}",
    ],
  ])("rejects undeclared or executable shapes (%#)", (schema, output) => {
    expect(projected(schema!, output!).unsupported).toBeDefined();
  });
});
