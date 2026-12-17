import { describe, expect, it } from "vitest";
import { analyzeModule } from "./workflow_module";

// T3 Workflows.test.ts review + pair + fix. No JavaScript is evaluated.
const source = `
const { workflow, agent, ask, stop, title } = T3;
export default workflow("release", {
  version: 2,
  payload: Schema.Struct({ project:Schema.String, topic:Schema.String, count:Schema.Number, detailed:Schema.Boolean }),
  returns: Schema.String
}, (input) => Effect.gen(function* () {
  yield* title(\`Review \${input.topic}\`);
  const [audit, tests] = yield* Effect.all([
    Effect.gen(function* () {
      const first = yield* agent("Audit", {project:input.project,brief:input.topic});
      const result = yield* ask("gate", {title:"Verify",choices:["Approve","Stop"]});
      if (Option.isNone(result) || result.value.choice !== "Approve") return yield* stop("Declined");
      return yield* agent("Verify", {thread:first.thread,brief:"Review audit.",timeout:"1 minute"});
    }),
    agent("Test", {project:input.project,brief:"Test."})
  ], {concurrency:2});
  return \` \${input.topic} (\${input.count}): \${audit.value} / \${tests.value} (\${input.detailed})\`;
}));`;
const values = (topic = "Fix") =>
  new Map([
    ["topic", topic],
    ["count", "1.0"],
    ["detailed", "true"],
  ]);
const result = (code = source) => analyzeModule("release.ts", code);
const returning = (value: string) => source.replace(/return ` [^\n]+;/, "return " + value + ";");

describe("generator joins", () => {
  it("keeps declaration order, decisions, timeouts and typed inputs without evaluating them", () => {
    const parsed = result();
    expect(parsed.unsupported ?? parsed.issue).toBeUndefined();
    const shape = parsed.payload!;
    const text = "${process.env.HOME}";
    expect(shape.resolve(values(text)).template).toEqual({
      workflow_id: "release",
      workflow_name: "Review " + text,
      steps: [
        { name: "Audit", branch: 1, message: text, needs_review: false },
        {
          name: "Verify",
          branch: 1,
          message: "Review audit.",
          needs_review: true,
          timeout_ms: 60000,
        },
        {
          name: "Test",
          branch: 2,
          message: "Test.",
          needs_review: false,
          output_join: [" " + text + " (1): ", " / ", " (true)"],
        },
      ],
    });
    expect(shape.resolve(values()).template!.steps.at(-1)?.output_join).toEqual([
      " Fix (1): ",
      " / ",
      " (true)",
    ]);
  });
  it("supports the same joins in an Effect.fn body with explicit final branch bindings", () => {
    const code = returning("[audit.value, tests.value].join(input.topic)")
      .replace("(input) => Effect.gen(function* ()", "Effect.fn(function* (input)")
      .replace("return yield* agent", "const final = yield* agent")
      .replace('timeout:"1 minute"});', 'timeout:"1 minute"}); return final;');
    const parsed = result(code);
    expect(parsed.payload?.resolve(values("~~")).template?.steps.at(-1)?.output_join).toEqual([
      "",
      "~~",
      "",
    ]);
  });
  it("projects named branch results without sending their text to the server", () => {
    const code = returning("{tests: tests.value, report: audit.value}").replace(
      "returns: Schema.String",
      "returns: Schema.Struct({report:Schema.String,tests:Schema.String})",
    );
    expect(result(code).payload?.resolve(values()).template?.steps.at(-1)?.output_fields).toEqual([
      { branch: 2, name: "tests" },
      { branch: 1, name: "report" },
    ]);
  });
  it("allows dynamic separators in mapped return templates and bounds their combined encoded bytes", () => {
    const map =
      'T3.workflow("join",{version:1,payload:Schema.Struct({project:Schema.String,topic:Schema.String}),returns:Schema.String},input=> Effect.map(Effect.all([T3.agent("a",{project:input.project,brief:"A"}),T3.agent("b",{project:input.project,brief:"B"})],{concurrency:2}),([a,b])=>`${input.topic}${a.value}${input.topic}${b.value}`))';
    const review = result(map);
    expect(review.payload?.resolve(values("🍎".repeat(512))).template?.steps).toHaveLength(2);
    expect(review.payload?.resolve(values("🍎".repeat(513))).error).toMatch(/4 KiB/);
    expect(result(map.replaceAll("input.topic", "input.project")).unsupported).toBeTruthy();
  });
  it.each([
    source.replace("return yield* agent", "yield* agent"),
    source.replace("return yield* agent", "return first; yield* agent"),
    source
      .replace("return yield* agent", "const x = yield* agent")
      .replace('timeout:"1 minute"});', 'timeout:"1 minute"}); return first;'),
    source.replace("yield* title", "yield* notify"),
    source.replace("const [audit", "yield* call(); const [audit"),
    source.replace("[audit, tests]", "[input, tests]"),
    source.replace("const [audit", "let [audit"),
    source.replace("return ` ", "yield* trigger(); return ` "),
    source + "\ninvoke();",
    source.replace("input.count", "input.missing"),
    returning("[audit.value, tests.value].join(fetch())"),
    returning("[audit.value, tests.value].join(input['topic'])"),
    returning("[tests.value, audit.value].join(input.topic)"),
    returning("[audit.value, audit.value].join(input.topic)"),
    returning("[audit.value, tests.value].reverse().join('-')"),
    returning("[audit.value, tests.value].join('\\u0000')"),
    returning("agent('after', {brief:audit.value})"),
    returning("`${audit.value}${tests.value}${tests.value}`"),
  ])("refuses extra effects, ambiguous bindings or executable projections (%#)", (code) => {
    const parsed = result(code);
    expect(parsed.template || parsed.payload).toBeUndefined();
    expect(parsed.unsupported ?? parsed.issue).toBeTruthy();
  });
});
