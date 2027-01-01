import { describe, expect, it, vi } from "vitest";
import type { JsonSchema } from "@misty/live/room/standard";
import { createMistyDomains } from "./domains.js";
import { createDomainRouter, textResult, type DomainSpec } from "./router.js";
import { decodeToolInput } from "./structuredInput.js";

const ctx = { spaceId: "test", agent: null };

function example(schema: JsonSchema): unknown {
  if (Array.isArray(schema.enum)) return schema.enum[0];
  switch (Array.isArray(schema.type) ? schema.type[0] : schema.type) {
    case "array":
      return [(schema.items as JsonSchema)?.type === "object" ? { type: "rectangle" } : "id"];
    case "object":
      return { text: "[1,2]" };
    case "number":
      return 1;
    case "boolean":
      return false;
    default:
      return '{"literal":true}';
  }
}

describe("structured inputs for every window domain action", () => {
  for (const domain of createMistyDomains()) {
    for (const action of domain.actions) {
      it(domain.name + "." + action.name, async () => {
        // Use the shipped schemas and replace side effects with a recording handler.
        const execute = vi.fn(() => textResult("ok"));
        const router = createDomainRouter([
          { ...domain, actions: domain.actions.map((a) => (a === action ? { ...a, execute } : a)) },
        ]);
        const fields = action.inputSchema.properties as Record<string, JsonSchema>;
        const advertised = router.tools().find((tool) => tool.name === domain.name)!.inputSchema
          .properties as Record<string, JsonSchema>;
        const native: Record<string, unknown> = { action: action.name };
        const encoded: Record<string, unknown> = { action: action.name };
        for (const [key, schema] of Object.entries(fields ?? {})) {
          const value = example(schema);
          native[key] = value;
          if (schema.type === "array" || schema.type === "object") {
            expect(advertised[key]?.type).toEqual(schema.type);
            encoded[key] = JSON.stringify(value);
          } else encoded[key] = value;
        }
        for (const input of [native, encoded]) {
          const response = await router.call(domain.name, Object.freeze(input), ctx);
          expect(response).toEqual(textResult("ok"));
          expect(execute).toHaveBeenLastCalledWith(native, ctx);
        }
        for (const key of Object.keys(fields ?? {})) {
          if (native[key] === encoded[key]) continue;
          const failed = await router.call(domain.name, { ...encoded, [key]: "{bad" }, ctx);
          expect(failed.isError).toBe(true);
        }
        expect(execute).toHaveBeenCalledTimes(2);
      });
    }
  }
});

describe("structured array decoding through createDomainRouter", () => {
  const editSpec: DomainSpec<typeof ctx> = {
    name: "structured_fixture",
    description: "Fixture domain for structured array decoding.",
    actions: [
      {
        name: "edit",
        summary: "Apply ops",
        inputSchema: {
          type: "object",
          properties: {
            artifactId: { type: "string" },
            ops: { type: "array", minItems: 1, items: { type: "object" } },
          },
          required: ["artifactId", "ops"],
          additionalProperties: false,
        },
        execute: vi.fn(() => textResult("ok")),
      },
    ],
  };

  it("delivers multi-op structured edits from JSON-encoded arrays", async () => {
    const spy = vi.fn(() => textResult("ok"));
    const router = createDomainRouter([
      { ...editSpec, actions: [{ ...editSpec.actions[0]!, execute: spy }] },
    ]);
    const ops = [
      { op: "add", type: "rectangle", x: 0, y: 0, width: 600, height: 400 },
      { op: "add", type: "text", text: '["keep me literal"]' },
      { op: "update", id: "shape", patch: { opacity: 60 } },
      { op: "remove", ids: ["shape"] },
    ];
    const input = { action: "edit", artifactId: "art_1", ops: JSON.stringify(ops) };
    expect(await router.call("structured_fixture", input, ctx)).toEqual(textResult("ok"));
    expect(spy).toHaveBeenLastCalledWith({ ...input, ops }, ctx);
  });

  it.each(["[", "{}", "null", "true", "42", "[]", "[null]", "[1]", "[[]]", JSON.stringify("[{}]")])(
    "rejects invalid ops %s before executing",
    async (ops) => {
      const spy = vi.fn(() => textResult("unexpected"));
      const router = createDomainRouter([
        { ...editSpec, actions: [{ ...editSpec.actions[0]!, execute: spy }] },
      ]);
      const result = await router.call(
        "structured_fixture",
        { action: "edit", artifactId: "art_1", ops },
        ctx,
      );
      expect(result.isError).toBe(true);
      expect(spy).not.toHaveBeenCalled();
    },
  );
});

it("preserves literal, ambiguous and undeclared fields and decodes only declared nested structures", () => {
  const input = {
    literal: "[]",
    ambiguous: "[]",
    unknown: "{}",
    rows: [{ patch: '{"value":"[]"}' }],
  };
  const schema = {
    properties: {
      literal: { type: "string" },
      ambiguous: { type: ["string", "array"] },
      rows: {
        type: "array",
        items: { type: "object", properties: { patch: { type: ["object", "null"] } } },
      },
    },
  };
  expect(decodeToolInput(input, schema)).toEqual({ ...input, rows: [{ patch: { value: "[]" } }] });
  expect(input.rows[0]?.patch).toBe('{"value":"[]"}');
});
